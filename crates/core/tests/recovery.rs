#![cfg(target_os = "macos")]

use burnish::{jobs::Job, outcome::Source, settings::Settings, store};
use std::{
    fs,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Client(Child);

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "client did not reach expected state"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn cli_resumes_after_desktop_owner_crashes() {
    const CHILD: &str = "BURNISH_TEST_JOB_OWNER";
    if std::env::var_os(CHILD).is_some() {
        let home = burnish::engine::home().unwrap();
        let project = std::env::current_dir().unwrap();
        let db = store::open(&home, &project, &Settings::default()).unwrap();
        let owner = Job::start(&db, &home, &project, Source::Desktop).unwrap();
        owner.step("ready").unwrap();
        // Wait for the test parent to terminate this process without running Drop.
        std::io::stdin().read_line(&mut String::new()).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let project = dir.path().join("demo");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let source = project.join("demo.py");
    let original = b"print(missing)\n";
    fs::write(&source, original).unwrap();
    let db = store::open(&home, &project, &Settings::default()).unwrap();
    let mut owner = Client(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "cli_resumes_after_desktop_owner_crashes"])
            .current_dir(&project)
            .env(CHILD, "1")
            .env("BURNISH_HOME", &home)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let registered = |source: &str, step: &str| {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE source=? AND step=?)",
            [source, step],
            |r| r.get::<_, bool>(0),
        )
        .unwrap()
    };
    until(|| registered("Desktop", "ready"));
    let mut cli = Client(
        Command::new(env!("CARGO_BIN_EXE_burnish"))
            .env("BURNISH_HOME", &home)
            .arg("check")
            .arg(&project)
            .args(["--level", "light", "--format", "json"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    until(|| registered("CLI", "queued"));
    assert!(registered("Desktop", "ready"));
    owner.0.kill().unwrap();
    assert!(!owner.0.wait().unwrap().success());
    until(|| cli.0.try_wait().unwrap().is_some());
    assert_eq!(cli.0.wait().unwrap().code(), Some(1));
    let report: serde_json::Value = serde_json::from_reader(cli.0.stdout.take().unwrap()).unwrap();
    assert_eq!(report["findings"][0]["code"], "F821");
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(fs::read_dir(home.join("jobs")).unwrap().count(), 0);
    assert_eq!(fs::read(source).unwrap(), original);
    assert_eq!(fs::read_dir(project).unwrap().count(), 1);
}
