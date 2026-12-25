use crate::{engine, settings::Settings};
use anyhow::{Result, ensure};
use rusqlite::Connection;
use std::path::Path;
pub fn open(root: &Path, project: &Path, s: &Settings) -> Result<Connection> {
    let dir = s.directory(root, "database")?;
    engine::storage(project, &dir)?;
    let db = Connection::open(dir.join("runs.sqlite"))?;
    let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(version <= 1, "unsupported history database");
    if version == 0 {
        db.execute_batch("BEGIN IMMEDIATE;
 CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY AUTOINCREMENT, project TEXT NOT NULL, created INTEGER DEFAULT(unixepoch()), pinned INTEGER DEFAULT 0, body TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS by_project ON runs(project,id);
 PRAGMA user_version=1; COMMIT;")?;
    }
    Ok(db)
}
