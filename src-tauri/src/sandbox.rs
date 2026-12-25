//! macOS isolation experiment for trusted test tools only.
//! Reads are unrestricted. This does not protect confidential data.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output};

/// Run an absolute executable in a synthetic project using a private, external work directory.
/// The caller must own the workspace and ensure no active processes share it.
/// Never retry without the profile.
pub fn probe(
    project: &Path,
    work: &Path,
    executable: &Path,
    args: &[&OsStr],
) -> io::Result<Output> {
    let project = project.canonicalize()?;
    let work = work.canonicalize()?;
    if !project.is_dir()
        || !work.is_dir()
        || !executable.is_absolute()
        || project.starts_with(&work)
        || work.starts_with(&project)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid isolation paths",
        ));
    }
    let mut param = std::ffi::OsString::from("WORK=");
    param.push(&work);
    let cache = work.join("cache");
    let temp = work.join("tmp");
    fs::create_dir(&cache)?;
    fs::create_dir(&temp)?;
    Command::new("/usr/bin/sandbox-exec")
        .current_dir(project)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &work)
        .env("TMPDIR", temp)
        .env("RUFF_CACHE_DIR", cache.join("ruff"))
        .env("CARGO_HOME", cache.join("cargo"))
        .env("CARGO_TARGET_DIR", cache.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .arg("-D")
        .arg(param)
        .args(["-p", include_str!("macos.sb")])
        .arg(executable)
        .args(args)
        .output()
}
