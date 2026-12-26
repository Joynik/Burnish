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
        // Publish the folder and marker together. A concurrent winner must pass the same checks.
        let staging = tempfile::tempdir_in(dir)?;
        fs::write(staging.path().join(".owned"), "Burnish cache v1")?;
        if let Err(error) = fs::rename(staging.path(), &p)
            && !p.is_dir()
        {
            return Err(error.into());
        }
    }
    ensure!(
        !p.is_symlink()
            && !p.join(".owned").is_symlink()
            && fs::read_to_string(p.join(".owned"))? == "Burnish cache v1",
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
        let id = cache_key(project, name);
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
    clean_with(base, limit, days, &[])
}
// Metadata lives beside the writable tool directory, under the same lease and quota.
const SIDECARS: [&str; 2] = ["clean", "doctor"];
fn index_bytes(path: &Path) -> u64 {
    SIDECARS
        .iter()
        .map(|ext| {
            path.with_extension(ext)
                .symlink_metadata()
                .ok()
                .filter(|m| m.is_file())
                .map_or(0, |m| m.len())
        })
        .sum()
}
fn remove_index(path: &Path) -> Result<()> {
    for ext in SIDECARS {
        if let Err(err) = fs::remove_file(path.with_extension(ext))
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err.into());
        }
    }
    Ok(())
}
fn clean_with(
    base: &Path,
    limit: u64,
    days: u32,
    recent: &[crate::engine::StepTime],
) -> Result<u64> {
    if !base.join("burnish-v1").exists() {
        return Ok(0);
    }
    let dir = folder(base)?;
    let guard = lock(&dir.join(".lock"))?;
    guard.lock()?;
    let inventory = dir.join(".sizes.json");
    let reuse = !recent.is_empty()
        && !inventory.is_symlink()
        && inventory
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 4 * 1024 * 1024);
    let old: std::collections::BTreeMap<String, (u64, u64)> = if reuse {
        fs::read(&inventory)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    } else {
        Default::default()
    };
    let mut sizes = std::collections::BTreeMap::new();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_secs();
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
        let (size, measured) = recent
            .iter()
            .find(|s| s.cache_directory == path)
            .map(|s| (s.cache_bytes, now))
            .or_else(|| {
                old.get(id.as_ref())
                    .copied()
                    .filter(|(_, when)| now.saturating_sub(*when) < 86400)
            })
            .unwrap_or_else(|| (bytes(&path), now));
        sizes.insert(id.to_string(), (size, measured));
        let size = size + index_bytes(&path);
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
        if let Some(id) = path.file_name().and_then(|s| s.to_str()) {
            sizes.remove(id);
        }
        remove_index(&path)?;
        fs::remove_dir_all(path)?;
        fs::remove_file(lease)?;
        total -= size;
    }
    if !inventory.is_symlink() {
        let tmp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(tmp.as_file(), &sizes)?;
        tmp.persist(inventory)?;
    }
    Ok(before - total)
}
pub fn log(root: &Path, channel: &str, event: &str) {
    let _ = write_log(root, channel, event);
}
fn write_log(root: &Path, channel: &str, event: &str) -> Result<()> {
    let dir = root.join("logs");
    ensure!(!dir.is_symlink(), "invalid log directory");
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
pub fn prune(root: &Path, s: &Settings, recent: &[crate::engine::StepTime]) -> Result<()> {
    clean_with(
        &s.directory(root, "cache")?,
        u64::from(s.cache_mb) * 1048576,
        30,
        recent,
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

fn cache_key(project: &Path, name: &str) -> String {
    let mut key = DefaultHasher::new();
    (project, name).hash(&mut key);
    format!("{:016x}", key.finish())
}

pub fn project_data(
    root: &Path,
    s: &Settings,
    project: &str,
    db: &mut rusqlite::Connection,
    reset: bool,
) -> Result<serde_json::Value> {
    use rusqlite::TransactionBehavior;
    ensure!(s.projects.contains_key(project), "unknown project");
    let tx = db.transaction_with_behavior(if reset {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    })?;
    let count = |sql: &str| tx.query_row(sql, [project], |row| row.get::<_, i64>(0));
    let runs = count("SELECT count(*) FROM runs WHERE project=?")?;
    let exclusions = count("SELECT count(*) FROM exclusions WHERE project=?")?;
    let agents = count("SELECT count(*) FROM exclusions WHERE project=? AND author='Agent'")?;
    if reset {
        ensure!(
            count("SELECT count(*) FROM jobs WHERE project=?")? == 0,
            "project has active checks"
        );
    }
    let mut caches = vec![];
    let base = s.directory(root, "cache")?;
    if base.join("burnish-v1").exists() {
        let dir = folder(&base)?;
        let guard = lock(&dir.join(".lock"))?;
        guard.lock()?;
        let names = s
            .presets
            .keys()
            .filter_map(|k| k.split_once('-').map(|p| p.0))
            .chain(s.tools.keys().map(String::as_str))
            .collect::<std::collections::BTreeSet<_>>();
        for tool in names {
            let id = cache_key(Path::new(project), tool);
            let path = dir.join(&id);
            let lease = dir.join(format!("{id}.lease"));
            if path.is_symlink() || !path.is_dir() || lease.is_symlink() || !lease.is_file() {
                continue;
            }
            caches.push(serde_json::json!([tool, bytes(&path) + index_bytes(&path)]));
            if reset {
                let handle = lock(&lease)?;
                handle.try_lock()?;
                remove_index(&path)?;
                fs::remove_dir_all(path)?;
                fs::remove_file(lease)?;
            }
        }
    }
    if reset {
        tx.execute("DELETE FROM runs WHERE project=?", [project])?;
        tx.execute("DELETE FROM exclusions WHERE project=?", [project])?;
    }
    tx.commit()?;
    Ok(serde_json::json!({"runs":runs,"exclusions":exclusions,"agents":agents,"caches":caches}))
}

#[test]
fn reset_is_scoped_and_rejects_active_projects() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut s = Settings::default();
    s.projects.insert("/a".into(), Default::default());
    let mut db = crate::store::open(root, Path::new("/a"), &s).unwrap();
    let base = root.join("cache");
    let cache = |project: &str| {
        let cache = Cache::for_tool(Path::new(project), &base, "ruff").unwrap();
        fs::write(cache.path.join("data"), "hello").unwrap();
        cache.path.clone()
    };
    let a = cache("/a");
    let b = cache("/b");
    db.execute("INSERT INTO jobs(project) VALUES('/a')", [])
        .unwrap();
    assert!(project_data(root, &s, "/a", &mut db, true).is_err());
    assert!(a.exists());
    db.execute("DELETE FROM jobs", []).unwrap();
    let report = project_data(root, &s, "/a", &mut db, false).unwrap();
    assert_eq!(report["caches"][0][1], 5);
    assert!(a.exists());
    project_data(root, &s, "/a", &mut db, true).unwrap();
    assert!(!a.exists());
    assert!(b.exists());
    assert!(s.projects.contains_key("/a"));
}

/// Never recursively walk the user's chosen parent (it may be a shared volume).
pub fn owned_bytes(base: &Path, kind: &str) -> u64 {
    match kind {
        "cache" => {
            let dir = base.join("burnish-v1");
            if dir.is_symlink()
                || fs::read_to_string(dir.join(".owned")).as_deref().ok()
                    != Some("Burnish cache v1")
            {
                0
            } else {
                bytes(&dir)
            }
        }
        "temporary" => crate::workspace::usage(base),
        "database" => [
            "runs.sqlite",
            "runs.sqlite-journal",
            "runs.sqlite-wal",
            "runs.sqlite-shm",
        ]
        .iter()
        .map(|file| bytes(&base.join(file)))
        .sum(),
        "logs" | "backups" => bytes(base),
        _ => 0,
    }
}

#[test]
fn storage_ignores_unrelated_files_in_shared_locations() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    fs::write(base.join("unrelated"), [0; 1024]).unwrap();
    fs::write(base.join("runs.sqlite"), [0; 20]).unwrap();
    let cache = folder(base).unwrap();
    fs::write(cache.join("example"), [0; 10]).unwrap();
    let temp = crate::workspace::Workspace::create(base).unwrap();
    fs::write(temp.path().join("file"), [0; 50]).unwrap();
    fs::write(base.join("burnish-work-v1/unrelated"), [0; 1024]).unwrap();
    assert_eq!(owned_bytes(base, "database"), 20);
    assert_eq!(owned_bytes(base, "cache"), bytes(&cache));
    assert_eq!(owned_bytes(base, "temporary"), 50);
}

#[test]
fn project_usage_and_cleanup_include_ruff_index() {
    let root = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    s.projects.insert("/fixture".into(), Default::default());
    let mut db = crate::store::open(root.path(), Path::new("/fixture"), &s).unwrap();
    let base = root.path().join("cache");
    let lease = Cache::for_tool(Path::new("/fixture"), &base, "ruff").unwrap();
    let index = lease.path.with_extension("clean");
    fs::write(&index, "data").unwrap();
    assert_eq!(clean(&base, 0, 30).unwrap(), 0);
    drop(lease);
    let info = project_data(root.path(), &s, "/fixture", &mut db, false).unwrap();
    assert_eq!(info["caches"][0][1], 4);
    assert_eq!(clean(&base, 0, 30).unwrap(), 4);
    assert!(!index.exists());
}

#[cfg(unix)]
#[test]
fn logging_never_follows_a_redirected_log_directory() {
    let root = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(project.path(), root.path().join("logs")).unwrap();
    log(root.path(), "application", "check started");
    assert!(!project.path().join("application.log").exists());
}

#[test]
fn simultaneous_first_cache_users_see_a_complete_marker() {
    for _ in 0..8 {
        let t = tempfile::tempdir().unwrap();
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    barrier.wait();
                    folder(t.path()).unwrap();
                });
            }
        });
    }
}
