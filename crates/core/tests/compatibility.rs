#![cfg(unix)]
use burnish::{adapters, engine::Report, outcome::StepStatus, settings::Settings};
use serde_json::{Value, json};
use std::{
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{ExitStatus, Output},
};

fn parse(tool: &str, raw: &str, code: i32) -> Report {
    let root = Path::new("/fixture");
    let step = serde_json::from_value(json!({"tool":tool,"executable":tool,"source":"global",
        "profile":"a","profile_source":"global","preset":"a","settings":{},"directory":root}))
    .unwrap();
    let settings = Settings::default();
    let ctx = adapters::Context {
        step: &step,
        settings: &settings,
        project: root,
        identity: root,
        work: root,
        cache: root,
        targets: &[],
    };
    let out = Output {
        stdout: raw.as_bytes().to_vec(),
        stderr: vec![],
        status: ExitStatus::from_raw(code << 8),
    };
    adapters::resolve(tool, &settings)
        .unwrap()
        .parse(&ctx, out)
        .unwrap()
}

// Captured offline. Paths are relative and Cargo records omit build metadata.
#[test]
fn versioned_diagnostics_survive_additive_fields_but_not_truncation() {
    for (tool, raw, exit, rule, file) in [
        (
            "ruff",
            include_str!("fixtures/ruff-0.17.8.json"),
            1,
            "F821",
            "demo.py",
        ),
        (
            "ty",
            include_str!("fixtures/ty-1.5.0.json"),
            1,
            "unresolved-reference",
            "demo.py",
        ),
        (
            "cargo",
            include_str!("fixtures/cargo-1.101.0.jsonl"),
            0,
            "unused_variables",
            "src/lib.rs",
        ),
        (
            "clippy",
            include_str!("fixtures/clippy-0.1.101.jsonl"),
            0,
            "clippy::needless_return",
            "src/lib.rs",
        ),
    ] {
        let report = parse(tool, raw, exit);
        assert_eq!(
            report.status,
            StepStatus::Findings,
            "{tool}: {}",
            report.stderr
        );
        assert_eq!(report.findings.len(), 1);
        let row = &report.findings[0];
        assert_eq!(
            (&*row.tool, &*row.file, &*row.code, row.line),
            (tool, file, rule, 1)
        );
        let mut record = serde_json::Deserializer::from_str(raw)
            .into_iter::<Value>()
            .next()
            .unwrap()
            .unwrap();
        let diagnostic = match tool {
            "ruff" => &mut record[0],
            "ty" => &mut record["runs"][0]["results"][0],
            _ => &mut record["message"],
        };
        diagnostic["future_metadata"] = json!({"v":2});
        let mut extended = record.to_string();
        if exit == 0 {
            extended.push('\n');
            extended.push_str(raw.lines().last().unwrap());
        }
        let updated = parse(tool, &extended, exit);
        assert_eq!(updated.status, StepStatus::Findings);
        assert_eq!(updated.findings, report.findings);
        assert_eq!(updated.original, extended);
        assert!(
            !parse(tool, &raw[..raw.len() / 2], 0).status.complete(),
            "{tool}"
        );
    }
}

#[test]
fn broken_compiler_messages_cannot_pass_as_clean_builds() {
    for tool in ["cargo", "clippy"] {
        for message in [
            json!(null),
            json!({"message":"missing level"}),
            json!({"level":42}),
        ] {
            let raw = format!(
                "{}\n{}",
                json!({"reason":"compiler-message","message":message}),
                json!({"reason":"build-finished","success":true})
            );
            assert_eq!(
                parse(tool, &raw, 0).status,
                StepStatus::Partial,
                "{tool}: {raw}"
            );
        }
    }
}
