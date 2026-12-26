use crate::outcome::StepStatus;
use crate::{diagnostics::Finding, engine::Report, parser::Parser, plan::Step};
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub fn rust_bin(tool: &str) -> Option<PathBuf> {
    let home = env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".rustup")))?;
    let text = fs::read_to_string(home.join("settings.toml")).ok()?;
    let settings: toml::Value = toml::from_str(&text).ok()?;
    let dir = home
        .join("toolchains")
        .join(settings.get("default_toolchain")?.as_str()?)
        .join("bin");
    let exe = dir.join(match tool {
        "cargo" => "cargo",
        "clippy" => "cargo-clippy",
        "rustfmt" => "rustfmt",
        _ => return None,
    });
    exe.is_file().then_some(exe)
}
fn cargo(raw: &str, tool: &str) -> Result<(Vec<Finding>, usize, bool)> {
    let mut items = vec![];
    let mut bad = 0;
    let mut finished = None;
    for line in raw.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            bad += 1;
            continue;
        };
        match row["reason"].as_str() {
            Some("build-finished") => finished = Some(row["success"].as_bool().unwrap_or(false)),
            Some("compiler-message") => {
                let m = &row["message"];
                match m["level"].as_str() {
                    Some("error" | "warning") => {}
                    Some("note" | "help" | "failure-note") => continue,
                    _ => {
                        bad += 1;
                        continue;
                    }
                }
                let Some(message) = m["message"].as_str() else {
                    bad += 1;
                    continue;
                };
                let span = m["spans"]
                    .as_array()
                    .and_then(|s| s.iter().find(|x| x["is_primary"] == true))
                    .unwrap_or(&Value::Null);
                items.push(Finding {
                    fingerprint: None,
                    change: Default::default(),
                    excluded: false,
                    tool: tool.into(),
                    message: message.into(),
                    code: m["code"]["code"].as_str().unwrap_or_default().into(),
                    file: span["file_name"].as_str().unwrap_or_default().into(),
                    line: span["line_start"].as_u64().unwrap_or_default(),
                    column: span["column_start"].as_u64().unwrap_or_default(),
                    severity: if m["level"] == "error" {
                        crate::outcome::Severity::Error
                    } else {
                        crate::outcome::Severity::Warning
                    },
                });
            }
            Some("compiler-artifact" | "build-script-executed") => {}
            _ => bad += 1,
        }
    }
    ensure!(finished.is_some(), "no build-finished event");
    Ok((items, bad, finished == Some(true)))
}
pub(crate) fn prepare(step: &Step, work: &Path, targets: &[String]) -> Result<Vec<String>> {
    let p = &step.settings;
    let ty = step.tool == "ty";
    let mut args = vec![];
    if ty {
        args.extend(["check".to_string(), "--output-format=sarif".into()]);
        if p.mode() == crate::outcome::ConfigMode::Burnish {
            let config = work.join("ty.toml");
            fs::write(&config, "")?;
            args.push(format!("--config-file={}", config.display()));
            for rule in &p.rules {
                args.push(format!("--error={rule}"))
            }
            for rule in &p.ignore {
                args.push(format!("--ignore={rule}"))
            }
        }
        args.push("--".into());
        args.extend_from_slice(targets)
    } else {
        let clippy = step.tool == "clippy";
        args.extend([
            if clippy { "clippy" } else { "check" }.to_string(),
            "--frozen".into(),
            "--message-format=json".into(),
        ]);
        if clippy && p.mode() == crate::outcome::ConfigMode::Burnish {
            args.push("--".into());
            for rule in &p.rules {
                args.push(format!("-Wclippy::{rule}"))
            }
            for rule in &p.ignore {
                args.push(format!("-Aclippy::{rule}"))
            }
        }
    }
    Ok(args)
}
pub(crate) fn parse(
    step: &Step,
    project: &Path,
    targets: &[String],
    out: std::process::Output,
) -> Result<Report> {
    let ty = step.tool == "ty";
    let mut r = Report {
        tool: step.tool.clone(),
        status: StepStatus::Failed,
        original: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        findings: vec![],
    };
    let parsed = if ty {
        Parser {
            format: "sarif".into(),
            ..Default::default()
        }
        .parse_in(&r.original, "ty", project, &step.directory)
        .map(|(rows, bad)| (rows, bad, true))
    } else {
        cargo(&r.original, &step.tool)
    };
    match parsed {
        Ok((mut rows, bad, built)) => {
            if !ty {
                for f in &mut rows {
                    if let Ok(path) = step.directory.join(&f.file).strip_prefix(project) {
                        f.file = path.to_string_lossy().into_owned()
                    }
                }
                if !targets.is_empty() {
                    rows.retain(|f| {
                        ((!built || !out.status.success())
                            && f.severity == crate::outcome::Severity::Error)
                            || targets.iter().any(|t| project.join(&f.file).starts_with(t))
                    })
                }
            }
            r.status = if !built || !(out.status.success() || ty && out.status.code() == Some(1)) {
                StepStatus::Failed
            } else if bad > 0 {
                StepStatus::Partial
            } else if !out.status.success() && rows.is_empty() {
                StepStatus::Failed
            } else if !rows.is_empty() {
                StepStatus::Findings
            } else {
                StepStatus::Passed
            };
            r.findings = rows;
        }
        Err(e) => {
            if out.status.success() {
                r.status = StepStatus::ParseFailed
            }
            r.stderr.push_str(&format!("\n{e}"))
        }
    }
    Ok(r)
}
#[test]
fn incomplete_build_is_not_clean() {
    assert!(cargo("", "cargo").is_err());
    assert!(
        cargo(r#"{"reason":"build-finished"}"#, "cargo")
            .unwrap()
            .0
            .is_empty()
    )
}

#[cfg(unix)]
#[test]
fn ty_crash_with_valid_diagnostics_is_still_a_failure() {
    use std::os::unix::process::ExitStatusExt;
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("a.py"), "print(a)").unwrap();
    let step:Step=serde_json::from_value(serde_json::json!({"tool":"ty","executable":"ty","source":"global","profile":"a","profile_source":"global","preset":"a","settings":{},"directory":t.path()})).unwrap();
    let doc = serde_json::json!({"runs":[{"results":[{"level":"error","ruleId":"missing","message":{"text":"name"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"a.py"},"region":{"startLine":1,"startColumn":1}}}]}]}]});
    for (code, expected) in [
        (256, StepStatus::Findings),
        (512, StepStatus::Failed),
        (9, StepStatus::Failed),
    ] {
        let out = std::process::Output {
            status: std::process::ExitStatus::from_raw(code),
            stdout: serde_json::to_vec(&doc).unwrap(),
            stderr: vec![],
        };
        let r = parse(&step, t.path(), &[], out).unwrap();
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.status, expected);
    }
}
