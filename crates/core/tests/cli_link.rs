use std::{fs, os::unix::fs::symlink, process::Command};

#[test]
fn linked_cli_uses_the_bundled_binary_and_isolated_home() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Burnish.app/Contents/MacOS");
    fs::create_dir_all(&dir).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_burnish"), dir.join("burnish")).unwrap();
    let link = tmp.path().join("burnish");
    symlink(dir.join("burnish"), &link).unwrap();
    let home = tmp.path().join("separate");
    let out = Command::new(link)
        .arg("jobs")
        .env("HOME", tmp.path())
        .env("BURNISH_HOME", &home)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap(),
        serde_json::json!([])
    );
    assert!(home.join("database/runs.sqlite").is_file());
    assert!(!tmp.path().join(".config/.burnish").exists());
}

#[test]
fn version_reports_the_bundled_command_name() {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_burnish"))
        .arg("--version")
        .env("BURNISH_HOME", home.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        concat!("burnish ", env!("CARGO_PKG_VERSION"))
    );
}
