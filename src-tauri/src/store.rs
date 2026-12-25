use crate::{engine, settings::Settings};
use anyhow::{Result, ensure};
use rusqlite::Connection;
use std::path::Path;
pub struct LocationGuard(std::fs::File);
impl Drop for LocationGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
/// Acquire before reading the database location. Keep this guard until the job is registered.
pub fn location_guard(root: &Path, exclusive: bool) -> Result<LocationGuard> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("location.lock"))?;
    if exclusive {
        file.try_lock()
            .map_err(|_| anyhow::anyhow!("database location in use"))?;
    } else {
        file.lock_shared()?;
    }
    Ok(LocationGuard(file))
}

pub fn open(root: &Path, project: &Path, s: &Settings) -> Result<Connection> {
    let dir = s.directory(root, "database")?;

    let path = dir.join("runs.sqlite");
    ensure!(!path.is_symlink(), "invalid database link");
    ensure!(
        s.database.is_empty() || path.is_file(),
        "configured database unavailable"
    );
    engine::storage(project, &dir)?;
    let mut db = if s.database.is_empty() {
        Connection::open(path)?
    } else {
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?
    };
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(version <= 4, "unsupported history database");
    if version < 4 {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        // A concurrent client may have finished migration while we waited.
        let current: u32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(current <= 4, "unsupported history database");
        if current < 2 {
            tx.execute_batch(" CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY AUTOINCREMENT, project TEXT NOT NULL, created INTEGER DEFAULT(unixepoch()), pinned INTEGER DEFAULT 0, body TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS by_project ON runs(project,id);
CREATE TABLE IF NOT EXISTS exclusions(id INTEGER PRIMARY KEY,project TEXT,tool TEXT,rule TEXT,path TEXT,directory INTEGER,author TEXT,reason TEXT,run INTEGER,created INTEGER DEFAULT(unixepoch()),UNIQUE(project,tool,rule,path,directory));
 CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY AUTOINCREMENT,project TEXT,source TEXT,step TEXT,cancelled INTEGER DEFAULT 0);
 ALTER TABLE exclusions ADD COLUMN hits INTEGER NOT NULL DEFAULT 0;
 ALTER TABLE exclusions ADD COLUMN last_used INTEGER;
 ALTER TABLE exclusions ADD COLUMN misses INTEGER NOT NULL DEFAULT 0;
 ALTER TABLE exclusions ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0;
 ALTER TABLE exclusions ADD COLUMN expires INTEGER;
 ALTER TABLE exclusions ADD COLUMN coverage TEXT;
 PRAGMA user_version=2;")?;
        }
        if current < 3 {
            crate::run_store::migrate(&tx)?;
        } else if current == 3 {
            crate::run_store::split_stderr(&tx)?;
        }
        tx.commit()?;
    }
    crate::run_store::ensure_ranks(&db)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS snapshots(project TEXT NOT NULL,session TEXT NOT NULL,name TEXT NOT NULL,run INTEGER NOT NULL,expires INTEGER NOT NULL,PRIMARY KEY(project,session,name));
    CREATE INDEX IF NOT EXISTS snapshots_by_run ON snapshots(run);
    CREATE TRIGGER IF NOT EXISTS clear_snapshots AFTER DELETE ON runs BEGIN DELETE FROM snapshots WHERE run=OLD.id; END;")?;
    Ok(db)
}

/// Preserve the original database as a rollback copy. Never replace an existing destination.
pub fn relocate(root: &Path, current: &Settings, next: &Settings) -> Result<()> {
    let _guard = location_guard(root, true)?;
    ensure!(
        toml::to_string(&Settings::load_locked(root)?)? == toml::to_string(current)?,
        "settings changed before database relocation"
    );
    ensure!(
        next.database != current.database,
        "database location unchanged"
    );
    let destination = next.directory(root, "database")?;
    for project in next.projects.keys() {
        let path = Path::new(project);
        if let Ok(canonical) = path.canonicalize() {
            engine::validate_storage(&canonical, &destination)?;
        }
    }
    engine::storage(Path::new("/__burnish_unused__"), &destination)?;
    let path = destination.join("runs.sqlite");
    ensure!(
        !path.try_exists()? && !path.is_symlink(),
        "destination already contains a database"
    );
    let mut source = open(root, Path::new("/__burnish_unused__"), current)?;
    let tx = source.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let active: i64 = tx.query_row("SELECT count(*) FROM jobs", [], |r| r.get(0))?;
    ensure!(active == 0, "wait for active checks to finish");
    let mode: String = tx.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    ensure!(mode == "delete", "database must use rollback journaling");
    let file = tempfile::NamedTempFile::new_in(&destination)?;
    let mut from = std::fs::File::open(current.directory(root, "database")?.join("runs.sqlite"))?;
    std::io::copy(&mut from, &mut file.as_file())?;
    file.as_file().sync_all()?;
    {
        let copy =
            Connection::open_with_flags(file.path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let check: String = copy.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        ensure!(check == "ok", "database verification failed");
    }
    file.persist_noclobber(path)?;
    next.save(root)?;
    tx.commit()?;
    Ok(())
}

#[test]
fn verified_relocation_keeps_original_and_refuses_overwrite() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let current = Settings::default();
    let project = Path::new("/project");
    let db = open(root, project, &current).unwrap();
    db.execute("INSERT INTO runs(project,body) VALUES('saved','{}')", [])
        .unwrap();
    let next = Settings {
        database: root.join("external").display().to_string(),
        ..current.clone()
    };
    db.execute("INSERT INTO jobs(project) VALUES('saved')", [])
        .unwrap();
    assert!(relocate(root, &current, &next).is_err());
    db.execute("DELETE FROM jobs", []).unwrap();
    relocate(root, &current, &next).unwrap();
    assert_eq!(Settings::load(root).unwrap().database, next.database);
    let copy = open(root, project, &next).unwrap();
    let saved: String = copy
        .query_row("SELECT project FROM runs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(saved, "saved");
    assert!(root.join("database/runs.sqlite").exists());
    assert!(relocate(root, &next, &current).is_err());
}

#[test]
fn relocation_excludes_registration_and_rejects_stale_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let current = Settings::default();
    let next = Settings {
        database: root.join("destination").display().to_string(),
        ..current.clone()
    };
    let guard = location_guard(root, false).unwrap();
    assert!(relocate(root, &current, &next).is_err());
    drop(guard);
    relocate(root, &current, &next).unwrap();
    let other = Settings {
        database: root.join("other").display().to_string(),
        ..current.clone()
    };
    assert!(relocate(root, &current, &other).is_err());
    assert_eq!(Settings::load(root).unwrap().database, next.database);
}

#[test]
fn relocation_does_not_overwrite_a_newer_settings_save() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let old = Settings::default();
    let next = Settings {
        database: root.join("new").display().to_string(),
        ..old.clone()
    };
    let saved = Settings {
        language: "ru".into(),
        ..old.clone()
    };
    saved.save(root).unwrap();
    assert!(relocate(root, &old, &next).is_err());
    assert_eq!(Settings::load(root).unwrap().language, "ru");
    assert!(!root.join("new").exists());
}

#[test]
fn v1_exclusions_survive_migration_and_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir(root.join("database")).unwrap();
    let db = Connection::open(root.join("database/runs.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE exclusions(id INTEGER PRIMARY KEY,project TEXT,tool TEXT,rule TEXT,path TEXT,directory INTEGER,author TEXT,reason TEXT,run INTEGER,created INTEGER DEFAULT(unixepoch()),UNIQUE(project,tool,rule,path,directory));
        INSERT INTO exclusions(project,tool,rule,path,directory,author,reason,run) VALUES('p','ruff','F401','test.py',0,'Agent','public',1); PRAGMA user_version=1;").unwrap();
    drop(db);
    for _ in 0..2 {
        let db = open(root, Path::new("/project"), &Settings::default()).unwrap();
        let list = crate::history::exclusions(&db, "p").unwrap();
        assert_eq!(list[0]["reason"], "public");
        assert_eq!(list[0]["hits"], 0);
        assert_eq!(list[0]["state"], "active");
    }
}
