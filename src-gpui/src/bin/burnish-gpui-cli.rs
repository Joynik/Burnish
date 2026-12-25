//! Keep commands invoked through the GPUI bundle's link in the GPUI data directory.
use anyhow::{Context, Result, ensure};
use std::{env, os::unix::process::CommandExt, path::PathBuf, process::Command};

fn main() -> Result<()> {
    let root = env::var_os("BURNISH_GPUI_HOME")
        .map(PathBuf::from)
        .unwrap_or(
            PathBuf::from(env::var_os("HOME").context("HOME missing")?)
                .join(".config/.burnish-gpui"),
        );
    ensure!(root.is_absolute(), "use absolute BURNISH_GPUI_HOME");
    Err(Command::new(
        env::current_exe()?
            .canonicalize()?
            .with_file_name("burnish-core"),
    )
    .args(env::args_os().skip(1))
    .env("BURNISH_HOME", root)
    .exec()
    .into())
}
