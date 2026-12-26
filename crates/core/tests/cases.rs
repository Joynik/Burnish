use burnish::{
    cases::{self, Case, Event, Expected, Sample},
    custom::Tool,
    outcome::StepStatus::*,
};
use serde_json::json;

fn tool() -> Tool {
    serde_json::from_value(json!({
        "executable":"/missing/do-not-run","trusted":false,"args":["{secret}"],
        "parser":{"format":"json","fields":{"severity":"level","rule":"code"}},
        "findings":[1]
    }))
    .unwrap()
}
fn sample(event: Event, stdout: &str) -> Sample {
    Sample {
        event,
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

#[test]
fn offline_cases_respect_stream_exit_codes_partial_output_and_timeouts() {
    let mut t = tool();
    for (event, raw, status, n) in [
        (Event::Exit(0), "[]", Passed, 0),
        (Event::Exit(0), "", ParseFailed, 0),
        (Event::Exit(0), "not json", ParseFailed, 0),
        (Event::Exit(1), "[]", ParseFailed, 0),
        (Event::Exit(1), r#"[{"message":"bad"}]"#, Findings, 1),
        (Event::Exit(0), r#"[{},{"message":"ok"}]"#, Partial, 1),
        (Event::Exit(2), r#"[{"message":"bad"}]"#, Failed, 0),
        (Event::Timeout, "[]", TimedOut, 0),
    ] {
        let actual = sample(event, raw).observe("sample", &t).unwrap();
        assert_eq!((actual.status, actual.count), (status, Some(n)), "{raw}");
    }
    t.stream = "stderr".into();
    let mut input = sample(Event::Exit(1), "ignored");
    input.stderr = r#"[{"code":2086,"level":"warning","message":"Quote $file"}]"#.into();
    let actual = input.observe("shellcheck", &t).unwrap();
    let mut expected = Expected {
        status: Findings,
        count: None,
        rule: Some("2086".into()),
        severity: Some("warning".into()),
    };
    assert!(expected.matches(&actual));
    expected.severity = Some("info".into());
    assert!(!expected.matches(&actual));
    assert!(!t.trusted);
}

#[test]
fn local_cases_round_trip_by_id_and_reject_stale_or_invalid_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let case = Case {
        name: "timeout".into(),
        sample: sample(Event::Timeout, ""),
        expected: Expected {
            status: TimedOut,
            count: Some(0),
            rule: None,
            severity: None,
        },
    };
    let suite = vec![case.clone()];
    cases::save(root, "demo", &[], &suite).unwrap();
    assert_eq!(cases::load(root, "demo").unwrap(), suite);
    assert!(cases::load(root, "other").unwrap().is_empty());
    assert!(cases::save(root, "demo", &[], &[]).is_err());
    assert!(cases::save(root, "demo", &suite, &[case.clone(), case]).is_err());
    assert!(cases::save(root, "../settings", &[], &suite).is_err());
    assert_eq!(cases::load(root, "demo").unwrap(), suite);
    assert!(!root.join("settings.toml").exists());
    cases::save(root, "demo", &suite, &[]).unwrap();
    assert!(cases::load(root, "demo").unwrap().is_empty());
}

#[test]
fn invalid_expectations_are_not_silently_dropped() {
    assert!(
        serde_json::from_value::<Expected>(json!({"status":"findings","severty":"warning"}))
            .is_err()
    );
    for bad in [
        json!({"status":"passed","count":1}),
        json!({"status":"findings","count":0,"rule":"X"}),
        json!({"status":"skipped"}),
    ] {
        assert!(
            serde_json::from_value::<Expected>(bad)
                .unwrap()
                .validate()
                .is_err()
        );
    }
}

#[cfg(unix)]
#[test]
fn redirected_fixture_storage_cannot_overwrite_another_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("tool-tests");
    std::fs::create_dir(&folder).unwrap();
    let sentinel = root.join("sentinel");
    std::fs::write(&sentinel, "[]").unwrap();
    std::os::unix::fs::symlink(&sentinel, folder.join("demo.json")).unwrap();
    assert!(cases::load(root, "demo").is_err());
    assert!(cases::save(root, "demo", &[], &[]).is_err());
    assert_eq!(std::fs::read_to_string(sentinel).unwrap(), "[]");
}

#[cfg(target_os = "macos")]
#[test]
fn live_capture_keeps_raw_stderr_and_nonzero_exit_without_persisting_trust() {
    const CHILD: &str = "BURNISH_CASE_PREVIEW_TEST";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "1")
            .env("BURNISH_HOME", dir.path().join("home"))
            .arg("--exact")
            .arg("live_capture_keeps_raw_stderr_and_nonzero_exit_without_persisting_trust")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        return;
    }
    use burnish::{custom::Preview, desktop_api::dispatch};
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap();
    let mut settings = dispatch("load", json!(null)).unwrap();
    settings["projects"][project.display().to_string()] = json!({});
    let settings = dispatch("save", settings).unwrap();
    let mut input = json!({"project":project,"definition":{"executable":"/usr/bin/false","trusted":true,"args":[],"findings":[1],"parser":{"format":"json"},"stream":"stderr"}});
    let output: Preview =
        serde_json::from_value(dispatch("preview_tool", input.clone()).unwrap()).unwrap();
    let fixture = output.sample().unwrap();
    assert_eq!(fixture.event, Event::Exit(1));
    assert!(fixture.stderr.is_empty() && !output.report.stderr.is_empty());
    assert_eq!(output.report.status, ParseFailed);
    input["definition"]["trusted"] = false.into();
    let offline: Tool = serde_json::from_value(input["definition"].clone()).unwrap();
    assert_eq!(
        fixture.observe("demo", &offline).unwrap().status,
        ParseFailed
    );
    assert!(dispatch("preview_tool", input).is_err());
    assert_eq!(dispatch("load", json!(null)).unwrap(), settings);
    assert_eq!(dispatch("history", json!(null)).unwrap(), json!([]));
}
