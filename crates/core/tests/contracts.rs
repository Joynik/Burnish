use burnish::{engine::Run, history, outcome::StepStatus, output, settings::Settings, store};
use serde_json::{Value, json};

fn sample() -> Run {
    serde_json::from_value(json!({
        "id":7,"project":"/fixture","targets":["a.py","b.py"],
        "plan":[{"tool":"ruff","executable":"/missing/ruff","version":"1.0","source":"global",
            "profile":"a","profile_source":"global","preset":"a","settings":{},"directory":"/fixture"}],
        "reports":[{"tool":"ruff","status":"findings","original":"raw\n","stderr":"notice\n",
            "findings":[{"tool":"ruff","file":"a.py","line":1,"column":7,"code":"F821",
            "message":"undefined","severity":"error"}]}]
    })).unwrap()
}

fn options(value: Value) -> output::Options {
    serde_json::from_value(value).unwrap()
}

#[test]
fn public_output_contracts() {
    let run = sample();
    for (format, stdout, stderr) in [
        (
            "compact",
            "#7 total=1 returned=1 remaining=0 resolved=0\nruff findings\na.py:1:7 error ruff F821 undefined\n",
            "",
        ),
        ("original", "raw\n", "notice\n"),
    ] {
        let out = output::render(&run, options(json!({"format":format}))).unwrap();
        assert_eq!(
            (
                out.stdout.as_str(),
                out.stderr.as_str(),
                out.code,
                out.remaining
            ),
            (stdout, stderr, 1, 0)
        );
    }
    let out = output::render(&run, options(json!({"format":"json"}))).unwrap();
    assert_eq!((out.stderr.as_str(), out.code, out.remaining), ("", 1, 0));
    assert_eq!(
        serde_json::from_str::<Value>(&out.stdout).unwrap(),
        json!({
            "schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),
            "id":7,"project":"/fixture","git_scope":null,"status":1,"run_status":1,"exit_code":1,
            "compared_to":null,"warning":"","resolved":0,"total":1,"remaining":0,"next_offset":null,"returned":1,
            "findings":[{"tool":"ruff","file":"a.py","line":1,"column":7,"code":"F821","message":"undefined",
                "severity":"error","excluded":false,"change":""}],
            "steps":[{"tool":"ruff","version":"1.0","coverage":null,"status":"findings","error":""}]
        })
    );
}

#[test]
fn exclusion_partitions_and_filters_preserve_run_status() {
    let mut run = sample();
    let seed = run.reports[0].findings[0].clone();
    for mask in 0u8..8 {
        run.reports[0].findings = ["error", "warning", "info"]
            .into_iter()
            .enumerate()
            .map(|(i, severity)| {
                let mut row = seed.clone();
                row.severity = severity.to_string().into();
                row.line = i as u64 + 1;
                row.excluded = mask & (1 << i) != 0;
                row
            })
            .collect();
        for (severity, bits) in [
            (None, 7),
            (Some("error"), 1),
            (Some("warning"), 2),
            (Some("info"), 4),
        ] {
            for (include, only, selection) in
                [(false, false, !mask), (false, true, mask), (true, false, 7)]
            {
                for (search, matching) in [("UNDEFINED", 7), ("absent", 0)] {
                    let out = output::render(
                        &run,
                        options(json!({"format":"json","severity":severity,
                        "search":search,"include_excluded":include,"excluded_only":only})),
                    )
                    .unwrap();
                    let data: Value = serde_json::from_str(&out.stdout).unwrap();
                    let expected = selection & bits & matching;
                    let lines = data["findings"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .fold(0u8, |acc, f| acc | (1 << (f["line"].as_u64().unwrap() - 1)));
                    assert_eq!(lines, expected);
                    assert_eq!(data["total"], expected.count_ones());
                    assert_eq!(data["run_status"], u8::from(mask != 7));
                    assert_eq!(out.code, u8::from(expected != 0));
                }
            }
        }
    }
}

#[test]
fn saved_pages_ignore_target_order_and_reject_incomplete_comparisons() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::default();
    let db = store::open(
        &dir.path().join("data"),
        &dir.path().join("project"),
        &settings,
    )
    .unwrap();
    let mut first = sample();
    history::record(&db, &mut first, &settings).unwrap();
    history::pin(&db, first.id).unwrap();
    let mut next = sample();
    next.targets.reverse();
    history::record(&db, &mut next, &settings).unwrap();
    assert_eq!(next.compared_to, Some(first.id));
    for status in [
        StepStatus::Failed,
        StepStatus::Partial,
        StepStatus::Cancelled,
        StepStatus::ParseFailed,
        StepStatus::Skipped,
        StepStatus::TimedOut,
    ] {
        let mut incomplete = sample();
        incomplete.reports[0].status = status;
        incomplete.reports[0].findings.clear();
        history::record(&db, &mut incomplete, &settings).unwrap();
        assert!(incomplete.compared_to.is_none() && incomplete.resolved.is_empty());
        assert!(history::pin(&db, incomplete.id).is_err());
        assert!(
            output::saved(
                &db,
                incomplete.id,
                options(json!({"format":"json","new_only":true}))
            )
            .is_err()
        );
        assert_eq!(
            output::saved(&db, incomplete.id, options(json!({"format":"compact"})))
                .unwrap()
                .code,
            2
        );
    }
    let writes = db.total_changes();
    for format in ["json", "original", "compact"] {
        for offset in [0, 1, 2] {
            let args = || options(json!({"format":format,"offset":offset,"limit":1}));
            let expected = output::render(&next, args()).unwrap();
            for _ in 0..2 {
                let out = output::saved(&db, next.id, args()).unwrap();
                assert_eq!(out.stdout, expected.stdout);
                assert_eq!(out.stderr, expected.stderr);
                assert_eq!(out.code, expected.code);
            }
        }
    }
    assert_eq!(db.total_changes(), writes);
}
