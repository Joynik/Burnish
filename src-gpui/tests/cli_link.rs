use std::{fs, os::unix::fs::symlink, process::Command};

#[test]
fn linked_cli_uses_the_bundled_binary_and_isolated_home() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Burnish GPUI.app/Contents/MacOS");
    fs::create_dir_all(&dir).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_burnish-gpui-cli"), dir.join("burnish")).unwrap();
    symlink("/usr/bin/printenv", dir.join("burnish-core")).unwrap();
    let link = tmp.path().join("burnish");
    symlink(dir.join("burnish"), &link).unwrap();
    let home = tmp.path().join("separate");
    let out = Command::new(link)
        .arg("BURNISH_HOME")
        .env("BURNISH_GPUI_HOME", &home)
        .env("BURNISH_HOME", tmp.path().join("tauri"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        home.to_str().unwrap()
    );
}
