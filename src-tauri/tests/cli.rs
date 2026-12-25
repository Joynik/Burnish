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
    assert!(my_project::engine::resolve("missing-burnish-tool-123").is_err());
}

#[test]
fn custom_command_requires_trust() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let home = dir.path().join("settings");
    let mut s = my_project::settings::Settings::default();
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
