//! Cooperative local workers. The invoking process owns the job and its lock.
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    fs::{self, File},
    path::Path,
    time::Duration,
};

thread_local! {static ACTIVE:Cell<Option<i64>>=const{Cell::new(None)};}
pub struct Job<'a> {
    db: &'a Connection,
    id: i64,
    _lock: File,
}
fn lock(root: &Path, id: i64) -> Result<File> {
    let dir = root.join("jobs");
    fs::create_dir_all(&dir)?;
    Ok(File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(id.to_string()))?)
}
fn reap(db: &Connection, root: &Path) -> Result<()> {
    let mut stmt = db.prepare("SELECT id FROM jobs")?;
    for id in stmt.query_map([], |r| r.get::<_, i64>(0))? {
        let id = id?;
        let f = lock(root, id)?;
        if f.try_lock().is_ok() {
            db.execute("DELETE FROM jobs WHERE id=?", [id])?;
            let _ = fs::remove_file(root.join("jobs").join(id.to_string()));
        }
    }
    Ok(())
}
impl<'a> Job<'a> {
    pub fn start(db: &'a Connection, root: &Path, project: &Path, source: &str) -> Result<Self> {
        reap(db, root)?;
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO jobs(project,source,step) VALUES(?,?,'queued')",
            params![project.display().to_string(), source],
        )?;
        let id = tx.last_insert_rowid();
        let file = lock(root, id)?;
        file.lock()?;
        tx.commit()?;
        let job = Self {
            db,
            id,
            _lock: file,
        };
        loop {
            let (first,cancel):(i64,bool)=db.query_row("SELECT (SELECT min(id) FROM jobs WHERE project=j.project), cancelled FROM jobs j WHERE id=?",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;
            ensure!(!cancel, "cancelled while queued");
            if first == id {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            reap(db, root)?
        }
        ACTIVE.set(Some(id));
        Ok(job)
    }
    pub fn step(&self, name: &str) -> Result<()> {
        ensure!(
            self.db.execute(
                "UPDATE jobs SET step=? WHERE id=? AND cancelled=0",
                params![name, self.id]
            )? == 1,
            "cancelled"
        );
        Ok(())
    }
}
impl Drop for Job<'_> {
    fn drop(&mut self) {
        ACTIVE.set(None);
        let _ = self.db.execute("DELETE FROM jobs WHERE id=?", [self.id]);
        if let Ok(home) = crate::engine::home() {
            let _ = fs::remove_file(home.join("jobs").join(self.id.to_string()));
        }
    }
}
pub fn cancelled() -> bool {
    let Some(id) = ACTIVE.get() else { return false };
    crate::history::connection()
        .and_then(|db| {
            Ok(db.query_row("SELECT cancelled FROM jobs WHERE id=?", [id], |r| r.get(0))?)
        })
        .unwrap_or(true)
}
pub fn cancel(id: i64) -> Result<()> {
    ensure!(
        crate::history::connection()?.execute("UPDATE jobs SET cancelled=1 WHERE id=?", [id])? == 1,
        "job is no longer active"
    );
    Ok(())
}
pub fn list() -> Result<Value> {
    let db = crate::history::connection()?;
    reap(&db, &crate::engine::home()?)?;
    let mut q = db.prepare("SELECT id,project,source,step FROM jobs ORDER BY id")?;
    Ok(json!(
        q.query_map([], |r| Ok(json!([
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?
        ])))?
        .collect::<rusqlite::Result<Vec<_>>>()?
    ))
}
