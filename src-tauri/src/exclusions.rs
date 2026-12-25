//! Index once per report set. Reading saved results must never change usage statistics.
use crate::{
    diagnostics::Finding,
    engine::{Report, Run},
};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Paths {
    exact: HashMap<String, i64>,
    directories: HashMap<PathBuf, i64>,
}
#[derive(Default)]
pub(crate) struct Index(HashMap<String, HashMap<String, Paths>>);
impl Index {
    pub(crate) fn load(db: &Connection, project: &str) -> Result<Self> {
        let mut index = Self::default();
        let mut stmt=db.prepare("SELECT id,tool,rule,path,directory FROM exclusions WHERE project=?1 AND disabled=0 AND (expires IS NULL OR expires>unixepoch())")?;
        let mut rows = stmt.query([project])?;
        while let Some(row) = rows.next()? {
            let paths = index
                .0
                .entry(row.get(1)?)
                .or_default()
                .entry(row.get(2)?)
                .or_default();
            if row.get::<_, bool>(4)? {
                paths
                    .directories
                    .insert(PathBuf::from(row.get::<_, String>(3)?), row.get(0)?);
            } else {
                paths.exact.insert(row.get(3)?, row.get(0)?);
            }
        }
        Ok(index)
    }
    pub(crate) fn matches(&self, f: &Finding, mut hit: impl FnMut(i64)) -> bool {
        let Some(paths) = self.0.get(&f.tool).and_then(|rules| rules.get(&f.code)) else {
            return false;
        };
        let mut found = false;
        if let Some(id) = paths.exact.get(&f.file) {
            hit(*id);
            found = true;
        }
        if !paths.directories.is_empty() {
            for path in Path::new(&f.file).ancestors() {
                if let Some(id) = paths.directories.get(path) {
                    hit(*id);
                    found = true;
                }
            }
        }
        found
    }
}

pub fn has_active(db: &Connection, project: &str, report: &Report) -> Result<bool> {
    let index = Index::load(db, project)?;
    Ok(report.findings.is_empty() || report.findings.iter().any(|f| !index.matches(f, |_| {})))
}
pub(crate) fn apply(db: &Connection, run: &mut Run, record: bool) -> Result<()> {
    let index = Index::load(db, &run.project)?;
    let mut hits = HashMap::<i64, i64>::new();
    for row in run.reports.iter_mut().flat_map(|r| &mut r.findings) {
        row.excluded = index.matches(row, |id| *hits.entry(id).or_default() += 1);
    }
    if !record {
        return Ok(());
    }
    if crate::history::pin_blocker(run).is_none() && run.targets.is_empty() {
        let scope = crate::history::coverage(run)?.to_string();
        db.execute("UPDATE exclusions SET misses=misses+1 WHERE project=?1 AND coverage=?2 AND disabled=0 AND (expires IS NULL OR expires>unixepoch())",params![run.project,scope])?;
    }
    let mut update = db
        .prepare("UPDATE exclusions SET hits=hits+?1,last_used=unixepoch(),misses=0 WHERE id=?2")?;
    for (id, count) in hits {
        update.execute(params![count, id])?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed_matches_agree_with_reference_on_large_project() {
        let tmp = tempfile::tempdir().unwrap();
        let db =
            crate::store::open(tmp.path(), Path::new("/project"), &Default::default()).unwrap();
        let tx = db.unchecked_transaction().unwrap();
        let rules: Vec<_> = (0..500).map(|i| (format!("dir{i}"), i % 2 == 0)).collect();
        for (path, dir) in &rules {
            tx.execute("INSERT INTO exclusions(project,tool,rule,path,directory) VALUES('p','ruff','F',?,?)",params![path,dir]).unwrap();
        }
        let index = Index::load(&tx, "p").unwrap();
        let mut row:Finding=serde_json::from_value(serde_json::json!({"tool":"ruff","code":"F","file":"","line":1,"column":2,"severity":"error","message":"test"})).unwrap();
        for i in 0..10_000 {
            let dir = i % 700;
            row.file = if i % 3 == 0 {
                format!("dir{dir}")
            } else {
                format!("dir{dir}/a.py")
            };
            let expected = rules.iter().any(|(path, is_dir)| {
                if *is_dir {
                    Path::new(&row.file).starts_with(path)
                } else {
                    row.file == *path
                }
            });
            assert_eq!(index.matches(&row, |_| {}), expected);
        }
    }
}
