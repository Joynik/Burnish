#![cfg(target_os = "macos")]

use burnish::{maintenance, settings::Settings};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::symlink,
    path::PathBuf,
    process::{Command, Output},
};

struct Fixture {
    _dir: tempfile::TempDir,
    project: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("demo");
        let home = dir.path().join("state");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("demo.py"), "print(missing)\n").unwrap();
        Self {
            _dir: dir,
            project,
            home,
        }
    }

    fn run(&self, action: &str, extra: &[&str]) -> Output {
        self.command(action, extra).output().unwrap()
    }

    fn command(&self, action: &str, extra: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_burnish"));
        cmd.env("BURNISH_HOME", &self.home)
            .arg(action)
            .arg(&self.project)
            .args(["--level", "light"])
            .args(extra);
        cmd
    }

    fn check(&self, hits: usize) -> Value {
        self.verify(self.run("check", &["--format", "json"]), hits)
    }

    fn verify(&self, out: Output, hits: usize) -> Value {
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["findings"][0]["code"], "F821");
        let db = rusqlite::Connection::open(self.home.join("database/runs.sqlite")).unwrap();
        let run = burnish::history::read(&db, report["id"].as_i64().unwrap()).unwrap();
        let times = run.timings.unwrap();
        assert_eq!(times.doctor_reused, hits);
        assert_eq!(times.steps[0].reused, 0);
        serde_json::to_value(&run.plan[0]).unwrap()
    }
}

#[test]
fn automatic_reuse_preserves_warnings_and_does_not_reuse_findings() {
    let f = Fixture::new();
    let mut settings = Settings::default();
    settings
        .presets
        .get_mut("ruff-light")
        .unwrap()
        .rules
        .push("AIR003".into());
    settings.save(&f.home).unwrap();
    let first = f.check(0);
    assert!(first["notes"].to_string().contains("AIR003"));
    assert_eq!(f.check(1), first);
    let manual = f.run("doctor", &[]);
    assert!(manual.status.success());
    let fresh: Value = serde_json::from_slice(&manual.stdout).unwrap();
    assert_eq!(fresh[0]["coverage"], first["coverage"]);
    settings.presets.get_mut("ruff-light").unwrap().rules.pop();
    settings.save(&f.home).unwrap();
    assert!(!f.check(0)["notes"].to_string().contains("AIR003"));
    f.check(1);
    fs::write(f.project.join("demo.py"), "print(1)\n").unwrap();
    assert!(f.run("check", &[]).status.success());
    assert_eq!(fs::read_dir(&f.project).unwrap().count(), 1);
}

#[test]
fn replacing_binary_and_clearing_cache_force_fresh_probes() {
    let f = Fixture::new();
    let mut settings = Settings::default();
    let bin = f.home.with_file_name("ruff");
    let original = burnish::engine::resolve("ruff").unwrap();
    fs::copy(&original, &bin).unwrap();
    settings
        .paths
        .insert("ruff".into(), bin.display().to_string());
    settings.save(&f.home).unwrap();
    f.check(0);
    f.check(1);
    let replacement = bin.with_extension("new");
    fs::copy(&original, &replacement).unwrap();
    fs::File::open(&replacement)
        .unwrap()
        .set_modified(bin.metadata().unwrap().modified().unwrap())
        .unwrap();
    fs::rename(replacement, &bin).unwrap();
    f.check(0);
    f.check(1);
    let base = f.home.join("cache");
    maintenance::clean(&base, 0, 0).unwrap();
    assert!(
        !fs::read_dir(base.join("burnish-v1"))
            .unwrap()
            .flatten()
            .any(|entry| entry.path().extension().is_some_and(|ext| ext == "doctor"))
    );
    f.check(0);
    fs::remove_file(bin).unwrap();
    assert_eq!(f.run("check", &[]).status.code(), Some(2));
}

#[test]
fn damaged_cache_is_optional_and_cannot_hide_invalid_catalogs_or_unsafe_storage() {
    let f = Fixture::new();
    f.check(0);
    let cache = fs::read_dir(f.home.join("cache/burnish-v1"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "doctor"))
        .unwrap();
    fs::write(&cache, b"broken").unwrap();
    f.check(0);
    f.check(1);
    fs::remove_file(&cache).unwrap();
    let source = f.project.join("demo.py");
    symlink(&source, &cache).unwrap();
    f.check(0);
    assert_eq!(fs::read_to_string(source).unwrap(), "print(missing)\n");
    fs::remove_file(cache).unwrap();
    f.check(0);
    let packages = f.home.join("packages");
    fs::create_dir_all(&packages).unwrap();
    let slot = packages.join("rules-ruff.json");
    fs::write(&slot, r#"{"active":"invalid catalog"}"#).unwrap();
    assert_eq!(f.run("check", &[]).status.code(), Some(2));
    fs::remove_file(slot).unwrap();
    let invalid = Settings {
        temporary: f.project.display().to_string(),
        ..Default::default()
    };
    invalid.save(&f.home).unwrap();
    let out = f.run("check", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("storage inside project"));
}

#[test]
fn changed_environment_expiration_and_zero_quota_prevent_reuse() {
    use std::time::{Duration, SystemTime};
    let f = Fixture::new();
    f.check(0);
    f.check(1);
    let changed = || {
        f.command("check", &["--format", "json"])
            .env(
                "PATH",
                format!("/fixture/bin:{}", std::env::var("PATH").unwrap()),
            )
            .output()
            .unwrap()
    };
    f.verify(changed(), 0);
    f.verify(changed(), 1);
    f.check(0);
    let lease = maintenance::Cache::for_tool(
        &f.project.canonicalize().unwrap(),
        &f.home.join("cache"),
        "ruff",
    )
    .unwrap();
    let path = lease.path.with_extension("doctor");
    drop(lease);
    let expired = SystemTime::now() - Duration::from_secs(86401);
    fs::File::open(&path)
        .unwrap()
        .set_modified(expired)
        .unwrap();
    f.check(0);
    f.check(1);
    Settings {
        cache_mb: 0,
        ..Default::default()
    }
    .save(&f.home)
    .unwrap();
    f.check(0);
    assert!(!path.exists());
    f.check(0);
}

#[test]
fn version_wrappers_are_probed_on_every_run_and_fail_closed() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let mut settings = Settings::default();
    let wrapper = f.home.with_file_name("wrapper");
    let ruff = burnish::engine::resolve("ruff").unwrap();
    fs::write(
        &wrapper,
        format!(
            r#"#!/bin/sh
if [ "$1" = --version ]; then
  /bin/cat version.txt || exit 1
  exit 0
fi
exec "{}" "$@"
"#,
            ruff.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    settings
        .paths
        .insert("ruff".into(), wrapper.display().to_string());
    settings.save(&f.home).unwrap();
    let version = f.project.join("version.txt");
    for value in ["ruff 1", "ruff 2"] {
        fs::write(&version, value).unwrap();
        assert_eq!(f.check(0)["version"], value);
    }
    fs::remove_file(version).unwrap();
    let out = f.run("check", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("version check failed"));
}
