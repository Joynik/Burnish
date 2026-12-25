use crate::{engine, settings::Settings};
use anyhow::{Result, ensure};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn bytes(path: &Path) -> u64 {
    let Ok(m) = path.symlink_metadata() else {
        return 0;
    };
    if m.is_symlink() {
        0
    } else if m.is_dir() {
        path.read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| bytes(&e.path()))
            .sum()
    } else {
        m.len()
    }
}
fn lock(path: &Path) -> Result<File> {
    ensure!(!path.is_symlink(), "refusing symlink");
    Ok(File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)?)
}
fn folder(dir: &Path) -> Result<PathBuf> {
    let p = dir.join("burnish-v1");
    ensure!(!p.is_symlink(), "invalid cache root");
    if !p.exists() {
        match fs::create_dir(&p) {
            Ok(()) => fs::write(p.join(".owned"), "Burnish cache v1")?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(
        fs::read_to_string(p.join(".owned"))? == "Burnish cache v1",
        "unrecognized cache root"
    );
    Ok(p)
}
pub struct Cache {
    pub path: PathBuf,
    lease: File,
}
impl Drop for Cache {
    fn drop(&mut self) {
        // Release explicitly even when a concurrent fork briefly retains a descriptor.
        let _ = self.lease.unlock();
    }
}
impl Cache {
    pub fn for_tool(project: &Path, base: &Path, name: &str) -> Result<Self> {
        engine::storage(project, base)?;
        let dir = folder(base)?;
        let guard = lock(&dir.join(".lock"))?;
        guard.lock()?;
        let mut key = DefaultHasher::new();
        (project, name).hash(&mut key);
        let id = format!("{:016x}", key.finish());
        let lease = lock(&dir.join(format!("{id}.lease")))?;
        lease.try_lock()?;
        lease.set_modified(SystemTime::now())?;
        let path = dir.join(id);
        ensure!(!path.is_symlink(), "invalid cache link");
        fs::create_dir_all(&path)?;
        Ok(Self { path, lease })
    }
}
pub fn clean(base: &Path, limit: u64, days: u32) -> Result<u64> {
    if !base.join("burnish-v1").exists() {
        return Ok(0);
    }
    let dir = folder(base)?;
    let guard = lock(&dir.join(".lock"))?;
    guard.lock()?;
    let mut entries = vec![];
    let mut total = 0;
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let n = entry.file_name();
        let id = n.to_string_lossy();
        if id.len() != 16
            || !id.bytes().all(|x| x.is_ascii_hexdigit())
            || !entry.file_type()?.is_dir()
        {
            continue;
        }
        let path = entry.path();
        let lease = dir.join(format!("{id}.lease"));
        if !lease.is_file() || lease.is_symlink() {
            continue;
        }
        let size = bytes(&path);
        total += size;
        entries.push((lease.metadata()?.modified()?, path, lease, size))
    }
    entries.sort();
    let before = total;
    for (time, path, lease, size) in entries {
        if total <= limit && time.elapsed().unwrap_or_default().as_secs() < u64::from(days) * 86400
        {
            continue;
        }
        let file = lock(&lease)?;
        if file.try_lock().is_err() {
            continue;
        }
        fs::remove_dir_all(path)?;
        fs::remove_file(lease)?;
        total -= size;
    }
    Ok(before - total)
}
pub fn log(root: &Path, channel: &str, event: &str) {
    let _ = write_log(root, channel, event);
}
fn write_log(root: &Path, channel: &str, event: &str) -> Result<()> {
    let dir = root.join("logs");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{channel}.log"));
    ensure!(!path.is_symlink(), "invalid log");
    if path.metadata().is_ok_and(|m| m.len() > 1024 * 1024) {
        fs::rename(&path, dir.join(format!("{channel}.previous.log")))?
    }
    let mut file = File::options().append(true).create(true).open(path)?;
    writeln!(
        file,
        "{} {event}",
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)?
            .as_secs()
    )?;
    Ok(())
}
pub fn prune(root: &Path, s: &Settings) -> Result<()> {
    clean(
        &s.directory(root, "cache")?,
        u64::from(s.cache_mb) * 1048576,
        30,
    )?;
    Ok(())
}
#[test]
fn cleanup_respects_ownership_and_active_leases() {
    let d = tempfile::tempdir().unwrap();
    let cache = Cache::for_tool(Path::new("/fixture"), d.path(), "demo").unwrap();
    fs::write(cache.path.join("x"), "cache").unwrap();
    fs::write(d.path().join("unrelated"), "preserved").unwrap();
    assert_eq!(clean(d.path(), 0, 0).unwrap(), 0);
    drop(cache);
    assert_eq!(clean(d.path(), 0, 0).unwrap(), 5);
    assert!(d.path().join("unrelated").exists());
}
