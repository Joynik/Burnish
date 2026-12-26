//! Cache only positive probe data. Never restore a command, a trust decision or a tool result.
use super::{Probe, Step};
use crate::{incremental::digest, maintenance::Cache};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_BYTES: u64 = 256 * 1024;
const LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

pub(super) struct Entry {
    _lease: Cache,
    file: PathBuf,
    key: String,
    catalog: bool,
}

impl Entry {
    pub(super) fn open(project: &Path, base: &Path, step: &Step, catalog: bool) -> Option<Self> {
        // A launcher can change the effective runtime without changing the tool's path.
        if step.launcher.is_some() || !step.directory.starts_with(project) {
            return None;
        }
        let key = key(step, catalog)?;
        let lease = Cache::for_tool(project, base, &step.tool).ok()?;
        let file = lease.path.with_extension("doctor");
        if file.is_symlink() {
            return None;
        }
        Some(Self {
            _lease: lease,
            file,
            key,
            catalog,
        })
    }

    pub(super) fn load(&self) -> Option<Probe> {
        let meta = self.file.symlink_metadata().ok()?;
        if !meta.is_file()
            || meta.len() > MAX_BYTES
            || meta.modified().ok()?.elapsed().ok()? >= LIFETIME
        {
            return None;
        }
        let data = fs::read(&self.file).ok()?;
        let (checksum, body) = data.split_at_checked(64)?;
        if digest(body).as_bytes() != checksum {
            return None;
        }
        let (key, probe): (String, Probe) = serde_json::from_slice(body).ok()?;
        (key == self.key && !probe.version.is_empty()).then_some(probe)
    }

    pub(super) fn store(&self, step: &Step, probe: &Probe) {
        // Do not publish a probe if the executable was replaced during the command.
        if key(step, self.catalog).as_ref() != Some(&self.key) || probe.version.is_empty() {
            return;
        }
        let _ = self.write(probe);
    }

    fn write(&self, probe: &Probe) -> anyhow::Result<()> {
        use std::io::Write;
        let data = serde_json::to_vec(&(&self.key, probe))?;
        if data.len() as u64 + 64 > MAX_BYTES {
            return Ok(());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(
            self.file
                .parent()
                .ok_or_else(|| anyhow::anyhow!("missing cache directory"))?,
        )?;
        tmp.write_all(digest(&data).as_bytes())?;
        tmp.write_all(&data)?;
        tmp.persist(&self.file)?;
        Ok(())
    }
}

#[cfg(unix)]
fn key(step: &Step, catalog: bool) -> Option<String> {
    use std::{env, io::Read, os::unix::fs::MetadataExt};
    fn stamp(path: &Path) -> Option<impl serde::Serialize + use<>> {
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
    let exe = step.executable.canonicalize().ok()?;
    let mut header = [0; 2];
    fs::File::open(&exe).ok()?.read_exact(&mut header).ok()?;
    if &header == b"#!" || matches!(exe.file_name()?.to_str()?, "rustup" | "mise" | "uv") {
        return None;
    }
    let rust = if matches!(step.tool.as_str(), "cargo" | "clippy") {
        let bin = step.executable.parent()?;
        Some((stamp(&bin.join("rustc"))?, stamp(&bin.join("cargo"))?))
    } else {
        None
    };
    let environment = ["PATH", "HOME", "CARGO_HOME", "RUSTUP_HOME"].map(env::var_os);
    let bundled = if catalog {
        Some(digest(crate::packs::builtin(&step.tool).ok()?.as_bytes()))
    } else {
        None
    };
    // Hash the resolved step (including effective preset and rule sources), not the settings file.
    let data = serde_json::to_vec(&(
        "doctor-v1",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH,
        step,
        &exe,
        stamp(&exe)?,
        rust,
        environment,
        bundled,
    ))
    .ok()?;
    Some(digest(&data))
}

#[cfg(not(unix))]
fn key(_: &Step, _: bool) -> Option<String> {
    None
}
