//! Read-only Bun commands. Project configuration can affect both checks.
use crate::outcome::StepStatus;
use crate::{diagnostics::Finding, engine::Report, plan::Step};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct File {
    #[serde(rename = "filePath")]
    path: String,
    messages: Vec<Message>,
}
#[derive(Deserialize)]
struct Message {
    #[serde(rename = "ruleId")]
    rule: Option<String>,
    severity: u8,
    message: String,
    line: Option<u64>,
    column: Option<u64>,
}
pub(crate) fn prepare(step: &Step, targets: &[String]) -> Result<Vec<String>> {
    let fmt = step.tool == "bunfmt";
    let mut args = if fmt {
        vec!["fmt", "--no-script", "--check"]
    } else {
        vec!["lint", "--no-script", "--format", "json"]
    };
    let scoped;
    let targets = if let Some(lang) = &step.web_scope {
        scoped = web_targets(lang, targets)?;
        &scoped[..]
    } else {
        targets
    };
    if targets.is_empty() {
        args.push(".")
    } else {
        args.extend(targets.iter().map(String::as_str))
    }
    Ok(args.into_iter().map(str::to_owned).collect())
}
pub(crate) fn parse(step: &Step, root: &Path, out: std::process::Output) -> Result<Report> {
    let fmt = step.tool == "bunfmt";
    let original = String::from_utf8(out.stdout)?;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let mut findings = vec![];
    let relative = |file: &str| -> Result<String> {
        let path = step.directory.join(file);
        Ok(path.strip_prefix(root)?.to_string_lossy().into_owned())
    };
    let code = out.status.code().context("Bun interrupted")?;
    if fmt && code == 1 {
        for file in original.lines().filter(|s| !s.is_empty()) {
            ensure!(
                step.directory.join(file).is_file(),
                "unexpected formatter output: {stderr}"
            );
            findings.push(Finding {
                tool: step.tool.clone(),
                file: relative(file)?,
                line: 0,
                column: 0,
                code: "format".into(),
                severity: crate::outcome::Severity::Warning,
                message: "File needs formatting".into(),
                excluded: false,
                fingerprint: None,
                change: Default::default(),
            });
        }
    } else if !fmt && matches!(code, 0 | 1) && !original.trim().is_empty() {
        for file in serde_json::from_str::<Vec<File>>(&original)
            .context(format!("invalid Bun output: {stderr}"))?
        {
            for m in file.messages {
                if step.settings.errors_only && m.severity < 2 {
                    continue;
                }
                findings.push(Finding {
                    tool: step.tool.clone(),
                    file: relative(&file.path)?,
                    line: m.line.unwrap_or_default(),
                    column: m.column.unwrap_or_default(),
                    code: m.rule.unwrap_or_else(|| "syntax".into()),
                    severity: if m.severity == 2 {
                        crate::outcome::Severity::Error
                    } else {
                        crate::outcome::Severity::Warning
                    },
                    message: m.message,
                    excluded: false,
                    fingerprint: None,
                    change: Default::default(),
                });
            }
        }
    }
    let status = if code > 1 || (code == 1 && findings.is_empty()) {
        StepStatus::Failed
    } else if !fmt && original.trim().is_empty() {
        StepStatus::ParseFailed
    } else if findings.is_empty() {
        StepStatus::Passed
    } else {
        StepStatus::Findings
    };
    Ok(Report {
        tool: step.tool.clone(),
        status,
        original,
        stderr,
        findings,
    })
}

fn extensions(language: &str) -> Result<[&'static str; 4]> {
    Ok(match language {
        "typescript" => ["ts", "tsx", "mts", "cts"],
        "javascript" => ["js", "jsx", "mjs", "cjs"],
        _ => anyhow::bail!("unsupported Bun scope"),
    })
}
pub(crate) fn matches_extension(language: Option<&str>, ext: &str) -> bool {
    ["typescript", "javascript"].iter().any(|&lang| {
        language.is_none_or(|v| v == lang) && extensions(lang).is_ok_and(|set| set.contains(&ext))
    })
}
fn web_targets(language: &str, targets: &[String]) -> Result<Vec<String>> {
    let extensions = extensions(language)?;
    let pattern = format!("**/*.{{{}}}", extensions.join(","));
    if targets.is_empty() {
        return Ok(vec![pattern]);
    }
    let mut selected = vec![];
    for target in targets {
        let path = Path::new(target);
        if path.is_dir() {
            ensure!(
                !target.contains(['[', ']', '*', '?', '{', '}']),
                "unsupported glob characters in target"
            );
            selected.push(path.join(&pattern).to_string_lossy().into_owned());
        } else if path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            selected.push(target.clone())
        }
    }
    ensure!(!selected.is_empty(), "no matching files for {language}");
    Ok(selected)
}

#[test]
fn scope_never_widens_an_empty_selection() {
    assert_eq!(
        web_targets("typescript", &["a.ts".into(), "b.js".into()]).unwrap(),
        ["a.ts"]
    );
    assert!(web_targets("javascript", &["a.ts".into()]).is_err());
    assert_eq!(
        web_targets("typescript", &[]).unwrap(),
        ["**/*.{ts,tsx,mts,cts}"]
    );
}
