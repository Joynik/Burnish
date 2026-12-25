use std::{env, fs, io::ErrorKind, net::TcpStream, path::PathBuf, process::Command};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("allowed"), "ok").unwrap();
    let denied = fs::write("blocked", "no").unwrap_err();
    assert_eq!(denied.kind(), ErrorKind::PermissionDenied);
    let address = fs::read_to_string("listener").unwrap();
    let denied = TcpStream::connect(address).unwrap_err();
    assert_eq!(denied.kind(), ErrorKind::PermissionDenied);
    let status = Command::new("/usr/bin/touch")
        .arg("child")
        .status()
        .unwrap();
    assert!(!status.success());
    fs::write(out.join("verified"), "ok").unwrap();
}
