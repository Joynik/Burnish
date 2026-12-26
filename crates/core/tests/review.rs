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

#[test]
fn queued_check_rejects_revoked_tool_trust() {
    let r = Repo::new();
    let mut settings = r.custom(serde_json::json!({
        "executable":"/usr/bin/true", "trusted":true, "parser":{"format":"text"}
    }));
    let db = burnish::store::open(&r.home, &r.p, &settings).unwrap();
    let running =
        burnish::jobs::Job::start(&db, &r.home, &r.p, burnish::outcome::Source::Desktop).unwrap();
    let child = r
        .cmd()
        .args(["check", "--profile", "demo", "--no-doctor"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let queued = loop {
        let n: i64 = db
            .query_row("SELECT count(*) FROM jobs", [], |row| row.get(0))
            .unwrap();
        if n == 2 || std::time::Instant::now() >= deadline {
            break n == 2;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    settings.tools.get_mut("sample").unwrap()["trusted"] = false.into();
    settings.save(&r.home).unwrap();
    drop(running);
    let result = child.wait_with_output().unwrap();
    assert!(queued, "{result:?}");
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert!(
        burnish::history::list(&db)
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn incremental_ruff_rejects_clean_index_after_executable_replacement() {
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    let bin = r.home.with_file_name("ruff");
    fs::copy(burnish::engine::resolve("ruff").unwrap(), &bin).unwrap();
    let mut s = Settings::default();
    s.paths.insert("ruff".into(), bin.display().to_string());
    s.save(&r.home).unwrap();
    let args = [
        "check",
        "--level",
        "light",
        "--incremental",
        "--no-doctor",
        "--path",
        "demo.py",
    ];
    r.json(&args, 0);
    let other = bin.with_extension("new");
    fs::copy("/usr/bin/false", &other).unwrap();
    fs::rename(other, bin).unwrap();
    assert_eq!(r.cli(&args).status.code(), Some(2));
}

#[test]
fn saved_name_with_a_leading_dash_can_be_compared() {
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    r.json(&["check", "--level", "light", "--save-as=-1"], 0);
    r.json(&["check", "--level", "light", "--compare=-1"], 0);
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    assert_eq!(burnish::history::read(&db, 2).unwrap().compared_to, Some(1));
}

#[test]
fn replay_uses_the_requested_policy_in_history() {
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    r.json(&["check", "--level", "light"], 0);
    r.json(&["check", "--level", "light", "--gate", "standard"], 0);
    r.json(&["replay", "2", "--run", "--gate", "strict"], 0);
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    let policy = burnish::history::read(&db, 3)
        .unwrap()
        .snapshot
        .unwrap()
        .request
        .policy;
    assert_eq!(policy.gate.as_deref(), Some("strict"));
}

#[test]
fn replay_and_plan_outputs_respect_byte_budget() {
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    r.json(&["check", "--level", "light"], 0);
    for args in [
        vec!["replay", "999", "--run"],
        vec!["replay", "1"],
        vec!["explain", "--level", "light"],
        vec!["doctor", "--level", "light"],
    ] {
        let out = r
            .cmd()
            .args(&args)
            .args(["--format", "agent", "--max-bytes", "1"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(out.stdout, b"2", "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn incremental_cache_detects_new_executable_with_same_size_and_timestamp() {
    use std::os::unix::fs::PermissionsExt;
    let r = Repo::new();
    r.write("demo.py", "print(1)\n");
    let bin = r.home.with_file_name("ruff");
    let script = |exit| format!("#!/bin/sh\necho '[]'\nexit {exit}\n");
    fs::write(&bin, script(0)).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    let mut s = Settings::default();
    s.paths.insert("ruff".into(), bin.display().to_string());
    s.save(&r.home).unwrap();
    let args = [
        "check",
        "--level",
        "light",
        "--incremental",
        "--no-doctor",
        "--path",
        "demo.py",
    ];
    r.json(&args, 0);
    let other = bin.with_extension("new");
    fs::write(&other, script(2)).unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).unwrap();
    fs::File::open(&other)
        .unwrap()
        .set_modified(bin.metadata().unwrap().modified().unwrap())
        .unwrap();
    fs::rename(other, bin).unwrap();
    assert_eq!(r.cli(&args).status.code(), Some(2));
}

#[test]
fn baseline_does_not_read_older_resolved_pages() {
    let r = Repo::new();
    r.write("demo.py", "print(missing)\n");
    let args = ["check", "--level", "light"];
    r.json(&args, 1);
    r.write("demo.py", "print(1)\n");
    r.json(&args, 0);
    let db = rusqlite::Connection::open(r.home.join("database/runs.sqlite")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE run_pages SET body='bad' WHERE run=2 AND step=-1",
            []
        )
        .unwrap(),
        1
    );
    assert!(burnish::history::read(&db, 2).is_err());
    r.json(&args, 0);
    let result = burnish::history::read(&db, 3).unwrap();
    assert_eq!(result.compared_to, Some(2));
    assert!(result.resolved.is_empty());
}

fn isolated_review(name: &str) -> Option<Repo> {
    if std::env::var("BURNISH_REVIEW_CASE").as_deref() == Ok(name) {
        return Some(Repo::new());
    }
    let root = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env("BURNISH_REVIEW_CASE", name)
        .env("BURNISH_HOME", root.path().join("state"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    None
}

#[test]
fn desktop_git_plan_only_probes_steps_that_will_run() {
    use burnish::desktop_api::dispatch;
    use serde_json::json;
    let Some(r) = isolated_review("desktop_git_plan_only_probes_steps_that_will_run") else {
        return;
    };
    r.write("a.py", "print(0)\n");
    r.commit();
    r.write("a.py", "print(1)\n");
    r.git(&["add", "a.py"]);
    let mut settings = dispatch("load", Value::Null).unwrap();
    settings["paths"]["cargo"] = json!(r.p.join("missing"));
    settings["presets"]["cargo-local"] = json!({});
    settings["profiles"]["mixed"] = json!(["cargo-local", "ruff-light"]);
    dispatch("save", settings).unwrap();
    for git in [json!({"changed":true}), json!({"staged":true})] {
        let req = json!({"project":r.p,"profile":"mixed","git":git});
        let run = dispatch("check", req.clone()).unwrap();
        assert_eq!(run["reports"].as_array().unwrap().len(), 1);
        assert_eq!(run["reports"][0]["tool"], "ruff");
        for op in ["plan_doctor", "explain"] {
            let plan = dispatch(op, req.clone()).unwrap();
            assert_eq!(plan.as_array().unwrap().len(), 1, "{op}");
            assert_eq!(plan[0]["tool"], "ruff");
            assert_eq!(plan[0]["directory"], json!(r.p));
        }
    }
}

#[test]
fn queued_check_rejects_redirected_project_alias() {
    use burnish::{engine, outcome::Source, plan::Request};
    use std::os::unix::fs::symlink;
    let Some(r) = isolated_review("queued_check_rejects_redirected_project_alias") else {
        return;
    };
    let alias = r.p.with_file_name("alias");
    let other = r.p.with_file_name("other");
    fs::create_dir(&other).unwrap();
    symlink(&r.p, &alias).unwrap();
    r.write("a.py", "print(1)\n");
    let req = Request {
        project: alias.clone(),
        level: "light".into(),
        ..Default::default()
    };
    let result = engine::execute_tracked(
        &req,
        Source::Cli,
        |_| {
            fs::remove_file(&alias).unwrap();
            symlink(&other, &alias).unwrap();
        },
        &|_| {},
    );
    assert!(result.is_err_and(|e| e.to_string().contains("project changed")));
    assert!(
        burnish::history::list(&burnish::history::connection().unwrap())
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn replay_rechecks_the_launcher_after_registration() {
    use burnish::{engine, outcome::Source, plan::Request};
    let Some(r) = isolated_review("replay_rechecks_the_launcher_after_registration") else {
        return;
    };
    let launcher = r.p.with_file_name("mise");
    fs::copy("/usr/bin/true", &launcher).unwrap();
    let mut s = r.custom(
        serde_json::json!({"trusted":true,"executable":"/usr/bin/true","parser":{"format":"text"}}),
    );
    s.paths
        .insert("mise".into(), launcher.display().to_string());
    s.projects
        .entry(r.p.display().to_string())
        .or_default()
        .runners
        .insert("sample".into(), "mise".into());
    s.save(&engine::home().unwrap()).unwrap();
    let run = engine::execute(&Request {
        project: r.p,
        profile: Some("demo".into()),
        ..Default::default()
    })
    .unwrap();
    let preview = burnish::replay::preview(run.id, false).unwrap();
    assert!(preview.changed_commands().is_empty());
    let result = preview.execute(
        false,
        Source::Cli,
        |_| {
            let next = launcher.with_extension("new");
            fs::copy(&launcher, &next).unwrap();
            fs::File::open(&next)
                .unwrap()
                .set_modified(launcher.metadata().unwrap().modified().unwrap())
                .unwrap();
            fs::rename(next, &launcher).unwrap();
        },
        &|_| {},
    );
    assert!(result.is_err_and(|e| e.to_string().contains("refresh replay")));
}
