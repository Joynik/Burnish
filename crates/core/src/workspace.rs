//! Crash recovery for owned workspaces. Only the inner work directory is writable by checks.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

const PREFIX: &str = "burnish-step-";
const MARKER: &str = "Burnish temporary workspace v1";

pub struct Workspace {
    path: PathBuf,
    _dir: tempfile::TempDir,
    _owner: File,
}
impl Workspace {
    pub fn create(base: &Path) -> io::Result<Self> {
        let root = base.join("burnish-work-v1");
        if root.is_symlink() {
            return Err(io::Error::other("invalid temporary root"));
        }
        fs::create_dir_all(&root)?;
        let base = root.as_path();
        recover(base)?;
        let dir = tempfile::Builder::new().prefix(PREFIX).tempdir_in(base)?;
        let mut owner = File::create_new(dir.path().join("owner"))?;
        owner.lock()?;
        owner.write_all(MARKER.as_bytes())?;
        let path = dir.path().join("work");
        fs::create_dir(&path)?;
        Ok(Self {
            path,
            _owner: owner,
            _dir: dir,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn usage(base: &Path) -> u64 {
    let root = base.join("burnish-work-v1");
    if root.is_symlink() {
        return 0;
    }
    root.read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry.file_name().to_string_lossy().starts_with(PREFIX)
                && entry.file_type().is_ok_and(|t| t.is_dir())
        })
        .filter(|entry| {
            let marker = entry.path().join("owner");
            !marker.is_symlink() && fs::read_to_string(marker).as_deref().ok() == Some(MARKER)
        })
        .map(|entry| crate::maintenance::bytes(&entry.path().join("work")))
        .sum()
}
fn recover(base: &Path) -> io::Result<()> {
    for entry in base.read_dir()?.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX)
            || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let dir = entry.path();
        let path = dir.join("owner");
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == MARKER.len() as u64)
        {
            continue;
        }
        let Ok(owner) = File::options().read(true).write(true).open(&path) else {
            continue;
        };
        if owner.try_lock().is_err() || fs::read_to_string(&path).as_deref().ok() != Some(MARKER) {
            continue;
        }
        let work = dir.join("work");
        if work.is_symlink() {
            continue;
        }
        if work.is_dir() {
            fs::remove_dir_all(work)?
        }
        fs::remove_file(path)?;
        // Never recursively delete other content in a configurable temporary root.
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

#[test]
fn only_abandoned_owned_workspaces_are_recovered() {
    let base = tempfile::tempdir().unwrap();
    let active = Workspace::create(base.path()).unwrap();
    let root = base.path().join("burnish-work-v1");
    let unrelated = root.join("burnish-step-private");
    fs::create_dir(&unrelated).unwrap();
    let abandoned = root.join("burnish-step-test");
    fs::create_dir_all(abandoned.join("work")).unwrap();
    fs::write(abandoned.join("owner"), MARKER).unwrap();
    fs::write(abandoned.join("work/output"), "partial").unwrap();
    recover(&root).unwrap();
    assert!(!abandoned.exists());
    assert!(active.path().is_dir());
    let path = active.path().to_path_buf();
    drop(active);
    assert!(!path.exists());
    assert!(unrelated.exists());
}
