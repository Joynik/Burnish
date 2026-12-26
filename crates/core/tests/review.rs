#![cfg(target_os = "macos")]
use burnish::settings::Settings;
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Repo {
    _dir: tempfile::TempDir,
    p: PathBuf,
    home: PathBuf,
}
impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let p = root.join("project");
        let home = root.join("state");
        fs::create_dir(&p).unwrap();
        let r = Self { _dir: dir, p, home };
        r.git(&["init", "-q"]);
        r
    }
    fn write(&self, path: &str, body: &str) {
        fs::write(self.p.join(path), body).unwrap()
    }
    fn git(&self, args: &[&str]) {
        let o = Command::new("/usr/bin/git")
            .current_dir(&self.p)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}")
    }
    fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "base"])
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_burnish"));
        c.current_dir(&self.p).env("BURNISH_HOME", &self.home);
        c
    }
    fn cli(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }
    fn json(&self, args: &[&str], code: i32) -> Value {
        let o = self
            .cmd()
            .args(args)
            .args(["--format", "json"])
            .output()
            .unwrap();
        let d: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|_| panic!("{o:?}"));
        assert_eq!(o.status.code(), Some(code), "{d}");
        d
    }
    fn custom(&self, tool: Value) -> Settings {
        let mut s = Settings::default();
        s.tools.insert("sample".into(), tool);
        s.presets.insert("sample-a".into(), Default::default());
        s.profiles.insert("demo".into(), vec!["sample-a".into()]);
        s.save(&self.home).unwrap();
        s
    }
}
#[test]
fn git_color_cannot_hide_diagnostics() {
    let r = Repo::new();
    for f in ["a b.py", "й.py"] {
        r.write(f, "print(1)\n")
    }
    r.commit();
    r.git(&["config", "color.ui", "always"]);
    for f in ["a b.py", "й.py"] {
        r.write(f, "print(missing)\n")
    }
    let d = r.json(&["check", "--changed", "--lines", "--level", "light"], 1);
    assert_eq!(d["total"], 2);
}
#[test]
fn binary_diffs_never_report_clean_lines() {
    let r = Repo::new();
    r.write(".gitattributes", "*.py -diff\n");
    r.write("f.py", "print(1)\n");
    r.commit();
    r.write("f.py", "print(missing)\n");
    assert_eq!(
        r.cli(&["check", "--changed", "--lines", "--level", "light"])
            .status
            .code(),
        Some(2)
    );
}
#[test]
fn staged_vars_belong_to_the_registered_project() {
    let r = Repo::new();
    r.write("f.py", "print(1)");
    r.git(&["add", "."]);
    let mut s=r.custom(serde_json::json!({"executable":"/bin/echo","trusted":true,"args":["{value}","{target}"],"parser":{"format":"text"}}));
    s.variables.insert("value".into(), "global".into());
    s.projects
        .entry(r.p.display().to_string())
        .or_default()
        .variables
        .insert("value".into(), "local".into());
    s.save(&r.home).unwrap();
    let o = r.cli(&[
        "check",
        "--staged",
        "--profile",
        "demo",
        "--format",
        "original",
    ]);
    assert!(o.stdout.starts_with(b"local "), "{o:?}");
}
#[test]
fn staged_doctor_uses_index_manifest() {
    let r = Repo::new();
    r.write(
        "Cargo.toml",
        "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n",
    );
    r.write(
        "Cargo.lock",
        "version = 3\n[[package]]\nname='demo'\nversion='0.1.0'\n",
    );
    fs::create_dir(r.p.join("src")).unwrap();
    r.write("src/lib.rs", "pub fn ok() {}\n");
    r.git(&["add", "."]);
    fs::remove_file(r.p.join("Cargo.toml")).unwrap();
    r.json(
        &["check", "--lang", "rust", "--level", "light", "--staged"],
        0,
    );
}
#[test]
fn failed_build_retains_blocking_errors() {
    let r = Repo::new();
    r.write(
        "Cargo.toml",
        "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n",
    );
    r.write(
        "Cargo.lock",
        "version = 3\n[[package]]\nname='demo'\nversion='0.1.0'\n",
    );
    fs::create_dir(r.p.join("src")).unwrap();
    r.write("src/lib.rs", "pub fn test(){ missing(); }");
    let d = r.json(&["check", "--level", "light", "--path", "Cargo.toml"], 2);
    assert_eq!(d["findings"][0]["code"], "E0425");
}
#[test]
fn git_scope_precedes_comparison_policy() {
    let r = Repo::new();
    r.write("package.json", "{}");
    r.write("f.py", "print(1)");
    r.commit();
    r.write("f.py", "print(missing)");
    r.json(&["check", "--changed", "--save-as", "a"], 1);
}
#[test]
fn git_scope_respects_explicit_web_language() {
    let r = Repo::new();
    r.write("f.py", "print(1)");
    r.commit();
    r.write("f.py", "print(missing)");
    r.write("unused.ts", "debugger;");
    let d = r.json(
        &[
            "check",
            "--changed",
            "--lang",
            "python,javascript",
            "--level",
            "light",
        ],
        1,
    );
    assert_eq!(d["steps"].as_array().unwrap().len(), 1);
}
#[test]
fn resolved_exclusions_match_across_comparison_modes() {
    let r = Repo::new();
    r.write("f.py", "print(missing)");
    r.json(&["check", "--level", "light", "--save-as", "before"], 1);
    assert!(
        r.cli(&[
            "exclude", "1", "--tool", "ruff", "--rule", "F821", "--path", "f.py", "--reason",
            "legacy"
        ])
        .status
        .success()
    );
    r.write("f.py", "print(1)");
    r.json(&["check", "--level", "light"], 0);
    r.json(&["check", "--level", "light", "--compare", "before"], 0);
    for id in ["2", "3"] {
        assert_eq!(
            r.json(&["results", id, "--change", "resolved"], 0)["total"],
            1
        )
    }
}
#[test]
fn bun_light_copy_preserves_threshold() {
    let r = Repo::new();
    r.write("package.json", "{}");
    r.write("a.ts", "const unused = 1;\n");
    let mut s = Settings::default();
    s.presets
        .insert("bunlint-copy".into(), s.presets["bunlint-light"].clone());
    s.profiles
        .insert("copy".into(), vec!["bunlint-copy".into()]);
    s.save(&r.home).unwrap();
    r.json(&["check", "--profile", "copy"], 0);
}
#[test]
fn failed_filter_preserves_original() {
    let r = Repo::new();
    r.write("a.py", "");
    r.custom(serde_json::json!({"executable":"/bin/echo","trusted":true,"args":["[{\"message\":\"raw\"}]"],"scope":"filter","parser":{"format":"json"}}));
    r.json(&["check", "--profile", "demo", "--path", "a.py"], 2);
    assert_eq!(
        r.cli(&["results", "1", "--format", "original"]).stdout,
        b"[{\"message\":\"raw\"}]\n"
    )
}
#[test]
fn doctor_catches_invalid_substitutions() {
    let r = Repo::new();
    r.custom(serde_json::json!({"executable":"/bin/echo","trusted":true,"args":["{missing}"],"parser":{"format":"text"}}));
    assert_eq!(
        r.cli(&["doctor", "--profile", "demo"]).status.code(),
        Some(2)
    );
}
#[test]
fn history_waits_for_a_short_write_lock() {
    let r = Repo::new();
    r.custom(serde_json::json!({"executable":"/bin/sleep","trusted":true,"args":["0.4"],"parser":{"format":"text"}}));
    let mut c = r
        .cmd()
        .args(["check", "--profile", "demo"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    let path = r.home.join("database/runs.sqlite");
    loop {
        assert!(start.elapsed().as_secs() < 5);
        if path.is_file()
            && let Ok(db) = rusqlite::Connection::open(&path)
            && db
                .query_row("SELECT step FROM jobs", [], |row| row.get::<_, String>(0))
                .as_deref()
                == Ok("sample")
        {
            db.execute_batch("BEGIN IMMEDIATE").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(650));
            db.execute_batch("ROLLBACK").unwrap();
            break;
        }
        std::thread::yield_now();
    }
    assert!(c.wait().unwrap().success());
}

#[test]
fn large_stderr_is_lazy_and_recoverable() {
    let r = Repo::new();
    r.write("errors", &"abc".repeat(100_000));
    r.custom(serde_json::json!({"executable":"/bin/sh","trusted":true,"args":["-c","/bin/cat errors >&2"],"parser":{"format":"text"}}));
    r.json(&["check", "--profile", "demo"], 0);
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    let size: i64 = db
        .query_row("SELECT length(body) FROM runs", [], |row| row.get(0))
        .unwrap();
    assert!(size < 8192, "summary bytes {size}");
    assert_eq!(
        r.cli(&["results", "1", "--format", "original"])
            .stderr
            .len(),
        300_000
    );
}
#[test]
fn incremental_ruff_rechecks_changed_content() {
    let r = Repo::new();
    r.write("a.py", "print(1)\n");
    r.write("b.py", "print(2)\n");
    let args = ["check", "--incremental", "--level", "light"];
    r.json(&args, 0);
    r.json(&args, 0);
    r.write("b.py", "print(x)\n");
    assert_eq!(r.json(&args, 1)["total"], 1);
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    let mut q = db
        .prepare("SELECT json_extract(body,'$.timings.steps[0].reused') FROM runs ORDER BY id")
        .unwrap();
    assert_eq!(
        q.query_map([], |r| r.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        [0, 2, 1]
    );
}
#[test]
fn upgrades_v3_stderr_without_changing_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::default();
    let db = burnish::store::open(dir.path(), std::path::Path::new("/project"), &s).unwrap();
    db.execute_batch("ALTER TABLE run_streams DROP COLUMN stderr; PRAGMA user_version=3;")
        .unwrap();
    let stderr = "я".repeat(5000);
    db.execute(
        "INSERT INTO runs(project,body) VALUES('test',?)",
        [serde_json::json!({"reports":[{"stderr":stderr}]}).to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO run_streams(run,step,original) VALUES(1,0,'out')",
        [],
    )
    .unwrap();
    drop(db);
    let db = burnish::store::open(dir.path(), std::path::Path::new("/project"), &s).unwrap();
    assert_eq!(
        db.query_row("SELECT stderr FROM run_streams", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        stderr
    );
}

#[test]
fn review_compares_index_and_ref_without_touching_worktree() {
    let r = Repo::new();
    r.write("a b.py", "print(old)\nprint(gone)\n");
    r.commit();
    r.write("a b.py", "print(old)\nprint(new)\n");
    r.write("added.py", "print(added)\n");
    r.git(&["add", "."]);
    r.write("a b.py", "print(1)\n");
    let index = fs::read(r.p.join(".git/index")).unwrap();
    let d = r.json(&["check", "--review", "--staged", "--level", "light"], 1);
    assert_eq!(d["quality"]["new_errors"], 2);
    assert_eq!(d["quality"]["existing"], 1);
    assert_eq!(d["quality"]["resolved"], 1);
    assert_eq!(index, fs::read(r.p.join(".git/index")).unwrap());
    assert_eq!(
        fs::read_to_string(r.p.join("a b.py")).unwrap(),
        "print(1)\n"
    );
    let d = r.json(
        &[
            "check", "--review", "--since", "HEAD", "--lines", "--level", "light",
        ],
        1,
    );
    assert_eq!(d["quality"]["new_errors"], 1);
    assert_eq!(d["quality"]["resolved"], 2);
}
#[test]
fn gates_ignore_filters_and_require_complete_coverage() {
    let r = Repo::new();
    r.write("a.py", "print(old)\n");
    r.commit();
    let mut settings = Settings::default();
    settings
        .presets
        .get_mut("ruff-light")
        .unwrap()
        .rules
        .push("F401".into());
    settings.save(&r.home).unwrap();
    r.write("a.py", "print(old)\nimport os\n");
    let d = r.json(
        &[
            "check",
            "--changed",
            "--level",
            "light",
            "--gate",
            "strict",
            "--severity",
            "info",
        ],
        1,
    );
    assert_eq!(d["total"], 0);
    assert_eq!(d["quality"]["new_warnings"], 1);
    let id = d["id"].to_string();
    r.json(
        &[
            "results",
            &id,
            "--gate",
            "strict",
            "--max-new-warnings",
            "1",
        ],
        0,
    );
    r.json(&["results", &id, "--require-tool", "ty"], 2);
    let d = r.json(&["check", "--level", "light", "--gate", "strict"], 2);
    assert_eq!(d["quality"]["reason"], "baseline");
}

#[test]
fn agent_number_opens_exact_finding_and_guards_stale_source() {
    let r = Repo::new();
    r.write("x y.py", "print(a)\nprint(b)\n");
    let out = r.cli(&[
        "check",
        "--level",
        "light",
        "--format",
        "agent",
        "--offset",
        "1",
        "--max-bytes",
        "900",
    ]);
    assert!(out.stdout.len() <= 900);
    let d: Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = d["id"].to_string();
    assert_eq!(d["items"][0][0], 2);
    let args = ["finding", &id, "2", "--lang", "ru"];
    let f = r.json(&args, 0);
    assert_eq!(f["context"][1][1], "print(b)");
    assert_eq!(f["rule"]["language"], "ru");
    assert_eq!(f["preset"], "ruff-light");
    r.write("x y.py", "print(a)\nprint(b)\n# change\n");
    assert!(r.json(&args, 0)["context"].is_null());
    assert_eq!(r.cli(&["finding", &id, "0"]).status.code(), Some(2));
}

#[test]
fn desktop_pages_keep_numbers_and_counts_across_chunks() {
    let repo = Repo::new();
    let text = (0..350)
        .rev()
        .map(|n| format!("print(undefined{n})\n"))
        .collect::<String>();
    repo.write("a.py", &text);
    let d = repo.json(&["check", "--level", "light"], 1);
    let id = d["id"].as_i64().unwrap();
    let db = burnish::store::open(&repo.home, &repo.p, &Settings::default()).unwrap();
    let options=serde_json::from_value(serde_json::json!({"format":"json","limit":100,"offset":100,"sort":"severity","search":"undefined"})).unwrap();
    let page = burnish::output::page(&db, id, options).unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 100);
    assert_eq!(page["items"][0]["number"], 101);
    assert_eq!(page["items"][99]["line"], 200);
    assert_eq!(page["tools"]["ruff"], 350);
    assert_eq!(page["levels"]["error"], 350);
}

#[test]
fn desktop_resolved_matches_cli_even_after_exclusion() {
    let r = Repo::new();
    r.write("a.py", "print(undefined)\n");
    r.json(&["check", "--level", "light"], 1);
    assert!(
        r.cli(&[
            "exclude", "1", "--tool", "ruff", "--rule", "F821", "--path", "a.py", "--reason",
            "legacy"
        ])
        .status
        .success()
    );
    r.write("a.py", "print(0)\n");
    r.json(&["check", "--level", "light"], 0);
    let db = burnish::store::open(&r.home, &r.p, &Settings::default()).unwrap();
    let options =
        serde_json::from_value(serde_json::json!({"format":"json","change":"resolved"})).unwrap();
    let page = burnish::output::page(&db, 2, options).unwrap();
    assert_eq!(page["total"], 1);
    let detail = r.json(&["finding", "2", "1"], 0);
    assert_eq!(detail["finding"]["change"], "resolved");
    assert!(detail["context"].is_null());
}
#[test]
fn byte_limited_pages_match_severity_order_across_chunks() {
    let r = Repo::new();
    r.write("a.py", &"import os\nprint(unknown)\n".repeat(155));
    let d = r.json(
        &[
            "check", "--tool", "ruff", "--sort", "severity", "--limit", "1000",
        ],
        1,
    );
    assert!(d["total"].as_u64().unwrap() > 300);
    for offset in [0, 99, 150, 154, 156, 300] {
        let page = r.json(
            &[
                "results",
                "1",
                "--max-bytes",
                "4200",
                "--offset",
                &offset.to_string(),
            ],
            1,
        );
        let n = page["returned"].as_u64().unwrap() as usize;
        assert!(n > 0);
        assert_eq!(
            page["findings"].as_array().unwrap(),
            &d["findings"].as_array().unwrap()[offset..offset + n]
        );
        assert_eq!(page["total"], d["total"]);
    }
}

#[test]
fn ambiguous_or_excluded_gates_cannot_silently_pass() {
    let r = Repo::new();
    let source = "print(missing)\nprint(missing)\n";
    r.write("a.py", source);
    r.commit();
    r.write("a.py", &format!("# note\n{source}"));
    let d = r.json(
        &[
            "check",
            "--level",
            "light",
            "--changed",
            "--gate",
            "standard",
        ],
        2,
    );
    assert_eq!(d["quality"]["ambiguous"], 2);
    let id = d["id"].to_string();
    assert!(
        r.cli(&[
            "exclude", &id, "--tool", "ruff", "--rule", "F821", "--path", "a.py", "--reason",
            "accepted"
        ])
        .status
        .success()
    );
    let result = r.json(&["results", &id, "--gate", "strict", "--deny-excluded"], 1);
    assert_eq!(result["quality"]["reason"], "excluded");
    assert_eq!(result["quality"]["excluded"], 2);
}
#[test]
fn combined_output_limit_covers_both_streams() {
    let r = Repo::new();
    let work = r._dir.path().join("temporary");
    fs::create_dir(&work).unwrap();
    let error=burnish::sandbox::timed(&r.p,&work,std::path::Path::new("/bin/sh"),&[std::ffi::OsStr::new("-c"),std::ffi::OsStr::new("/bin/dd if=/dev/zero bs=1048576 count=9 2>/dev/null; /bin/dd if=/dev/zero bs=1048576 count=9 >&2")],15).unwrap_err();
    assert!(
        error.to_string().contains("output limit exceeded"),
        "{error}"
    );
}

#[test]
fn replay_reads_the_current_index_and_preserves_the_worktree() {
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    r.commit();
    r.write("demo.py", "print(missing)\n");
    r.git(&["add", "demo.py"]);
    let report = r.json(&["check", "--staged", "--level", "light"], 1);
    let id = report["id"].to_string();
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    let initial = burnish::history::read(&db, report["id"].as_i64().unwrap()).unwrap();
    let snapshot = initial.snapshot.unwrap();
    assert!(snapshot.git.unwrap().ends_with(" *"));
    r.write("demo.py", "print(2)\n");
    r.git(&["add", "demo.py"]);
    r.write("demo.py", "print(worktree_only)\n");
    let copy = r.json(&["replay", &id, "--saved", "--run", "--accept-changes"], 0);
    assert_eq!(copy["total"], 0);
    assert_eq!(copy["git_scope"]["options"]["staged"], true);
    assert_eq!(
        fs::read_to_string(r.p.join("demo.py")).unwrap(),
        "print(worktree_only)\n"
    );
}
