#![cfg(target_os = "macos")]
use burnish::{history, settings::Settings};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    project: PathBuf,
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
            home,
            project,
        }
    }
    fn run(&self, args: &[&str], code: i32) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &self.home)
            .current_dir(&self.project)
            .args(args)
            .args(["--format", "json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"))
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.home.join("database/runs.sqlite")).unwrap()
    }
}

#[test]
fn same_count_rule_change_is_visible_and_saved_replay_is_one_shot() {
    let f = Fixture::new();
    let mut settings = Settings::default();
    settings.presets.get_mut("ruff-light").unwrap().rules = vec!["F821".into()];
    settings.save(&f.home).unwrap();
    fs::write(f.project.join(".python-version"), "3.13.1\n").unwrap();
    f.run(
        &[
            "check",
            "--level",
            "light",
            "--path",
            "demo.py",
            "--save-as",
            "first",
        ],
        1,
    );
    let original = history::read(&f.db(), 1).unwrap();
    let snapshot = original.snapshot.as_ref().unwrap();
    assert!(snapshot.request.comparison.save_as.is_none());
    assert!(snapshot.runtimes.values().any(|v| v == "3.13.1"));
    assert_eq!(snapshot.request.path, vec![PathBuf::from("demo.py")]);
    assert!(
        original.timings.as_ref().unwrap().arguments["ruff"].contains(&"--select=F821".to_owned())
    );
    settings.presets.get_mut("ruff-light").unwrap().rules = vec!["F401".into()];
    settings.save(&f.home).unwrap();
    let bytes = fs::read(f.home.join("settings.toml")).unwrap();
    let changes = f.run(&["replay", "1"], 0);
    let row = &changes["differences"][0];
    assert_eq!(row["field"], "rules");
    assert_eq!(row["added"], json!(["F401"]));
    assert_eq!(row["removed"], json!(["F821"]));
    f.run(&["replay", "1", "--run"], 2);
    let saved = f.run(&["replay", "1", "--saved", "--run"], 1);
    assert_eq!(saved["id"], 2);
    assert_eq!(saved["findings"][0]["code"], "F821");
    let current = f.run(&["replay", "1", "--run", "--accept-changes"], 0);
    assert_eq!(current["id"], 3);
    let copy = history::read(&f.db(), 2).unwrap().snapshot.unwrap();
    assert!(copy.saved_settings);
    assert_eq!(copy.repeated_from, Some(1));
    assert_eq!(fs::read(f.home.join("settings.toml")).unwrap(), bytes);
    assert_eq!(
        serde_json::to_value(history::read(&f.db(), 1).unwrap()).unwrap(),
        serde_json::to_value(original).unwrap()
    );
}

#[test]
fn replay_never_restores_custom_trust_or_persists_variable_values() {
    let f = Fixture::new();
    let mut s = Settings::default();
    s.profiles
        .insert("demo".into(), vec!["sample-light".into()]);
    s.presets.insert("sample-light".into(), Default::default());
    s.variables.insert("secret".into(), "private-value".into());
    s.tools.insert("sample".into(),json!({"trusted":true,"executable":"/usr/bin/true","args":["{secret}"],"parser":{"format":"text"}}));
    s.save(&f.home).unwrap();
    f.run(&["check", "--profile", "demo", "--no-doctor"], 0);
    let old = history::read(&f.db(), 1).unwrap();
    assert!(
        !serde_json::to_string(&old)
            .unwrap()
            .contains("private-value")
    );
    assert_eq!(old.timings.unwrap().arguments["sample"], ["<redacted>"]);
    s.tools.get_mut("sample").unwrap()["trusted"] = false.into();
    s.save(&f.home).unwrap();
    let rejected = f.run(
        &[
            "replay",
            "1",
            "--saved",
            "--run",
            "--accept-commands",
            "--accept-changes",
        ],
        2,
    );
    assert!(rejected.to_string().contains("untrusted"));
    s.tools.get_mut("sample").unwrap()["trusted"] = true.into();
    s.variables.insert("secret".into(), "changed".into());
    s.save(&f.home).unwrap();
    let preview = f.run(&["replay", "1", "--saved"], 0);
    assert_eq!(preview["changed_commands"], json!(["sample"]));
    f.run(&["replay", "1", "--saved", "--run", "--accept-changes"], 2);
    assert_eq!(history::list(&f.db()).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn legacy_run_keeps_its_scope_and_cannot_offer_saved_settings() {
    let f = Fixture::new();
    f.run(&["check", "--level", "light", "--path", "demo.py"], 1);
    f.db()
        .execute("UPDATE runs SET body=json_remove(body,'$.snapshot')", [])
        .unwrap();
    let old = f.run(&["replay", "1"], 0);
    assert_eq!(old["legacy"], true);
    assert_eq!(old["request"]["level"], "light");
    assert_eq!(old["request"]["path"].as_array().unwrap().len(), 1);
    f.run(&["replay", "1", "--saved"], 2);
    f.run(&["replay", "1", "--run", "--accept-changes"], 1);
}

#[test]
fn queued_replay_stops_if_the_profile_changes_after_preview() {
    let f = Fixture::new();
    f.run(&["check", "--level", "light"], 1);
    let db = f.db();
    let lock = burnish::jobs::Job::start(
        &db,
        &f.home,
        &f.project.canonicalize().unwrap(),
        burnish::outcome::Source::Desktop,
    )
    .unwrap();
    let process = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .env("BURNISH_HOME", &f.home)
        .args(["replay", "1", "--run"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let queued = loop {
        let n: i64 = db
            .query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get(0))
            .unwrap();
        if n == 2 || std::time::Instant::now() >= deadline {
            break n == 2;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let mut live = Settings::default();
    live.presets.get_mut("ruff-light").unwrap().rules = vec!["F401".into()];
    live.save(&f.home).unwrap();
    drop(lock);
    let out = process.wait_with_output().unwrap();
    assert!(queued, "{out:?}");
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("refresh replay"),
        "{out:?}"
    );
    assert_eq!(history::list(&db).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn preview_leaves_the_execution_cache_available_to_the_worker() {
    let f = Fixture::new();
    f.run(&["check", "--level", "light"], 1);
    let cache = f.home.join("cache");
    burnish::maintenance::clean(&cache, 0, 0).unwrap();
    f.run(&["replay", "1"], 0);
    assert!(
        !cache
            .join("burnish-v1")
            .read_dir()
            .unwrap()
            .flatten()
            .any(|item| item
                .path()
                .extension()
                .is_some_and(|ext| ext == "lease" || ext == "doctor")),
        "A preview outside the queue must not acquire execution cache leases"
    );
}

#[test]
fn replacing_a_command_without_changing_size_or_mtime_requires_review() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let program = f.home.with_file_name("sample");
    fs::write(&program, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let mut s = Settings::default();
    s.profiles
        .insert("demo".into(), vec!["sample-light".into()]);
    s.presets.insert("sample-light".into(), Default::default());
    s.tools.insert(
        "sample".into(),
        json!({"trusted":true,"executable":program,"args":[],"parser":{"format":"text"}}),
    );
    s.save(&f.home).unwrap();
    f.run(&["check", "--profile", "demo", "--no-doctor"], 0);
    assert_eq!(f.run(&["replay", "1"], 0)["changed_commands"], json!([]));
    let replacement = program.with_extension("new");
    fs::write(&replacement, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&replacement, program.metadata().unwrap().permissions()).unwrap();
    fs::File::open(&replacement)
        .unwrap()
        .set_modified(program.metadata().unwrap().modified().unwrap())
        .unwrap();
    fs::rename(replacement, &program).unwrap();
    assert_eq!(
        f.run(&["replay", "1"], 0)["changed_commands"],
        json!(["sample"])
    );
    f.run(&["replay", "1", "--run", "--accept-changes"], 2);
    assert_eq!(history::list(&f.db()).unwrap().as_array().unwrap().len(), 1);
}
