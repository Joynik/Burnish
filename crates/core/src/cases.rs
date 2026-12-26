//! Local fixtures for a custom tool. No command, trust decision, or project is stored.
use crate::{custom::Tool, engine::Report, outcome::StepStatus};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Output,
};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 256;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Exit(u8),
    Timeout,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub event: Event,
    pub stdout: String,
    pub stderr: String,
}

impl Sample {
    pub(crate) fn from_output(out: Output) -> Result<Self> {
        let code = out.status.code().context("terminated by signal")?;
        Ok(Self {
            event: Event::Exit(code.try_into()?),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    /// Use the same stream, exit policy and parser as a live check. No target filtering.
    pub fn observe(&self, id: &str, tool: &Tool) -> Result<Expected> {
        let root = Path::new("/");
        let report = tool.interpret(id, root, root, &[], self.clone())?;
        Ok(Expected::from_report(&report))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub status: StepStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
}

impl Expected {
    pub fn from_report(report: &Report) -> Self {
        let first = report.findings.first();
        Self {
            status: report.status,
            count: Some(report.findings.len()),
            rule: first.map(|f| f.code.clone()).filter(|s| !s.is_empty()),
            severity: first.map(|f| f.severity.to_string()),
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !matches!(self.status, StepStatus::Skipped | StepStatus::Cancelled),
            "invalid test status"
        );
        for value in [&self.rule, &self.severity].into_iter().flatten() {
            ensure!(
                !value.trim().is_empty()
                    && value.len() <= 256
                    && !value.chars().any(char::is_control),
                "invalid expected field"
            );
        }
        let finding = self.rule.is_some() || self.severity.is_some();
        ensure!(
            !finding || self.count != Some(0),
            "expected a finding with zero count"
        );
        if !matches!(self.status, StepStatus::Findings | StepStatus::Partial) {
            ensure!(
                !finding && self.count.unwrap_or(0) == 0,
                "unexpected finding fields"
            );
        }
        Ok(())
    }
    pub fn matches(&self, actual: &Self) -> bool {
        self.status == actual.status
            && (self.count.is_none() || self.count == actual.count)
            && (self.rule.is_none() || self.rule == actual.rule)
            && (self.severity.is_none() || self.severity == actual.severity)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    pub sample: Sample,
    pub expected: Expected,
}
impl Case {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.chars().count() <= 100
                && !self.name.chars().any(char::is_control),
            "invalid test name"
        );
        ensure!(
            self.sample.stdout.len() + self.sample.stderr.len() <= MAX_BYTES,
            "sample too large"
        );
        self.expected.validate()
    }
}

pub fn valid_id(id: &str) -> bool {
    id.starts_with(|ch: char| ch.is_ascii_lowercase())
        && id
            .bytes()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'_')
        && !crate::adapters::names().any(|name| name == id)
}

fn path(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "invalid custom tool ID");
    let dir = root.join("tool-tests");
    ensure!(!dir.is_symlink(), "invalid tool test directory");
    let path = dir.join(format!("{id}.json"));
    ensure!(!path.is_symlink(), "invalid tool test file");
    Ok(path)
}
fn validate(cases: &[Case]) -> Result<()> {
    ensure!(cases.len() <= MAX_CASES, "too many test cases");
    let mut names = std::collections::BTreeSet::new();
    for case in cases {
        case.validate()?;
        ensure!(names.insert(case.name.trim()), "duplicate test name");
    }
    Ok(())
}

pub fn load(root: &Path, id: &str) -> Result<Vec<Case>> {
    let path = path(root, id)?;
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    ensure!(path.is_file(), "invalid tool test file");
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_BYTES, "test file too large");
    let cases: Vec<Case> = serde_json::from_slice(&bytes)?;
    validate(&cases)?;
    Ok(cases)
}

/// The desktop is the single writer. Reject stale editor state before atomic replacement.
pub fn save(root: &Path, id: &str, previous: &[Case], cases: &[Case]) -> Result<()> {
    validate(cases)?;
    let file = path(root, id)?;
    let bytes = serde_json::to_vec_pretty(cases)?;
    ensure!(bytes.len() <= MAX_BYTES, "test file too large");
    let dir = file.parent().context("invalid tool test path")?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    ensure!(
        load(root, id)? == previous,
        "test cases changed on disk; reopen tests"
    );
    tmp.persist(file)?;
    Ok(())
}
