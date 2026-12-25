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
    fn launcher(
        &self,
        work: &Path,
        cache: &Path,
        executable: &Path,
        args: &[&OsStr],
    ) -> io::Result<Command>;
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
    timed(project, work, executable, args, 120)
}

pub fn timed(
    project: &Path,
    work: &Path,
    executable: &Path,
    args: &[&OsStr],
    seconds: u64,
) -> io::Result<Output> {
    run_with(native()?, project, work, executable, args, seconds, None)
}
pub fn cached(
    project: &Path,
    work: &Path,
    executable: &Path,
    args: &[&OsStr],
    seconds: u64,
    cache: &Path,
) -> io::Result<Output> {
    run_with(
        native()?,
        project,
        work,
        executable,
        args,
        seconds,
        Some(cache),
    )
}

fn run_with(
    backend: &dyn Backend,
    project: &Path,
    work: &Path,
    executable: &Path,
    args: &[&OsStr],
    seconds: u64,
    external: Option<&Path>,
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
    let cache = if let Some(external) = external {
        let dir = external.canonicalize()?;
        if dir.starts_with(&project) || project.starts_with(&dir) || !dir.is_dir() {
            return Err(io::Error::other("invalid cache root"));
        }
        dir
    } else {
        work.join("cache")
    };
    let mut command = backend.launcher(&work, &cache, executable, args)?;
    let temp = work.join("tmp");
    if external.is_none() {
        fs::create_dir(&cache)?;
    }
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
        .env("UV_CACHE_DIR", cache.join("uv"))
        .env("UV_OFFLINE", "1")
        .env("UV_NO_SYNC", "1")
        .env("UV_PYTHON_DOWNLOADS", "never")
        .env("MISE_AUTO_INSTALL", "false")
        .env("MISE_EXEC_AUTO_INSTALL", "false")
        .env("MISE_OFFLINE", "true")
        .env("MISE_CACHE_DIR", cache.join("mise"))
        .stdin(std::process::Stdio::null());
    if let Some(bin) = executable
        .parent()
        .filter(|p| p.join("rustc").is_file() && p.join("cargo").is_file())
    {
        #[cfg(target_os = "macos")]
        {
            // Keep Cargo locks local. Only the already cached dependency trees are shared.
            let cargo_home = work.join("cargo-home");
            fs::create_dir(&cargo_home)?;
            let source = std::env::var_os("CARGO_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| Path::new(&p).join(".cargo")));
            if let Some(root) = source.filter(|r| r.is_absolute()) {
                for item in ["registry", "git"] {
                    let from = root.join(item);
                    if from.is_dir() {
                        std::os::unix::fs::symlink(from, cargo_home.join(item))?;
                    }
                }
            }
            command.env("CARGO_HOME", cargo_home);
        }
        command
            .env(
                "PATH",
                std::env::join_paths([bin, Path::new("/usr/bin"), Path::new("/bin")])
                    .map_err(io::Error::other)?,
            )
            .env("RUSTC", bin.join("rustc"))
            .env("CARGO", bin.join("cargo"));
    }
    supervise(command, seconds, &work)
}

fn supervise(mut command: Command, seconds: u64, work: &Path) -> io::Result<Output> {
    use std::{
        io::{Read, Seek},
        thread,
        time::{Duration, Instant},
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut stdout = tempfile::tempfile_in(work)?;
    let mut stderr = tempfile::tempfile_in(work)?;
    let mut child = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let limit = 16 * 1024 * 1024;
    let mut poll = start;
    let mut state = crate::jobs::PollState::default();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            // A successful launcher may still have children holding cache files.
            #[cfg(unix)]
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(child.id() as i32),
                nix::sys::signal::Signal::SIGKILL,
            );
            break status;
        }
        let cancelled = if poll.elapsed() >= Duration::from_millis(200) {
            poll = Instant::now();
            state.observe(crate::jobs::cancelled())
        } else {
            Ok(false)
        };
        let timed_out = start.elapsed() >= Duration::from_secs(seconds);
        if !matches!(cancelled, Ok(false))
            || timed_out
            || stdout.metadata()?.len() + stderr.metadata()?.len() > limit
        {
            #[cfg(unix)]
            {
                let _ = nix::sys::signal::killpg(
                    nix::unistd::Pid::from_raw(child.id() as i32),
                    nix::sys::signal::Signal::SIGKILL,
                );
            }
            let _ = child.kill();
            child.wait()?;
            if cancelled.map_err(io::Error::other)? {
                return Err(io::Error::other("cancelled"));
            }
            if !timed_out {
                return Err(io::Error::other("output limit exceeded"));
            }
            return Err(io::Error::new(io::ErrorKind::TimedOut, "timeout"));
        }
        thread::sleep(Duration::from_millis(15));
    };
    let read = |file: &mut fs::File| -> io::Result<Vec<u8>> {
        file.rewind()?;
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::other("output limit exceeded"));
        }
        Ok(bytes)
    };
    Ok(Output {
        status,
        stdout: read(&mut stdout)?,
        stderr: read(&mut stderr)?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    struct Unavailable;

    impl Backend for Unavailable {
        fn search_path(&self) -> &OsStr {
            OsStr::new("")
        }

        fn launcher(&self, _: &Path, _: &Path, _: &Path, _: &[&OsStr]) -> io::Result<Command> {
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
            1,
            None,
        );
        let empty = fs::read_dir(&work).unwrap().next().is_none();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Unsupported);
        assert!(empty);
    }
}
