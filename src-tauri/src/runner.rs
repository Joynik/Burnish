//! Project-selected environment launchers. Always pass the reviewed absolute executable.
use crate::{plan::Step, sandbox};
use anyhow::{Result, ensure};
use std::{ffi::OsStr, path::Path, process::Output};

impl Step {
    pub fn launch(
        &self,
        work: &Path,
        cache: Option<&Path>,
        args: &[impl AsRef<OsStr>],
    ) -> Result<Output> {
        let mut command: Vec<&OsStr> = vec![];
        let executable = if let Some(ref launcher) = self.launcher {
            let flags: &[&str] = match self.runner.as_str() {
                "uv" => &[
                    "run",
                    "--offline",
                    "--no-sync",
                    "--no-python-downloads",
                    "--",
                ],
                "mise" => &["exec", "--"],
                _ => anyhow::bail!("unknown launcher"),
            };
            ensure!(
                launcher.is_absolute() && launcher.is_file(),
                "missing {} launcher",
                self.runner
            );
            command.extend(flags.iter().map(OsStr::new));
            command.push(self.executable.as_os_str());
            launcher
        } else {
            &self.executable
        };
        command.extend(args.iter().map(AsRef::as_ref));
        let timeout = self.settings.timeout;
        Ok(if let Some(folder) = cache {
            sandbox::cached(&self.directory, work, executable, &command, timeout, folder)?
        } else {
            sandbox::timed(&self.directory, work, executable, &command, timeout.min(10))?
        })
    }
}
