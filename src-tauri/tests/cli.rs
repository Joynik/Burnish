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
