#![cfg(target_os = "macos")]
use std::{fs, process::Command};
#[test]
fn real_ruff_formats_and_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("src");
    fs::create_dir(&p).unwrap();
    let home = dir.path().join("home");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .arg("check")
            .arg(&p)
            .args(args)
            .output()
            .unwrap()
    };
    fs::write(p.join("test.py"), "x = 1\n").unwrap();
    let clean = run(&[]);
    assert!(clean.status.success(), "{clean:?}");
    fs::write(p.join("test.py"), "print(missing)\n").unwrap();
    for format in ["compact", "json", "original"] {
        let out = run(&["--format", format]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(String::from_utf8(out.stdout).unwrap().contains("F821"));
    }
    assert_eq!(run(&["--path", ".."]).status.code(), Some(2));
    assert_eq!(fs::read_dir(&p).unwrap().count(), 1);
    assert!(burnish::engine::resolve("missing-burnish-tool-123").is_err());
}

#[test]
fn custom_command_requires_trust() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let home = dir.path().join("settings");
    let mut s = burnish::settings::Settings::default();
    s.profiles
        .insert("local".into(), vec!["demo-standard".into()]);
    s.presets.insert("demo-standard".into(), Default::default());
    for trusted in [false, true] {
        s.tools.insert("demo".into(),serde_json::json!({"trusted":trusted,"executable":"/bin/echo","args":["[{\"message\":\"issue\"}]"],"parser":{"format":"json"}}));
        s.save(&home).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .arg("check")
            .arg(&project)
            .args(["--profile", "local"])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(if trusted { 1 } else { 2 }),
            "{out:?}"
        );
        assert_eq!(
            String::from_utf8(out.stdout).unwrap().contains("issue"),
            trusted
        )
    }
}

#[test]
fn real_rust_tools_with_frozen_project() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("rust");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        project.join("Cargo.lock"),
        "version = 4\n[[package]]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        project.join("src/lib.rs"),
        "pub fn value()->i32 {return 1;}",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", dir.path().join("home"))
        .arg("check")
        .arg(&project)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("needless_return"));
    assert!(!project.join("target").exists());
}

#[test]
fn pages_do_not_restart_or_change_a_run() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("src");
    fs::create_dir(&p).unwrap();
    fs::write(p.join("main.py"), "print(missing, other)\n").unwrap();
    let invoke = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", tmp.path().join("home"))
            .args(args)
            .args(["--format", "json", "--limit", "1"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let first = invoke(&["check", p.to_str().unwrap(), "--tool", "ruff"]);
    fs::write(p.join("main.py"), "").unwrap();
    let second = invoke(&["results", "1", "--offset", "1"]);
    assert_eq!(first["total"], 2);
    assert_eq!(second["remaining"], 0);
    assert_ne!(first["findings"], second["findings"]);
}

#[test]
fn clients_queue_cancel_and_exit() {
    use std::{thread, time::Duration};
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("home");
    let project = d.path().join("p");
    fs::create_dir(&project).unwrap();
    let mut s = burnish::settings::Settings::default();
    s.profiles
        .insert("slow".into(), vec!["demo-standard".into()]);
    s.presets.insert("demo-standard".into(), Default::default());
    s.tools.insert("demo".into(),serde_json::json!({"trusted":true,"executable":"/bin/sleep","args":["6"],"parser":{"format":"text"}}));
    s.save(&root).unwrap();
    let cli = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_burnish"));
        c.env("BURNISH_HOME", &root);
        c
    };
    let start = || {
        cli()
            .arg("check")
            .arg(&project)
            .args(["--profile", "slow"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let jobs = || {
        serde_json::from_slice::<Vec<serde_json::Value>>(
            &cli().arg("jobs").output().unwrap().stdout,
        )
        .unwrap()
    };
    let mut a = start();
    for _ in 0..40 {
        if !jobs().is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(30))
    }
    let mut b = start();
    for _ in 0..40 {
        if jobs().len() == 2 {
            break;
        }
        thread::sleep(Duration::from_millis(30))
    }
    let list = jobs();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1][3], "queued");
    for j in list.iter().rev() {
        assert!(
            cli()
                .arg("cancel")
                .arg(j[0].to_string())
                .status()
                .unwrap()
                .success()
        )
    }
    assert_eq!(a.wait().unwrap().code(), Some(2));
    assert_eq!(b.wait().unwrap().code(), Some(2));
    assert!(jobs().is_empty())
}

#[test]
fn bun_checks_never_run_package_scripts_or_reformat_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("app");
    fs::create_dir(&p).unwrap();
    fs::write(
        p.join("package.json"),
        r#"{"scripts":{"lint":"exit 42","fmt":"exit 42"}}"#,
    )
    .unwrap();
    let source = "if (true) {debugger;}";
    fs::write(p.join("app.ts"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", tmp.path().join("home"))
        .arg("check")
        .arg(&p)
        .args(["--level", "strict", "--format", "json"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains("no-debugger") && text.contains("File needs formatting"),
        "{text}"
    );
    assert_eq!(fs::read_to_string(p.join("app.ts")).unwrap(), source);
}

#[test]
fn errors_are_machine_readable_and_storage_cannot_overlap_project() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let output = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", &home)
        .arg("check")
        .arg(dir.path())
        .args(["--format", "json"])
        .output()
        .unwrap();
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["status"], 2);
    assert!(!home.exists());
}

#[test]
fn doctor_reports_removed_rules_without_mutating_settings() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("python");
    fs::create_dir(&project).unwrap();
    let home = dir.path().join("home");
    let mut s = burnish::settings::Settings::default();
    s.presets
        .get_mut("ruff-standard")
        .unwrap()
        .rules
        .push("REMOVED101".into());
    s.save(&home).unwrap();
    let before = fs::read(home.join("settings.toml")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", &home)
        .arg("doctor")
        .arg(&project)
        .args(["--tool", "ruff"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let steps: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(steps[0]["version"].as_str().unwrap().starts_with("ruff "));
    assert!(steps[0]["notes"].to_string().contains("REMOVED101"));
    assert_eq!(before, fs::read(home.join("settings.toml")).unwrap());
}

#[test]
fn filtered_results_track_exclusions_and_resolved_findings() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(project.join("pkg")).unwrap();
    let file = project.join("pkg/main.py");
    fs::write(&file, "print(missing)\n").unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", tmp.path().join("state"))
            .current_dir(&project)
            .args(args)
            .output()
            .unwrap()
    };
    let check = || cli(&["check", "--level", "light", "--format", "json"]);
    assert_eq!(check().status.code(), Some(1));
    assert!(
        cli(&[
            "exclude",
            "1",
            "--tool",
            "ruff",
            "--path",
            "pkg",
            "--directory",
            "--rule",
            "F821",
            "--reason",
            "legacy"
        ])
        .status
        .success()
    );
    let list = cli(&["exclusions"]);
    assert!(String::from_utf8(list.stdout).unwrap().contains("Agent"));
    assert_eq!(check().status.code(), Some(0));
    fs::write(file, "print(1)\n").unwrap();
    assert!(check().status.success());
    let page = cli(&[
        "results", "3", "--change", "resolved", "--search", "missing", "--sort", "severity",
        "--format", "json",
    ]);
    assert!(page.status.success(), "{page:?}");
    let data: serde_json::Value = serde_json::from_slice(&page.stdout).unwrap();
    assert_eq!(data["findings"][0]["code"], "F821");
}

#[test]
fn explicit_environment_launchers_keep_checks_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let p = root.join("demo");
    fs::create_dir(&p).unwrap();
    fs::write(p.join("app.py"), "print(undefined)\n").unwrap();
    for runner in ["uv", "mise"] {
        if burnish::engine::resolve(runner).is_err() {
            continue;
        }
        let mut settings = burnish::settings::Settings::default();
        settings
            .projects
            .entry(p.display().to_string())
            .or_default()
            .runners
            .insert("ruff".into(), runner.into());
        let home = root.join("state");
        settings.save(&home).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", home)
            .arg("check")
            .arg(&p)
            .args(["--level", "light"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{runner}: {out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("F821"));
        assert_eq!(fs::read_dir(&p).unwrap().count(), 1);
    }
}

#[test]
fn rustfmt_template_uses_installed_toolchain_with_private_home() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("project");
    let state = tmp.path().join("state");
    fs::create_dir(&root).unwrap();
    let mut settings = burnish::settings::Settings::default();
    settings.tools.insert("fmt".into(),serde_json::json!({"executable":"rustfmt","args":["--check","{target}"],"trusted":true,"parser":{"format":"text"},"findings":[1]}));
    settings
        .presets
        .insert("fmt-test".into(), Default::default());
    settings
        .profiles
        .insert("format".into(), vec!["fmt-test".into()]);
    settings.save(&state).unwrap();
    for (source, status) in [("pub fn ok() {}\n", 0), ("pub fn ok(){}\n", 1)] {
        fs::write(root.join("lib.rs"), source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &state)
            .arg("check")
            .arg(&root)
            .args(["--profile", "format", "--path", "lib.rs"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status), "{out:?}");
        assert_eq!(fs::read_to_string(root.join("lib.rs")).unwrap(), source);
    }
}

#[test]
fn python_and_typescript_leave_javascript_out() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir(&project).unwrap();
    for (name, body) in [
        ("app.py", "print(missing)\n"),
        ("web.ts", "debugger;"),
        ("other.js", "debugger;"),
    ] {
        fs::write(project.join(name), body).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", tmp.path().join("home"))
        .arg("check")
        .arg(project)
        .args(["--lang", "python,typescript", "--format", "json"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("web.ts") && text.contains("app.py"), "{text}");
    assert!(!text.contains("other.js"), "{text}");
}

#[test]
fn path_fallback_finds_cargo_and_clippy_without_rustup() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("repo");
    let bin = d.path().join("bin");
    fs::create_dir(&p).unwrap();
    fs::create_dir(&bin).unwrap();
    for name in ["cargo", "cargo-clippy"] {
        std::os::unix::fs::symlink("/usr/bin/true", bin.join(name)).unwrap();
    }
    let result = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("RUSTUP_HOME", d.path().join("empty"))
        .env("BURNISH_HOME", d.path().join("home"))
        .env("PATH", &bin)
        .arg("explain")
        .arg(&p)
        .args(["--lang", "rust"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let steps: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(steps[0]["executable"], bin.join("cargo").to_str().unwrap());
    assert_eq!(
        steps[1]["executable"],
        bin.join("cargo-clippy").to_str().unwrap()
    );
}

#[test]
fn failed_cargo_retains_errors_and_never_passes_warning_filter() {
    let d = tempfile::tempdir().unwrap();
    let project = d.path().join("project");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname='probe'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(
        project.join("Cargo.lock"),
        "version = 3\n[[package]]\nname='probe'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(project.join("src/lib.rs"), "pub fn f() {missing();}").unwrap();
    let call = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", d.path().join("state"))
            .args(args)
            .output()
            .unwrap()
    };
    let check = call(&[
        "check",
        project.to_str().unwrap(),
        "--level",
        "light",
        "--format",
        "json",
    ]);
    assert_eq!(check.status.code(), Some(2), "{check:?}");
    let data: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(data["findings"][0]["code"], "E0425", "{data}");
    assert_eq!(data["steps"][0]["status"], "failed");
    assert_eq!(
        call(&["results", "1", "--severity", "warning"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn tool_selection_cannot_hide_an_incomplete_run() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("project");
    fs::create_dir(&p).unwrap();
    let home = d.path().join("home");
    let mut s = burnish::settings::Settings::default();
    let mut steps = vec![];
    for (id, exe) in [("ok", "/usr/bin/true"), ("fail", "/usr/bin/false")] {
        s.tools.insert(id.into(),serde_json::json!({"trusted":true,"executable":exe,"args":[],"parser":{"format":"text"}}));
        let name = format!("{id}-standard");
        s.presets.insert(name.clone(), Default::default());
        steps.push(name);
    }
    s.profiles.insert("both".into(), steps);
    s.save(&home).unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", &home)
        .arg("check")
        .arg(p)
        .args(["--profile", "both", "--no-doctor"])
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(2));
    let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", home)
        .args(["results", "1", "--tool", "ok", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["status"], 0, "{json}");
    assert_eq!(json["run_status"], 2);
    assert_eq!(json["exit_code"], 2);
    assert_eq!(json["steps"].as_array().unwrap().len(), 1);
}

#[test]
fn scoped_custom_tools_respect_requested_files() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("project");
    fs::create_dir_all(p.join("src")).unwrap();
    for file in ["src/a.py", "src/b.py", "other.py"] {
        fs::write(p.join(file), "").unwrap();
    }
    let home = tmp.path().join("home");
    let run = |mode: Option<&str>, arg: &str, path: &str| {
        let mut s = burnish::settings::Settings::default();
        s.profiles
            .insert("custom".into(), vec!["demo-standard".into()]);
        s.presets.insert("demo-standard".into(), Default::default());
        let mut tool = serde_json::json!({"trusted":true,"executable":"/bin/echo","args":[arg],"parser":{"format":"json"}});
        if let Some(scope) = mode {
            tool["scope"] = scope.into();
        }
        s.tools.insert("demo".into(), tool);
        s.save(&home).unwrap();
        Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .arg("check")
            .arg(&p)
            .args([
                "--no-doctor",
                "--profile",
                "custom",
                "--path",
                path,
                "--format",
                "json",
            ])
            .output()
            .unwrap()
    };
    let rows =
        r#"[{"file":"src/a.py","message":"inside"},{"file":"other.py","message":"outside"}]"#;
    for mode in [None, Some("project"), Some("native")] {
        assert_eq!(run(mode, rows, "src").status.code(), Some(2));
    }
    let scoped = run(Some("filter"), rows, "src");
    assert_eq!(scoped.status.code(), Some(1), "{scoped:?}");
    let data: serde_json::Value = serde_json::from_slice(&scoped.stdout).unwrap();
    assert_eq!(data["total"], 1);
    assert_eq!(data["findings"][0]["file"], "src/a.py");
    assert_eq!(run(Some("filter"), rows, "src/b.py").status.code(), Some(0));
    assert_eq!(
        run(Some("filter"), r#"[{"message":"missing path"}]"#, "src")
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn offline_rule_lookup_and_versioned_discovery() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("project");
    fs::create_dir(&p).unwrap();
    let home = tmp.path().join("home");
    let mut settings = burnish::settings::Settings::default();
    settings
        .variables
        .insert("TEST".into(), "must-not-be-exported".into());
    settings.tools.insert("sample".into(),serde_json::json!({"executable":"/bin/echo","trusted":true,"args":["{target}"],"parser":{"format":"text"}}));
    settings.save(&home).unwrap();
    let run = |args: &[&str], code| {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .current_dir(&p)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        let row: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(row["schema_version"], 1);
        row
    };
    let ru = run(
        &["rule", "ruff", "F401", "--lang", "ru", "--format", "json"],
        0,
    );
    assert!(
        ru["description"]
            .as_str()
            .unwrap()
            .chars()
            .any(|ch| matches!(ch, 'а'..='я'))
    );
    assert_eq!(
        run(&["rule", "ruff", "UNKNOWN", "--format", "json"], 2)["status"],
        2
    );
    let inventory = run(&["capabilities", "--format", "json"], 0);
    assert!(!inventory.to_string().contains("must-not-be-exported"));
    let tools = inventory["tools"].as_array().unwrap();
    let custom = tools.iter().find(|v| v["id"] == "sample").unwrap();
    assert_eq!(custom["capabilities"]["scope"], "native");
    assert!(custom["version"].is_null());
    assert!(
        tools
            .iter()
            .any(|t| t["id"] == "ruff" && t["version"].is_string())
    );
}

#[test]
fn repeated_findings_follow_functions_and_report_ambiguity() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir(&project).unwrap();
    let check = |code: &str| {
        fs::write(project.join("a.py"), code).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .current_dir(&project)
            .env("BURNISH_HOME", tmp.path().join("state"))
            .args(["check", "--level", "light", "--format", "json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    check("def first():\n    print(missing)\ndef second():\n    print(missing)\n");
    let changed = check("def second():\n    print(missing)\ndef third():\n    print(missing)\n");
    assert_eq!(changed["findings"][0]["change"], "existing", "{changed}");
    assert_eq!(changed["findings"][1]["change"], "new");
    assert_eq!(changed["resolved"], 1);
    let dup = check("def second():\n    print(missing)\n    print(missing)\n");
    assert_eq!(dup["findings"][0]["change"], "ambiguous");
    assert_eq!(dup["findings"][1]["change"], "ambiguous");
    assert_eq!(dup["resolved"], 1);
    let filtered = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", tmp.path().join("state"))
        .args(["results", "3", "--new-only"])
        .output()
        .unwrap();
    assert_eq!(filtered.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&filtered.stderr).contains("ambiguous"));
}

#[test]
fn named_baselines_are_session_local_and_reject_mismatched_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir(&project).unwrap();
    let call = |args: &[&str], expected| {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", tmp.path().join("state"))
            .current_dir(&project)
            .args(["check", "--level", "light", "--format", "json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(expected), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    fs::write(project.join("a.py"), "print(missing)\n").unwrap();
    let a = call(&["--session", "a", "--save-as", "before"], 1);
    fs::write(project.join("a.py"), "print(42)\n").unwrap();
    let b = call(&["--session", "b", "--save-as", "before"], 0);
    let result = call(&["--session", "a", "--compare", "before"], 0);
    assert_eq!(result["compared_to"], a["id"]);
    assert_eq!(result["resolved"], 1);
    assert_eq!(call(&["--compare", "2"], 0)["compared_to"], b["id"]);
    call(&["--compare", "before"], 2);
    call(
        &["--session", "a", "--compare", "before", "--path", "a.py"],
        2,
    );
}
#[test]
fn bounded_json_pages_preserve_utf8_and_continue_without_new_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("a.py"), "print(переменная)\n".repeat(24)).unwrap();
    let call = |args: &[&str], limit: &str, expected| {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", tmp.path().join("state"))
            .current_dir(&project)
            .args(args)
            .args(["--format", "json", "--max-bytes", limit])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(expected), "{out:?}");
        assert!(out.stdout.len() + out.stderr.len() <= limit.parse().unwrap());
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let first = call(&["check", "--level", "light"], "1600", 1);
    let offset = first["next_offset"].as_u64().unwrap();
    assert!(offset > 0 && offset < 24);
    let next = call(
        &["results", "1", "--offset", &offset.to_string()],
        "1600",
        1,
    );
    assert_eq!(next["findings"][0]["line"], offset + 1);
    assert_eq!(call(&["results", "1"], "12", 2)["status"], 2);
    assert_eq!(call(&["results", "9999"], "12", 2)["status"], 2);
}

#[test]
fn history_preserves_timing_and_absent_doctor() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("a.py"), "print(1)").unwrap();
    for doctor in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_burnish"));
        cmd.env("BURNISH_HOME", tmp.path().join("state"))
            .current_dir(&project)
            .args(["check", "--level", "light"]);
        if !doctor {
            cmd.arg("--no-doctor");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let db = rusqlite::Connection::open(tmp.path().join("state/database/runs.sqlite")).unwrap();
        let body: String = db
            .query_row("SELECT body FROM runs ORDER BY id DESC LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let data: serde_json::Value = serde_json::from_str(&body).unwrap();
        let times = &data["timings"];
        assert_eq!(times["doctor_ms"].is_number(), doctor);
        assert_eq!(times["steps"][0]["tool"], "ruff");
        assert!(
            times["total_ms"].as_u64().unwrap()
                >= times["steps"][0]["elapsed_ms"].as_u64().unwrap()
        );
        assert!(times["steps"][0]["cache_nonempty"].is_boolean());
    }
}

#[test]
fn git_scope_reads_the_index_and_honors_changed_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("project");
    fs::create_dir(&p).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("/usr/bin/git")
            .current_dir(&p)
            .env("HOME", tmp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-q"]);
    let file = p.join("a space.py");
    fs::write(&file, "print(old)\nprint(1)\n").unwrap();
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "base",
    ]);
    fs::write(&file, "print(old)\nprint(staged)\n").unwrap();
    git(&["add", "."]);
    fs::write(&file, "print(old)\nprint(worktree)\n").unwrap();
    let index = fs::read(p.join(".git/index")).unwrap();
    let call = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .current_dir(&p)
            .env("BURNISH_HOME", tmp.path().join("state"))
            .args(["check", "--level", "light", "--format", "json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let staged = call(&["--staged", "--lines"]);
    assert_eq!(staged["total"], 1);
    assert!(
        staged["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("staged")
    );
    let current = call(&["--changed", "--lines"]);
    assert_eq!(current["total"], 1);
    assert!(
        current["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("worktree")
    );
    assert_eq!(call(&["--since", "HEAD"])["total"], 2);
    assert_eq!(index, fs::read(p.join(".git/index")).unwrap());
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        "print(old)\nprint(worktree)\n"
    );
    git(&["mv", "a space.py", "renamed.py"]);
    let renamed = call(&["--staged"]);
    assert_eq!(renamed["findings"][0]["file"], "renamed.py");
    git(&["rm", "--cached", "-f", "renamed.py"]);
    let deleted = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", tmp.path().join("state"))
        .current_dir(&p)
        .args(["check", "--level", "light", "--staged"])
        .output()
        .unwrap();
    assert_eq!(deleted.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&deleted.stderr).contains("no changed files"));
}

#[test]
fn unavailable_cache_respects_combined_output_budget() {
    let t = tempfile::tempdir().unwrap();
    let project = t.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("a.py"), "print(42)\n").unwrap();
    let state = t.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::write(
        state.join("settings.toml"),
        "schema=1\ncache='/Volumes/Burnish-missing-volume-for-cli-test/cache'\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", &state)
        .current_dir(project)
        .args([
            "check",
            "--level",
            "light",
            "--format",
            "agent",
            "--max-bytes",
            "12",
        ])
        .output()
        .unwrap();
    assert!(state.join("database/runs.sqlite").exists(), "{out:?}");
    assert!(out.stdout.len() + out.stderr.len() <= 12, "{out:?}");
}

#[test]
fn plan_commands_reject_storage_before_creating_or_migrating_files() {
    for action in ["doctor", "explain"] {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("state");
        fs::create_dir(&home).unwrap();
        fs::write(home.join("settings.toml"), "schema=0\n").unwrap();
        fs::write(t.path().join("a.py"), "print(1)").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .current_dir(t.path())
            .arg(action)
            .output()
            .unwrap();
        assert_eq!(
            fs::read_to_string(home.join("settings.toml")).unwrap(),
            "schema=0\n"
        );
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
        assert_eq!(out.status.code(), Some(2));
    }
}
#[test]
fn job_locks_preserve_unrelated_files_and_reject_redirected_directories() {
    for redirect in [true, false] {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("state");
        let project = t.path().join("project");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a.py"), "print(1)").unwrap();
        let jobs = home.join("jobs");
        if redirect {
            std::os::unix::fs::symlink(&project, &jobs).unwrap()
        } else {
            fs::create_dir(&jobs).unwrap()
        }
        fs::write(jobs.join("1"), "keep").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .current_dir(&project)
            .args(["check", "--level", "light"])
            .output()
            .unwrap();
        assert_eq!(
            fs::read_to_string(jobs.join("1")).as_deref().ok(),
            Some("keep")
        );
        assert_eq!(out.status.code(), Some(2));
    }
}
