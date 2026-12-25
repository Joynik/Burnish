use crate::{
    diagnostics::{self, Finding},
    sandbox,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Report {
    pub tool: String,
    pub status: String,
    pub original: String,
    pub stderr: String,
    pub findings: Vec<Finding>,
}

pub fn resolve(name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() {
        ensure!(path.is_file(), "missing executable: {name}");
        return Ok(path.to_owned());
    }
    ensure!(path.components().count() == 1, "use an absolute path");
    let paths = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&paths)
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from))
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .with_context(|| format!("tool unavailable: {name}"))
}
pub fn home() -> Result<PathBuf> {
    let root = env::var_os("BURNISH_HOME").map(PathBuf::from).unwrap_or(
        PathBuf::from(env::var_os("HOME").context("HOME missing")?).join(".config/.burnish"),
    );
    ensure!(root.is_absolute(), "use absolute BURNISH_HOME");
    Ok(root)
}
pub fn storage(project: &Path, path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|x| x == std::path::Component::ParentDir),
        "invalid storage path"
    );
    let ancestor = path
        .ancestors()
        .find(|p| p.exists())
        .context("no storage volume")?;
    ensure!(
        !ancestor.canonicalize()?.starts_with(project),
        "storage inside project"
    );
    fs::create_dir_all(path)?;
    Ok(())
}
pub fn check(project: &Path, level: &str, paths: &[PathBuf], timeout: u64) -> Result<Report> {
    let project = project.canonicalize()?;
    ensure!(project.is_dir(), "project must be a directory");
    let root = home()?.join("temporary");
    storage(&project, &root)?;
    let work = tempfile::tempdir_in(root)?;
    let rules = match level {
        "light" => "E9,F63,F7,F82",
        "standard" => "E4,E7,E9,F",
        "strict" => "E,F,I,B,UP,SIM",
        _ => anyhow::bail!("unknown level"),
    };
    let mut args = vec![
        "check".into(),
        "--isolated".into(),
        "--output-format=json".into(),
        format!("--select={rules}"),
        "--".into(),
    ];
    if paths.is_empty() {
        args.push(".".into())
    }
    for target in paths {
        let path = project.join(target).canonicalize()?;
        ensure!(path.starts_with(&project), "target outside project");
        args.push(path.to_string_lossy().into_owned());
    }
    let output = sandbox::timed(
        &project,
        work.path(),
        &resolve("ruff")?,
        &args.iter().map(|s| s.as_ref()).collect::<Vec<_>>(),
        timeout,
    )?;
    let original = String::from_utf8(output.stdout)?;
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    ensure!(
        matches!(output.status.code(), Some(0 | 1)),
        "Ruff failed: {stderr}"
    );
    let findings = diagnostics::ruff(&original, &project)?;
    ensure!(
        output.status.success() == findings.is_empty(),
        "inconsistent Ruff result: {stderr}"
    );
    Ok(Report {
        tool: "ruff".into(),
        status: if findings.is_empty() {
            "passed"
        } else {
            "findings"
        }
        .into(),
        original,
        stderr,
        findings,
    })
}
