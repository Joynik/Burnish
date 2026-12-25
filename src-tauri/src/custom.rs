use crate::{engine::Report, parser::Parser, plan::Step, sandbox, settings::Settings};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tool {
    pub executable: String,
    pub args: Vec<String>,
    pub parser: Parser,
    pub trusted: bool,
    pub config: String,
    pub extension: String,
    pub stream: String,
    pub findings: Vec<i32>,
    pub variables: BTreeMap<String, String>,
}
impl Tool {
    pub fn run(
        &self,
        step: &Step,
        project: &Path,
        work: &Path,
        targets: &[String],
        s: &Settings,
        cache: &Path,
    ) -> Result<Report> {
        ensure!(self.trusted, "review and trust the tool before use");
        ensure!(
            matches!(self.extension.as_str(), "" | "toml" | "json" | "yaml"),
            "unsupported config type"
        );
        let file = work.join(format!("config.{}", self.extension));
        let mut vars = s.variables.clone();
        if let Some(local) = s.projects.get(project.to_string_lossy().as_ref()) {
            vars.extend(local.variables.clone())
        }
        vars.extend(self.variables.clone());
        for (key, path) in [
            ("config", file.clone()),
            ("temp", work.join("tmp")),
            ("cache", cache.to_path_buf()),
            ("project", project.into()),
            ("venv", project.join(".venv")),
            ("python", project.join(".venv/bin/python")),
        ] {
            vars.insert(key.into(), path.display().to_string());
        }
        vars.insert("profile".into(), step.profile.clone());
        let re = regex::Regex::new(r"\{([a-zA-Z_][a-zA-Z_0-9]*)\}")?;
        let expand = |text: &str| -> Result<String> {
            for m in re.captures_iter(text) {
                ensure!(vars.contains_key(&m[1]), "unknown variable {}", &m[1])
            }
            Ok(re
                .replace_all(text, |m: &regex::Captures| vars[&m[1]].clone())
                .into_owned())
        };
        if !self.config.is_empty() {
            fs::write(&file, expand(&self.config)?)?
        }
        let mut args = vec![];
        for arg in &self.args {
            if arg == "{target}" {
                if targets.is_empty() {
                    args.push(step.directory.display().to_string())
                } else {
                    args.extend_from_slice(targets)
                }
            } else {
                args.push(expand(arg)?)
            }
        }
        let out = sandbox::cached(
            &step.directory,
            work,
            &step.executable,
            &args.iter().map(|x| x.as_ref()).collect::<Vec<_>>(),
            step.settings.timeout,
            cache,
        )?;
        let code = out.status.code().context("terminated by signal")?;
        let mut report = Report {
            tool: step.tool.clone(),
            original: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            status: "failed".into(),
            findings: vec![],
        };
        if code == 0 || self.findings.contains(&code) {
            let raw = if self.stream == "stderr" {
                &report.stderr
            } else {
                &report.original
            };
            match self.parser.parse(raw, &step.tool, project) {
                Ok((rows, n)) => {
                    report.status = if n > 0 {
                        "partial"
                    } else if !rows.is_empty() {
                        "findings"
                    } else if code == 0 {
                        "passed"
                    } else if self.parser.format == "text" && !raw.trim().is_empty() {
                        "findings"
                    } else {
                        "parse failed"
                    }
                    .into();
                    report.findings = rows
                }
                Err(e) => {
                    report.status = "parse failed".into();
                    report.stderr.push_str(&format!("\n{e}"))
                }
            }
        }
        Ok(report)
    }
}
#[test]
fn template_round_trip() {
    let tool = Tool {
        executable: "example".into(),
        args: vec!["{target}".into()],
        ..Default::default()
    };
    let parsed: Tool = toml::from_str(&toml::to_string(&tool).unwrap()).unwrap();
    assert_eq!(parsed.args, tool.args);
    assert!(!parsed.trusted)
}
