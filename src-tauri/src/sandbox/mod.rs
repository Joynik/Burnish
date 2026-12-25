//! Shared sandbox entry point for trusted test tools only.
//! Reads are unrestricted. This does not protect confidential data.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output};

#[cfg(target_os = "macos")]
mod macos;

/// Only the backend knows how to wrap the executable. The caller never gets
/// a mutable command that could bypass the selected platform policy.
trait Backend {
    fn search_path(&self) -> &OsStr;
    fn launcher(&self, work: &Path, executable: &Path, args: &[&OsStr]) -> io::Result<Command>;
}

#[cfg(target_os = "macos")]
fn native() -> io::Result<&'static dyn Backend> {
    macos::native()
}

#[cfg(not(target_os = "macos"))]
fn native() -> io::Result<&'static dyn Backend> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no sandbox backend for this platform",
    ))
}

/// Run an absolute executable in a synthetic project using a private, external work directory.
/// The caller must own the workspace and ensure no active processes share it.
/// Missing backends fail before any directory creation. Policy failures can also
/// produce a nonzero launcher status. Never retry without the profile.
pub fn run(project: &Path, work: &Path, executable: &Path, args: &[&OsStr]) -> io::Result<Output> {
    run_with(native()?, project, work, executable, args)
}

fn run_with(
    backend: &dyn Backend,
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
    let mut command = backend.launcher(&work, executable, args)?;
    let cache = work.join("cache");
    let temp = work.join("tmp");
    fs::create_dir(&cache)?;
    fs::create_dir(&temp)?;
    command
        .current_dir(project)
        .env_clear()
        .env("PATH", backend.search_path())
        .env("HOME", &work)
        .env("TMPDIR", temp)
        .env("RUFF_CACHE_DIR", cache.join("ruff"))
        .env("CARGO_HOME", cache.join("cargo"))
        .env("CARGO_TARGET_DIR", cache.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .output()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Unavailable;

    impl Backend for Unavailable {
        fn search_path(&self) -> &OsStr {
            OsStr::new("")
        }

        fn launcher(&self, _: &Path, _: &Path, _: &[&OsStr]) -> io::Result<Command> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "sandbox unavailable",
            ))
        }
    }

    #[test]
    fn unavailable_backend_cannot_fall_back_to_direct_execution() {
        let root = std::env::temp_dir().join(format!("burnish-unavailable-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let project = root.join("project");
        let work = root.join("work");
        fs::create_dir(&project).unwrap();
        fs::create_dir(&work).unwrap();
        let result = run_with(
            &Unavailable,
            &project,
            &work,
            &std::env::current_exe().unwrap(),
            &["--list".as_ref()],
        );
        let empty = fs::read_dir(&work).unwrap().next().is_none();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Unsupported);
        assert!(empty);
    }
}
