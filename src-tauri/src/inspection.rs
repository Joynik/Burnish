//! Finding numbers follow stored execution order, with resolved findings at the end.
use crate::{diagnostics::Finding, engine::Run, history, inventory};
use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn all(run: &Run) -> impl Iterator<Item = &Finding> {
    run.reports
        .iter()
        .flat_map(|r| &r.findings)
        .chain(&run.resolved)
}
fn source(run: &Run, f: &Finding) -> Option<(PathBuf, String)> {
    if f.line == 0 || f.column == 0 || f.change == crate::outcome::Change::Resolved {
        return None;
    }
    let step = run.plan.iter().find(|s| s.tool == f.tool)?;
    let expected = step.source_hashes.get(&f.file)?;
    let root = Path::new(&run.project);
    if root.canonicalize().ok()? != root {
        return None;
    }
    let path = root.join(&f.file);
    if path.canonicalize().ok()? != path {
        return None;
    }
    let body = crate::fingerprint::read_source(root, &f.file)?;
    if crate::incremental::digest(body.as_bytes()) != *expected
        || body
            .lines()
            .nth(usize::try_from(f.line - 1).ok()?)
            .is_none()
    {
        return None;
    }
    Some((path, body))
}
fn row(run: &Run, number: usize) -> Result<&Finding> {
    all(run)
        .nth(
            number
                .checked_sub(1)
                .context("finding numbers start at 1")?,
        )
        .context("unknown finding")
}
pub fn inspect(db: &Connection, id: i64, number: usize, lang: &str) -> Result<Value> {
    ensure!(matches!(lang, "en" | "ru"), "unsupported language");
    let run = history::load(db, id, false)?;
    let f = row(&run, number)?;
    let step = run
        .plan
        .iter()
        .find(|s| s.tool == f.tool)
        .context("missing step")?;
    let rule = inventory::rule(&f.tool, &f.code, lang).ok();
    let group = rule
        .as_ref()
        .and_then(|r| r["group"].as_str())
        .unwrap_or_default();
    let code = f.code.strip_prefix("clippy::").unwrap_or(&f.code);
    let selectors: Vec<_> = step
        .rule_sources
        .iter()
        .filter(|(id, _)| crate::coverage::score(&f.tool, id, code, group).is_some())
        .collect();
    let context = source(&run, f).map(|(_, body)| {
        let first = f.line.saturating_sub(3) as usize;
        body.lines()
            .enumerate()
            .skip(first)
            .take(5)
            .map(|(i, l)| json!([i + 1, l.chars().take(500).collect::<String>()]))
            .collect::<Vec<_>>()
    });
    let example = match (f.tool.as_str(), code, lang) {
        ("ruff", "F821", "ru") => {
            Some("Определите имя до обращения к нему. Например, count = 0 перед print(count).")
        }
        ("ruff", "F821", _) => {
            Some("Define the name before use. For example, put count = 0 before print(count).")
        }
        ("ruff", "F401", "ru") => {
            Some("Удалите import os, если модуль не используется и не экспортируется.")
        }
        ("ruff", "F401", _) => {
            Some("Remove import os if the module is unused and is not re-exported.")
        }
        _ => None,
    };
    Ok(
        json!({"id":id,"number":number,"finding":f,"summary":f.compact(),"rule":rule,"example":example,"context":context,"profile":step.profile,"profile_source":step.profile_source,"definition_source":step.definition_source,"preset":step.preset,"selectors":selectors,"compared_to":run.compared_to,"version":step.version,"severity_source":if f.tool=="ruff"{"Burnish"}else{&f.tool}}),
    )
}

#[derive(serde::Deserialize)]
pub struct Editor {
    pub name: String,
    #[serde(default)]
    program: String,
    #[serde(default)]
    args: Vec<String>,
}
impl Editor {
    fn command(&self, path: &Path, line: u64, column: u64) -> Result<std::process::Command> {
        let (program, templates) = match self.name.as_str() {
            "code" | "cursor" => (self.name.as_str(), vec!["--goto", "{file}:{line}:{column}"]),
            "zed" => ("zed", vec!["{file}:{line}:{column}"]),
            "idea" => (
                "idea",
                vec!["--line", "{line}", "--column", "{column}", "{file}"],
            ),
            "custom" => {
                ensure!(
                    Path::new(&self.program).is_absolute()
                        && self.args.iter().any(|v| v.contains("{file}")),
                    "use an absolute executable and a file placeholder"
                );
                (
                    self.program.as_str(),
                    self.args.iter().map(String::as_str).collect(),
                )
            }
            _ => anyhow::bail!("unknown editor"),
        };
        let executable = crate::engine::resolve(program)?;
        let mut cmd = std::process::Command::new(executable);
        for template in templates {
            let arg = template
                .replace("{line}", &line.to_string())
                .replace("{column}", &column.to_string());
            ensure!(
                !arg.replace("{file}", "").contains(['{', '}']),
                "invalid editor placeholder"
            );
            cmd.arg(arg.replace("{file}", path.to_str().context("invalid path")?));
        }
        Ok(cmd)
    }
}
pub fn open(db: &Connection, id: i64, number: usize, editor: Editor) -> Result<()> {
    let run = history::load(db, id, false)?;
    let f = row(&run, number)?;
    let (path, _) = source(&run, f).context("source changed or unavailable")?;
    let mut command = editor.command(&path, f.line, f.column)?;
    let status = command
        .current_dir(crate::engine::home()?)
        .stdin(std::process::Stdio::null())
        .status()?;
    ensure!(status.success(), "editor failed: {status}");
    Ok(())
}

#[test]
fn editor_arguments_keep_paths_intact() {
    let mut e = Editor {
        name: "custom".into(),
        program: "/bin/echo".into(),
        args: vec!["--goto".into(), "{file}:{line}:{column}".into()],
    };
    let path = Path::new("/a b/{line}.py");
    let command = e.command(path, 2, 3).unwrap();
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["--goto", "/a b/{line}.py:2:3"]
    );
    e.program = "/nonexistent/editor".into();
    assert!(e.command(path, 2, 3).is_err());
    e.program = "relative".into();
    assert!(e.command(path, 2, 3).is_err());
}
