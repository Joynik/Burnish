use crate::{diagnostics, engine::Report, outcome::StepStatus, plan::Step};
use anyhow::Result;
use std::{path::Path, process::Output};
pub(crate) fn prepare(step: &Step, targets: &[String]) -> Vec<String> {
    let p = &step.settings;
    let mut args = vec![
        "check".to_string(),
        "--no-fix".into(),
        "--output-format=json".into(),
    ];
    if p.mode() == crate::outcome::ConfigMode::Burnish {
        args.push("--isolated".into());
        if !p.rules.is_empty() {
            args.push(format!("--select={}", p.rules.join(",")))
        }
        if !p.ignore.is_empty() {
            args.push(format!("--ignore={}", p.ignore.join(",")))
        }
        if p.preview {
            args.extend([
                "--preview".into(),
                "--config=lint.explicit-preview-rules=true".into(),
            ])
        }
    }
    args.push("--".into());
    args.extend_from_slice(targets);
    if targets.is_empty() {
        args.push(".".into())
    }
    args
}
pub(crate) fn parse(step: &Step, project: &Path, output: Output) -> Result<Report> {
    let original = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let mut report = Report {
        tool: step.tool.clone(),
        original,
        stderr,
        status: StepStatus::Failed,
        findings: vec![],
    };
    if matches!(output.status.code(), Some(0 | 1)) {
        match diagnostics::ruff(&report.original, project) {
            Ok(rows) if output.status.success() == rows.is_empty() => {
                report.status = if rows.is_empty() {
                    StepStatus::Passed
                } else {
                    StepStatus::Findings
                };
                report.findings = rows
            }
            _ => report.status = StepStatus::ParseFailed,
        }
    }
    Ok(report)
}
