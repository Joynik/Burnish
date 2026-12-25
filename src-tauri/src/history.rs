use crate::outcome::Author;
use crate::{
    diagnostics::Finding,
    engine::{self, Run},
    settings::Settings,
    store,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path};
/// Keep the location stable until SQLite has closed, including commits and rollbacks.
pub struct Session {
    db: Connection,
    _location: store::LocationGuard,
}
impl std::ops::Deref for Session {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.db
    }
}
impl std::ops::DerefMut for Session {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.db
    }
}
pub fn connection() -> Result<Session> {
    connect_at(&engine::home()?)
}
fn connect_at(root: &Path) -> Result<Session> {
    std::fs::create_dir_all(root)?;
    let location = store::location_guard(root, false)?;
    let db = store::open(
        root,
        Path::new("/__burnish_unused__"),
        &Settings::load_locked(root)?,
    )?;
    Ok(Session {
        db,
        _location: location,
    })
}
pub fn list(db: &Connection) -> Result<Value> {
    let mut st =
        db.prepare("SELECT id,project,created,pinned FROM runs ORDER BY id DESC LIMIT 100")?;
    Ok(json!(
        st.query_map([], |r| Ok(json!([
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, bool>(3)?
        ])))?
        .collect::<rusqlite::Result<Vec<_>>>()?
    ))
}
pub fn read(db: &Connection, id: i64) -> Result<Run> {
    let text: String = db.query_row("SELECT body FROM runs WHERE id=?1", [id], |r| r.get(0))?;
    let mut run: Run = serde_json::from_str(&text)?;
    run.id = id;
    apply(db, &mut run)?;
    Ok(run)
}
fn key(f: &Finding) -> (String, String, String, String) {
    (
        f.tool.clone(),
        f.file.clone(),
        f.code.clone(),
        f.message.clone(),
    )
}
pub(crate) fn complete(r: &Run) -> bool {
    r.plan.len() == r.reports.len()
        && r.reports
            .iter()
            .all(|r| matches!(r.status.as_str(), "findings" | "passed"))
}
fn compare(run: &mut Run, previous: Run) {
    run.compared_to = Some(previous.id);
    let mut old = HashMap::new();
    for f in previous.reports.into_iter().flat_map(|r| r.findings) {
        old.entry(key(&f)).or_insert_with(Vec::new).push(f)
    }
    for f in run.reports.iter_mut().flat_map(|r| &mut r.findings) {
        f.change = if old.get_mut(&key(f)).and_then(Vec::pop).is_some() {
            crate::outcome::Change::Existing
        } else {
            crate::outcome::Change::New
        }
    }
    run.resolved = old.into_values().flatten().collect();
    run.resolved.sort_by_cached_key(key);
}
pub fn pin_blocker(run: &Run) -> Option<&'static str> {
    if !complete(run) {
        Some("incomplete")
    } else if run
        .plan
        .iter()
        .any(|s| s.settings.mode() == crate::outcome::ConfigMode::Project)
    {
        Some("external")
    } else {
        None
    }
}
fn coverage(run: &Run) -> Result<Value> {
    let mut plan = serde_json::to_value(&run.plan)?;
    for step in plan.as_array_mut().context("invalid plan")? {
        if let Some(map) = step.as_object_mut() {
            map.remove("coverage");
            map.remove("candidates");
            map.remove("rule_sources");
        }
    }
    let targets = run
        .targets
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    Ok(json!([targets, plan]))
}
pub fn record(db: &Connection, run: &mut Run, s: &Settings) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    if pin_blocker(run) == Some("external") {
        run.warning
            .push_str(" Comparison unavailable for external project settings.");
    } else if complete(run) {
        let mut stmt = tx.prepare(
            "SELECT id,body,pinned FROM runs WHERE project=?1 ORDER BY pinned DESC,id DESC",
        )?;
        let mut rows = stmt.query([&run.project])?;
        let key = coverage(run)?;
        let mut other_pin = false;
        let mut matched_pin = false;
        while let Some(r) = rows.next()? {
            let mut prev: Run = serde_json::from_str(&r.get::<_, String>(1)?)?;
            if pin_blocker(&prev).is_none() && coverage(&prev)? == key {
                matched_pin = r.get(2)?;
                prev.id = r.get(0)?;
                compare(run, prev);
                break;
            }
            other_pin |= r.get::<_, bool>(2)?;
        }
        if other_pin && !matched_pin {
            run.warning.push_str(" Pinned run has different coverage")
        }
    } else {
        run.warning.push_str(" Incomplete run")
    }
    run.warning = run.warning.trim().to_string();
    tx.execute(
        "INSERT INTO runs(project,body) VALUES(?1,?2)",
        params![run.project, serde_json::to_string(&run)?],
    )?;
    run.id = tx.last_insert_rowid();
    tx.execute(
        "DELETE FROM runs WHERE pinned=0 AND id<>?1 AND created<unixepoch()-?2*86400",
        params![run.id, s.history_days],
    )?;
    tx.execute("DELETE FROM runs WHERE id<>?1 AND id IN (SELECT id FROM (SELECT id,sum(length(CAST(body AS BLOB))) OVER (ORDER BY id DESC) AS bytes FROM runs WHERE pinned=0) WHERE bytes>?2*1048576)",params![run.id,s.history_mb])?;
    apply(&tx, run)?;
    tx.commit()?;
    Ok(())
}
pub fn pin(db: &Connection, id: i64) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    let run = read(&tx, id)?;
    if let Some(reason) = pin_blocker(&run) {
        anyhow::bail!("cannot pin baseline: {reason}");
    }
    let key = coverage(&run)?;
    {
        let mut stmt =
            tx.prepare("SELECT id,body FROM runs WHERE project=?1 AND pinned=1 AND id<>?2")?;
        let mut rows = stmt.query(params![run.project, id])?;
        let mut replaced = vec![];
        while let Some(row) = rows.next()? {
            let old: Run = serde_json::from_str(&row.get::<_, String>(1)?)?;
            if coverage(&old)? == key {
                replaced.push(row.get::<_, i64>(0)?);
            }
        }
        drop(rows);
        for old in replaced {
            tx.execute("UPDATE runs SET pinned=0 WHERE id=?1", [old])?;
        }
    }
    tx.execute("UPDATE runs SET pinned=1 WHERE id=?1", [id])?;
    tx.commit()?;
    Ok(())
}
pub fn exclusions(db: &Connection, project: &str) -> Result<Value> {
    let mut stmt=db.prepare("SELECT id,tool,rule,path,directory,author,reason,run,created FROM exclusions WHERE project=?1")?;
    Ok(json!(stmt.query_map([project],|r|Ok(json!({
 "id":r.get::<_,i64>(0)?,"tool":r.get::<_,String>(1)?,"rule":r.get::<_,String>(2)?,"path":r.get::<_,String>(3)?,"directory":r.get::<_,bool>(4)?,"author":r.get::<_,String>(5)?,"reason":r.get::<_,String>(6)?,"run":r.get::<_,i64>(7)?,"created":r.get::<_,i64>(8)?
 })))?.collect::<rusqlite::Result<Vec<_>>>()?))
}
pub fn exclude(
    db: &Connection,
    id: i64,
    tool: &str,
    rule: &str,
    path: &str,
    directory: bool,
    origin: (Author, &str),
) -> Result<()> {
    let (author, reason) = origin;
    let run = read(db, id)?;
    ensure!(
        !reason.trim().is_empty()
            && !rule.is_empty()
            && !path.is_empty()
            && Path::new(path)
                .components()
                .all(|v| matches!(v, std::path::Component::Normal(_))),
        "provide a reason, rule and project-relative path"
    );
    ensure!(
        run.reports
            .iter()
            .flat_map(|r| &r.findings)
            .any(|f| f.tool == tool && f.code == rule && matches_path(&f.file, path, directory)),
        "no matching finding"
    );
    db.execute("INSERT INTO exclusions(project,tool,rule,path,directory,author,reason,run) VALUES(?,?,?,?,?,?,?,?)",params![run.project,tool,rule,path,directory,author.as_str(),reason,id])?;
    Ok(())
}
fn matches_path(file: &str, path: &str, dir: bool) -> bool {
    if dir {
        Path::new(file).starts_with(path)
    } else {
        file == path
    }
}
fn excluded(list: &Value, f: &Finding) -> bool {
    list.as_array().unwrap().iter().any(|x| {
        x["rule"] == f.code
            && x["tool"] == f.tool
            && matches_path(&f.file, x["path"].as_str().unwrap(), x["directory"] == true)
    })
}

pub fn has_active(db: &Connection, project: &str, report: &engine::Report) -> Result<bool> {
    let list = exclusions(db, project)?;
    Ok(report.findings.is_empty() || report.findings.iter().any(|f| !excluded(&list, f)))
}
fn apply(db: &Connection, run: &mut Run) -> Result<()> {
    let list = exclusions(db, &run.project)?;
    for f in run.reports.iter_mut().flat_map(|r| &mut r.findings) {
        f.excluded = excluded(&list, f)
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::StepStatus;
    use crate::{engine::Report, plan::Step};
    fn fixture() -> Run {
        let step:Step=serde_json::from_value(json!({"tool":"ruff","executable":"ruff","source":"global","profile":"a","profile_source":"global","preset":"a","settings":{},"directory":"/project"})).unwrap();
        let finding:Finding=serde_json::from_value(json!({"tool":"ruff","file":"dir/a.py","code":"F821","line":1,"column":2,"message":"name","severity":"error"})).unwrap();
        Run {
            id: 0,
            targets: vec![],
            compared_to: None,
            resolved: vec![],
            warning: String::new(),
            project: "/project".into(),
            plan: vec![step],
            reports: vec![Report {
                tool: "ruff".into(),
                status: StepStatus::Findings,
                original: String::new(),
                stderr: String::new(),
                findings: vec![finding],
            }],
        }
    }
    #[test]
    fn pins_survive_other_profiles_scopes_and_rejected_replacements() {
        let d = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(d.path(), Path::new("/project"), &s).unwrap();
        let mut first = fixture();
        let mut other = fixture();
        other.plan[0].profile = "strict".into();
        let mut paths = fixture();
        paths.targets = vec!["a".into(), "b".into()];
        for run in [&mut first, &mut other, &mut paths] {
            record(&db, run, &s).unwrap();
            pin(&db, run.id).unwrap();
        }
        for external in [true, false] {
            let mut bad = fixture();
            bad.plan[0].settings.project_mode = external;
            if !external {
                bad.reports[0].status = StepStatus::Failed;
            }
            record(&db, &mut bad, &s).unwrap();
            assert!(pin(&db, bad.id).is_err());
        }
        let mut replacement = fixture();
        replacement.targets = vec!["b".into(), "a".into()];
        record(&db, &mut replacement, &s).unwrap();
        assert_eq!(replacement.compared_to, Some(paths.id));
        pin(&db, replacement.id).unwrap();
        for base in [&first, &other, &replacement] {
            let mut next = fixture();
            next.plan.clone_from(&base.plan);
            next.targets.clone_from(&base.targets);
            record(
                &db,
                &mut next,
                &Settings {
                    history_mb: 0,
                    ..s.clone()
                },
            )
            .unwrap();
            assert_eq!(next.compared_to, Some(base.id));
            assert!(!next.warning.contains("Pinned"));
            assert!(read(&db, base.id).is_ok());
        }
        assert!(read(&db, paths.id).is_err());
    }
    #[test]
    fn moved_and_excluded_are_not_resolved() {
        let d = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(d.path(), Path::new("/project"), &s).unwrap();
        let mut a = fixture();
        record(&db, &mut a, &s).unwrap();
        pin(&db, a.id).unwrap();
        exclude(
            &db,
            a.id,
            "ruff",
            "F821",
            "dir",
            true,
            (Author::Agent, "legacy"),
        )
        .unwrap();
        let mut b = fixture();
        b.reports[0].findings[0].line = 50;
        record(&db, &mut b, &s).unwrap();
        assert!(b.resolved.is_empty());
        assert_eq!(b.reports[0].findings[0].change.as_str(), "existing");
        assert!(b.reports[0].findings[0].excluded);
        let mut c = fixture();
        c.reports[0].status = StepStatus::Failed;
        c.reports[0].findings.clear();
        record(&db, &mut c, &s).unwrap();
        assert!(c.resolved.is_empty());
        let mut last = fixture();
        last.reports[0].findings.clear();
        record(&db, &mut last, &Settings { history_mb: 0, ..s }).unwrap();
        assert_eq!(last.resolved.len(), 1);
        assert!(read(&db, a.id).is_ok());
        assert!(read(&db, b.id).is_err())
    }

    #[test]
    fn project_settings_prevent_false_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(dir.path(), Path::new("/project"), &s).unwrap();
        let mut a = fixture();
        a.plan[0].settings.project_mode = true;
        record(&db, &mut a, &s).unwrap();
        let mut b = a.clone();
        b.reports[0].findings.clear();
        b.reports[0].status = StepStatus::Passed;
        record(&db, &mut b, &s).unwrap();
        assert_eq!(b.compared_to, None);
        assert!(b.resolved.is_empty());
        assert!(b.warning.contains("external project"));
    }
    #[test]
    fn stop_only_for_active_or_unstructured_diagnostics() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(dir.path(), Path::new("/project"), &s).unwrap();
        let mut a = fixture();
        record(&db, &mut a, &s).unwrap();
        exclude(
            &db,
            a.id,
            "ruff",
            "F821",
            "dir",
            true,
            (Author::Agent, "legacy"),
        )
        .unwrap();
        let r = &mut a.reports[0];
        assert!(!has_active(&db, &a.project, r).unwrap());
        r.findings[0].code = "E501".into();
        assert!(has_active(&db, &a.project, r).unwrap());
        r.findings.clear();
        assert!(has_active(&db, &a.project, r).unwrap());
    }

    #[test]
    fn existing_warnings_survive_incomplete_and_mismatched_runs() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(dir.path(), Path::new("/project"), &s).unwrap();
        let mut a = fixture();
        record(&db, &mut a, &s).unwrap();
        pin(&db, a.id).unwrap();
        for incomplete in [true, false] {
            let mut b = fixture();
            b.warning = "External cache unavailable.".into();
            b.targets.push("other".into());
            if incomplete {
                b.reports[0].status = StepStatus::Failed
            }
            record(&db, &mut b, &s).unwrap();
            assert!(b.warning.contains("External cache"));
            assert!(
                b.warning
                    .contains(if incomplete { "Incomplete" } else { "Pinned" })
            );
        }
    }
}

#[test]
fn history_writer_finishes_before_relocation_copies_its_data() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let current = Settings::default();
    let next = Settings {
        database: root.join("external").display().to_string(),
        ..current.clone()
    };
    let writer = connect_at(root).unwrap();
    std::thread::scope(|scope| {
        let err = scope
            .spawn(|| store::relocate(root, &current, &next))
            .join()
            .unwrap()
            .unwrap_err();
        assert!(err.to_string().contains("location in use"));
    });
    writer
        .execute(
            "INSERT INTO exclusions(project,tool,rule,path) VALUES('p','ruff','F401','a.py')",
            [],
        )
        .unwrap();
    drop(writer);
    store::relocate(root, &current, &next).unwrap();
    let moved = connect_at(root).unwrap();
    assert_eq!(
        moved
            .query_row("SELECT rule FROM exclusions", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "F401"
    );
}
