//! Reuse only verified clean Ruff files. Never cache external settings or incomplete runs.
use crate::{adapters::Context, engine::Report, outcome::StepStatus};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default, Deserialize, Serialize)]
struct Clean {
    key: String,
    files: BTreeMap<String, String>,
    original: String,
}
pub(crate) fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        let _ = write!(out, "{b:02x}");
    }
    out
}
#[cfg(unix)]
pub(crate) fn executable_stamp(
    path: &Path,
) -> Option<impl serde::Serialize + std::hash::Hash + use<>> {
    use std::os::unix::fs::MetadataExt;
    let m = path.metadata().ok()?;
    (m.is_file() && m.mode() & 0o111 != 0).then_some((
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}

#[cfg(not(unix))]
pub(crate) fn executable_stamp(_: &Path) -> Option<()> {
    None
}

fn hash_file(path: &Path) -> Option<String> {
    if !path.is_file() || path.is_symlink() || path.metadata().ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    Some(digest(&fs::read(path).ok()?))
}
fn inventory(c: &Context<'_>) -> Result<Option<Vec<String>>> {
    if !c.targets.is_empty() && c.targets.iter().all(|t| Path::new(t).is_file()) {
        return Ok(Some(c.targets.to_vec()));
    }
    let mut args = crate::ruff::prepare(c.step, c.targets);
    args.insert(1, "--show-files".into());
    let work = crate::workspace::Workspace::create(
        &c.settings.directory(&crate::engine::home()?, "temporary")?,
    )?;
    let output = c.step.launch(work.path(), Some(c.cache), &args)?;
    if !output.status.success() || !output.stderr.is_empty() || output.stdout.len() > 96 * 1024 {
        return Ok(None);
    }
    Ok(Some(
        String::from_utf8(output.stdout)?
            .lines()
            .map(str::to_string)
            .collect(),
    ))
}
pub fn run(c: &Context<'_>, reused: &mut usize, recorded: &mut Vec<String>) -> Result<Report> {
    let mut normal = || {
        crate::adapters::execute_observed(
            crate::adapters::resolve("ruff", c.settings)?.as_ref(),
            c,
            recorded,
        )
    };
    let step = c.step;
    if c.identity != c.project
        || step.settings.project_mode
        || step.launcher.is_some()
        || step.settings.preview
        || step.settings.rules.iter().any(|id| {
            !matches!(
                id.as_str(),
                "E" | "E4" | "E7" | "E9" | "F" | "F63" | "F7" | "F82" | "B" | "UP" | "SIM"
            )
        })
    {
        return normal();
    }
    let Some(files) = inventory(c)? else {
        return normal();
    };
    if files.is_empty()
        || files.iter().any(|f| {
            let path = Path::new(f);
            path.extension().is_none_or(|e| e != "py" && e != "pyi")
                || !path.starts_with(c.project)
                || path.canonicalize().ok().as_deref() != Some(path)
        })
    {
        return normal();
    }
    // The index is a sibling of the tool's writable cache.
    let index = c.cache.with_extension("clean");
    let Some(executable) = executable_stamp(&step.executable) else {
        return normal();
    };
    let key = digest(&serde_json::to_vec(&(
        env!("CARGO_PKG_VERSION"),
        step,
        executable,
    ))?);
    let old = load(&index, &key);
    let stamps: BTreeMap<_, _> = files
        .iter()
        .filter_map(|name| hash_file(Path::new(name)).map(|hash| (name.clone(), hash)))
        .collect();
    let dirty: Vec<_> = files
        .iter()
        .filter(|f| {
            stamps
                .get(*f)
                .is_none_or(|hash| old.files.get(*f) != Some(hash))
        })
        .cloned()
        .collect();
    *reused = files.len() - dirty.len();
    let report = if dirty.is_empty() {
        Report {
            tool: "ruff".into(),
            status: StepStatus::Passed,
            original: old.original,
            stderr: String::new(),
            findings: vec![],
        }
    } else {
        let mut args = crate::ruff::prepare(step, if *reused == 0 { c.targets } else { &dirty });
        args.insert(1, "--no-cache".into());
        *recorded = crate::replay::arguments(c, &args);
        crate::ruff::parse(step, c.project, step.launch(c.work, Some(c.cache), &args)?)?
    };
    ensure!(
        stamps
            .iter()
            .all(|(name, stamp)| hash_file(Path::new(name)).as_ref() == Some(stamp)),
        "files changed during incremental check"
    );
    if report.status == StepStatus::Passed
        && report.stderr.is_empty()
        && !stamps.is_empty()
        && *reused < files.len()
    {
        let _ = store(
            &index,
            Clean {
                key,
                files: stamps,
                original: report.original.clone(),
            },
        );
    }
    Ok(report)
}
fn load(index: &Path, key: &str) -> Clean {
    if !index.is_symlink()
        && index
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 4 * 1024 * 1024)
        && let Ok(bytes) = fs::read(index)
        && let Ok(value) = serde_json::from_slice::<Clean>(&bytes)
        && value.key == key
        && value.original.trim() == "[]"
    {
        return value;
    }
    Clean::default()
}
fn store(path: &Path, data: Clean) -> Result<()> {
    let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new("/")))?;
    serde_json::to_writer(tmp.as_file(), &data)?;
    tmp.persist(path)?;
    Ok(())
}
