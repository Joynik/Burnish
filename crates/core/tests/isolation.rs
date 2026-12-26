#![cfg(target_os = "macos")]

use burnish::sandbox::run;
use std::{
    env, fs, io,
    net::{TcpListener, TcpStream},
    os::unix::fs::{DirBuilderExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove synthetic project and external cache");
    }
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = env::temp_dir().join(format!(
            "burnish probe {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let fixture = Self(root);
        fs::create_dir(fixture.project()).unwrap();
        fs::create_dir(fixture.work()).unwrap();
        fixture
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }
    fn work(&self) -> PathBuf {
        self.0.join("work")
    }
}

fn success(output: Output) {
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn rejects_overlapping_roots_including_aliases() {
    let f = Fixture::new();
    let link = f.0.join("alias");
    symlink(f.project(), &link).unwrap();
    for path in [&link, &f.0] {
        let err = run(&f.project(), path, Path::new("/usr/bin/true"), &[]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
}

#[test]
fn permits_scratch_but_denies_project_changes_and_symlink_writes() {
    let f = Fixture::new();
    fs::write(f.project().join("source"), "original").unwrap();
    symlink(f.project(), f.work().join("link")).unwrap();
    let script = r#"
        set -eu
        /bin/cat source > "$TMPDIR/copy"
        /usr/bin/touch "$HOME/cache/allowed"
        if /usr/bin/touch created; then exit 1; fi
        if /bin/rm source; then exit 2; fi
        if echo change > "$HOME/link/source"; then exit 3; fi
    "#;
    success(
        run(
            &f.project(),
            &f.work(),
            Path::new("/bin/sh"),
            &["-c".as_ref(), script.as_ref()],
        )
        .unwrap(),
    );
    assert!(f.work().join("cache/allowed").exists());
    assert!(!f.project().join("created").exists());
    for path in [f.project().join("source"), f.work().join("tmp/copy")] {
        assert_eq!(fs::read_to_string(path).unwrap(), "original");
    }
}

#[test]
fn offline_cargo_build_script_and_descendants_obey_policy() {
    let f = Fixture::new();
    let p = f.project();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    TcpStream::connect(addr).unwrap();
    listener.accept().unwrap();
    fs::write(p.join("listener"), addr.to_string()).unwrap();
    fs::write(
        p.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        p.join("Cargo.lock"),
        "version = 4\n[[package]]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::create_dir(p.join("src")).unwrap();
    fs::write(
        p.join("src/lib.rs"),
        "const _: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/verified\"));",
    )
    .unwrap();
    fs::write(p.join("build.rs"), include_str!("fixtures/build.rs")).unwrap();
    let tool = |name| {
        let result = Command::new("rustup")
            .args(["which", name])
            .output()
            .unwrap();
        assert!(result.status.success());
        PathBuf::from(String::from_utf8(result.stdout).unwrap().trim())
    };
    let config = format!("build.rustc='{}'", tool("rustc").display());
    success(
        run(
            &p,
            &f.work(),
            &tool("cargo"),
            &[
                "check".as_ref(),
                "--frozen".as_ref(),
                "--config".as_ref(),
                config.as_ref(),
            ],
        )
        .unwrap(),
    );
    for name in ["blocked", "child", "target"] {
        assert!(!p.join(name).exists());
    }
    assert!(f.work().join("cache/target").is_dir());
}

#[test]
fn failed_tool_leaves_no_fixture_or_temporary_data() {
    let root = {
        let f = Fixture::new();
        let output = run(
            &f.project(),
            &f.work(),
            Path::new("/bin/sh"),
            &[
                "-c".as_ref(),
                r#"echo data > "$TMPDIR/output" && exit 17"#.as_ref(),
            ],
        )
        .unwrap();
        assert_eq!(output.status.code(), Some(17), "{output:?}");
        assert!(f.work().join("tmp/output").exists());
        f.0.clone()
    };
    assert!(!root.exists());
}

#[test]
fn output_limit_combines_stdout_and_stderr() {
    let f = Fixture::new();
    let err = run(
        &f.project(),
        &f.work(),
        Path::new("/bin/sh"),
        &[
            "-c".as_ref(),
            "head -c 8388608 /dev/zero && head -c 8388609 /dev/zero >&2".as_ref(),
        ],
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "output limit exceeded");
}

#[test]
fn deadline_terminates_background_descendants() {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
    use std::time::{Duration, Instant};
    let f = Fixture::new();
    let err = burnish::sandbox::timed(
        &f.project(),
        &f.work(),
        Path::new("/bin/sh"),
        &[
            "-c".as_ref(),
            r#"/bin/sleep 30 & echo $! > "$HOME/pid"; wait"#.as_ref(),
        ],
        1,
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    let id = fs::read_to_string(f.work().join("pid")).unwrap();
    let pid = Pid::from_raw(id.trim().parse().unwrap());
    let deadline = Instant::now() + Duration::from_secs(2);
    while kill(pid, None) != Err(Errno::ESRCH) {
        assert!(
            Instant::now() < deadline,
            "descendant {pid} survived the timeout"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn timeout_stops_the_tool() {
    let f = Fixture::new();
    let err = burnish::sandbox::timed(
        &f.project(),
        &f.work(),
        Path::new("/bin/sleep"),
        &["5".as_ref()],
        1,
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
}

#[test]
fn node_scripts_run_with_restricted_path() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let script = f.project().join("check.js");
    fs::write(
        &script,
        "#!/usr/bin/env node\nconsole.log(process.env.PATH, process.argv[2]);",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let output = run(&f.project(), &f.work(), &script, &["example".as_ref()]).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "/usr/bin:/bin example",
        "{output:?}"
    );
    success(output);
}
