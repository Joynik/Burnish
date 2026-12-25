//! Replaceable macOS backend. Keep the deprecated launcher and its policy together.

use super::Backend;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::Command;

const LAUNCHER: &str = "/usr/bin/sandbox-exec";

struct Seatbelt;

pub(super) fn native() -> io::Result<&'static dyn Backend> {
    let launcher = Path::new(LAUNCHER);
    if !launcher.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "sandbox-exec is unavailable",
        ));
    }
    Ok(&Seatbelt)
}

impl Backend for Seatbelt {
    fn search_path(&self) -> &OsStr {
        OsStr::new("/usr/bin:/bin")
    }

    fn launcher(
        &self,
        work: &Path,
        cache: &Path,
        executable: &Path,
        args: &[&OsStr],
    ) -> io::Result<Command> {
        let mut param = OsString::from("WORK=");
        param.push(work);
        let mut external = OsString::from("CACHE=");
        external.push(cache);
        let mut command = Command::new(LAUNCHER);
        command
            .arg("-D")
            .arg(param)
            .arg("-D")
            .arg(external)
            .args(["-p", include_str!("macos.sb")])
            .arg(executable)
            .args(args);
        Ok(command)
    }
}
