//! Cooperative local workers. The invoking process owns the job and its lock.
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    fs::{self, File},
    path::Path,
    time::Duration,
};

thread_local! {static ACTIVE:RefCell<Option<(i64,Connection)>>=const{RefCell::new(None)};}
pub struct Job<'a> {
    db: &'a Connection,
    id: i64,
    lock: JobLock,
}
struct JobLock {
    path: std::path::PathBuf,
    file: File,
}
impl JobLock {
    fn open(root: &Path, id: i64, create: bool) -> Result<Option<Self>> {
        let dir = root.join("jobs");
        ensure!(!dir.is_symlink(), "invalid jobs directory");
        fs::create_dir_all(&dir)?;
        let path = dir.join(id.to_string());
        if !create {
            match path.symlink_metadata() {
                Ok(m) => ensure!(m.is_file() && m.len() == 0, "invalid job lock"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
            }
        }
        let file = match File::options().create_new(create).write(true).open(&path) {
            Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        Ok(Some(Self { path, file }))
    }
    fn remove(&self) {
        if self.path.parent().is_none_or(Path::is_symlink) {
            return;
        }
        let (Ok(current), Ok(held)) = (self.path.symlink_metadata(), self.file.metadata()) else {
            return;
        };
        if !current.is_file() || current.len() != 0 || held.len() != 0 {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (current.dev(), current.ino()) != (held.dev(), held.ino()) {
                return;
            }
        }
        let _ = fs::remove_file(&self.path);
    }
}
fn reap(db: &Connection, root: &Path) -> Result<()> {
    let mut stmt = db.prepare("SELECT id FROM jobs")?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    for id in ids {
        let lock = JobLock::open(root, id, false)?;
        if lock.as_ref().is_none_or(|l| l.file.try_lock().is_ok()) {
            db.execute("DELETE FROM jobs WHERE id=?", [id])?;
            if let Some(lock) = lock {
                lock.remove();
            }
        }
    }
    Ok(())
}
impl<'a> Job<'a> {
    pub fn start(
        db: &'a Connection,
        root: &Path,
        project: &Path,
        source: crate::outcome::Source,
    ) -> Result<Self> {
        Self::start_notifying(db, root, project, source, |_| {})
    }
    pub(crate) fn start_notifying(
        db: &'a Connection,
        root: &Path,
        project: &Path,
        source: crate::outcome::Source,
        registered: impl FnOnce(i64),
    ) -> Result<Self> {
        reap(db, root)?;
        let tx = db.unchecked_transaction()?;
        let (id, lock) = loop {
            tx.execute(
                "INSERT INTO jobs(project,source,step) VALUES(?,?,'queued')",
                params![project.display().to_string(), source.as_str()],
            )?;
            let id = tx.last_insert_rowid();
            match JobLock::open(root, id, true) {
                Ok(Some(lock)) => break (id, lock),
                Ok(None) => anyhow::bail!("missing job lock"),
                Err(err)
                    if err
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) =>
                {
                    // A crash before COMMIT rolls back the id but leaves its file.
                    // Advance the sequence without adopting or deleting a pre-existing file.
                    tx.execute("DELETE FROM jobs WHERE id=?", [id])?;
                    let path = root.join("jobs").join(id.to_string());
                    if !path
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.len() == 0)
                    {
                        tx.commit()?;
                        return Err(err.context("unrecognized job lock"));
                    }
                }
                Err(err) => return Err(err),
            }
        };
        if let Err(e) = lock.file.lock() {
            lock.remove();
            return Err(e.into());
        }
        if let Err(e) = tx.commit() {
            lock.remove();
            return Err(e.into());
        }
        let job = Self { db, id, lock };
        registered(id);
        loop {
            let (first,cancel):(i64,bool)=db.query_row("SELECT (SELECT min(id) FROM jobs WHERE project=j.project), cancelled FROM jobs j WHERE id=?",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;
            ensure!(!cancel, "cancelled while queued");
            if first == id {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            reap(db, root)?
        }
        let reader = Connection::open_with_flags(
            db.path()
                .ok_or_else(|| anyhow::anyhow!("missing job database"))?,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        reader.busy_timeout(Duration::from_millis(100))?;
        ACTIVE.replace(Some((id, reader)));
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
        ACTIVE.replace(None);
        let _ = self.db.execute("DELETE FROM jobs WHERE id=?", [self.id]);
        self.lock.remove();
    }
}
pub fn cancelled() -> Result<bool> {
    ACTIVE.with_borrow(|active| {
        let Some((id, db)) = active else {
            return Ok(false);
        };
        Ok(db
            .prepare_cached("SELECT cancelled FROM jobs WHERE id=?")?
            .query_row([id], |r| r.get(0))?)
    })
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

/// Transient read failures do not constitute a cancellation request.
#[derive(Default)]
pub(crate) struct PollState(u8);
impl PollState {
    pub fn observe(&mut self, result: Result<bool>) -> Result<bool> {
        match result {
            Ok(cancelled) => {
                self.0 = 0;
                Ok(cancelled)
            }
            Err(e) => {
                self.0 += 1;
                if self.0 >= 3 {
                    Err(e.context("cannot read check status"))
                } else {
                    Ok(false)
                }
            }
        }
    }
}
#[test]
fn polling_distinguishes_failures_and_requested_cancellation() {
    let mut state = PollState::default();
    let error = || Err(anyhow::anyhow!("busy"));
    assert!(!state.observe(error()).unwrap());
    assert!(!state.observe(Ok(false)).unwrap());
    assert!(state.observe(Ok(true)).unwrap());
    assert!(!state.observe(error()).unwrap());
    assert!(!state.observe(error()).unwrap());
    assert!(state.observe(error()).is_err());
}

#[test]
fn registration_reports_the_queued_job_before_waiting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = Path::new("/project");
    let source = crate::outcome::Source::Desktop;
    let db = crate::store::open(root, project, &Default::default()).unwrap();
    let running = Job::start(&db, root, project, source).unwrap();
    let worker = crate::store::open(root, project, &Default::default()).unwrap();
    std::thread::scope(|scope| {
        let running_id = running.id;
        scope.spawn(move || {
            let result = Job::start_notifying(&worker, root, project, source, |id| {
                assert_ne!(id, running_id);
                let n = worker
                    .execute(
                        "UPDATE jobs SET cancelled=1 WHERE id=? AND step='queued'",
                        [id],
                    )
                    .unwrap();
                assert_eq!(n, 1);
            });
            assert!(
                result
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("cancelled while queued")
            );
        });
    });
    running.step("ruff").unwrap();
    assert!(!cancelled().unwrap());
    drop(running);
    assert_eq!(root.join("jobs").read_dir().unwrap().count(), 0);
}

#[test]
fn interrupted_registration_does_not_block_queue_or_claim_existing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = Path::new("/project");
    let source = crate::outcome::Source::Desktop;
    let db = crate::store::open(root, project, &Default::default()).unwrap();
    let locks = root.join("jobs");
    fs::create_dir(&locks).unwrap();
    fs::write(locks.join("1"), "").unwrap();
    let job = Job::start(&db, root, project, source).unwrap();
    assert_ne!(job.id, 1);
    drop(job);
    assert!(locks.join("1").is_file());
    fs::write(locks.join("3"), "other").unwrap();
    assert!(Job::start(&db, root, project, source).is_err());
    let next = Job::start(&db, root, project, source).unwrap();
    assert!(next.id > 3);
    assert_eq!(fs::read_to_string(locks.join("3")).unwrap(), "other");
}
