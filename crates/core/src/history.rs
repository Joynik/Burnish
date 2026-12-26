use crate::outcome::Author;
use crate::{
    engine::{self, Run},
    settings::Settings,
    store,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;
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
pub fn previous_ms(db: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT json_extract(p.body,'$.timings.total_ms') FROM runs r JOIN runs p ON r.project=p.project AND r.coverage=p.coverage WHERE r.id=? AND p.id<r.id AND json_extract(p.body,'$.timings.total_ms') IS NOT NULL ORDER BY p.id DESC LIMIT 1",[id],|r|r.get(0)).optional()?)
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
/// Keep CLI history stable. The desktop only needs summaries and per-page
/// severity totals, never the original output or the full diagnostic pages.
pub(crate) fn grouped(db: &Connection) -> Result<Value> {
    summaries(db, false)
}

/// The newest run of each project, including folders outside the history window.
pub(crate) fn latest(db: &Connection) -> Result<Value> {
    summaries(db, true)
}

fn summaries(db: &Connection, latest: bool) -> Result<Value> {
    let scope = if latest {
        "WHERE r.id IN (SELECT MAX(id) FROM runs GROUP BY project) ORDER BY r.id DESC"
    } else {
        "ORDER BY r.id DESC LIMIT 100"
    };
    let mut stmt = db.prepare(&format!(
        "SELECT r.id,r.project,r.created,r.pinned,json_extract(r.body,'$.timings.total_ms'),
                json_extract(r.body,'$.level'),json_extract(r.body,'$.profile'),json_extract(r.body,'$.tool'),
                k.body, COALESCE(json_extract(r.body,'$.incomplete'),
                    json_array_length(r.body,'$.reports') !=
                        (SELECT json_array_length(body) FROM run_plans WHERE run=r.id)
                    OR EXISTS(SELECT 1 FROM json_each(r.body,'$.reports') AS step
                              WHERE json_extract(step.value,'$.status') NOT IN ('passed','findings'))),
                (SELECT json_group_array(json_extract(value,'$.tool')) FROM json_each(r.body,'$.reports'))
         FROM runs r LEFT JOIN run_ranks k ON r.id=k.run {scope}"))?;
    let mut groups = Vec::<Value>::new();
    let mut indices = std::collections::HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let project: String = row.get(1)?;
        let index = *indices.entry(project.clone()).or_insert_with(|| {
            let index = groups.len();
            groups.push(json!({"project":project,"runs":[]}));
            index
        });
        let counts = if let Some(body) = row.get::<_, Option<String>>(8)? {
            let steps: Vec<Vec<[u64; 4]>> = serde_json::from_str(&body)?;
            let mut totals = [0u64; 4];
            for page in steps.into_iter().flatten() {
                for (total, count) in totals.iter_mut().zip(page) {
                    *total += count;
                }
            }
            Some(totals)
        } else {
            None
        };
        groups[index]["runs"].as_array_mut().context("missing history group")?.push(json!({
            "id":row.get::<_,i64>(0)?, "created":row.get::<_,i64>(2)?, "pinned":row.get::<_,bool>(3)?,
            "ms":row.get::<_,Option<i64>>(4)?, "level":row.get::<_,Option<String>>(5)?,
            "profile":row.get::<_,Option<String>>(6)?, "tool":row.get::<_,Option<String>>(7)?,
            "tools":serde_json::from_str::<Vec<String>>(&row.get::<_,String>(10)?)?,
            "counts":counts,"incomplete":row.get::<_,bool>(9)?
        }));
    }
    Ok(Value::Array(groups))
}

pub fn read(db: &Connection, id: i64) -> Result<Run> {
    load(db, id, true)
}
pub fn load(db: &Connection, id: i64, original: bool) -> Result<Run> {
    let mut run = crate::run_store::read(db, id, original)?;
    crate::exclusions::apply(db, &mut run, false)?;
    Ok(run)
}
pub(crate) fn complete(r: &Run) -> bool {
    r.plan.len() == r.reports.len()
        && r.reports
            .iter()
            .all(|r| matches!(r.status.as_str(), "findings" | "passed"))
}
pub fn pin_blocker(run: &Run) -> Option<&'static str> {
    if !crate::quality::structured(run) {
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
pub(crate) fn coverage(run: &Run) -> Result<Value> {
    let mut plan = serde_json::to_value(&run.plan)?;
    for step in plan.as_array_mut().context("invalid plan")? {
        if let Some(map) = step.as_object_mut() {
            // Old coverage keys omitted the disabled threshold.
            if let Some(settings) = map.get_mut("settings").and_then(Value::as_object_mut)
                && settings.get("errors_only") == Some(&Value::Bool(false))
            {
                settings.remove("errors_only");
            }
            map.remove("coverage");
            map.remove("source_hashes");
            map.remove("candidates");
            map.remove("rule_sources");
        }
    }
    let targets = run
        .targets
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    let mut key = if let Some(git) = &run.git_scope {
        json!([targets, plan, git])
    } else {
        json!([targets, plan])
    };
    // SQLite compares serialized keys. Preserve the original sorted map order
    // when GPUI enables serde_json's preserve_order in a workspace build.
    key.sort_all_objects();
    Ok(key)
}
pub fn writer(db: &Connection) -> Result<rusqlite::Transaction<'_>> {
    Ok(rusqlite::Transaction::new_unchecked(
        db,
        rusqlite::TransactionBehavior::Immediate,
    )?)
}
pub fn record(db: &Connection, run: &mut Run, s: &Settings) -> Result<()> {
    record_with(db, run, s, &Default::default(), None)
}
pub fn record_with(
    db: &Connection,
    run: &mut Run,
    s: &Settings,
    comparison: &crate::snapshots::Comparison,
    reference: Option<Run>,
) -> Result<()> {
    let tx = writer(db)?;
    if let Some(mut before) = reference {
        if crate::quality::structured(run) {
            tx.execute(
                "INSERT INTO runs(project,body) VALUES(?1,?2)",
                params![run.project, "{}"],
            )?;
            before.id = tx.last_insert_rowid();
            crate::run_store::write(&tx, &before)?;
            crate::fingerprint::compare(run, before);
        } else {
            run.warning.push_str(" Incomplete run");
        }
    } else if crate::quality::structured(run)
        && let Some(before) = comparison.previous(&tx, run)?
    {
        crate::fingerprint::compare(run, before);
    } else if pin_blocker(run) == Some("external") {
        run.warning
            .push_str(" Comparison unavailable for external project settings.");
    } else if crate::quality::structured(run) {
        let key = coverage(run)?.to_string();
        let found=tx.query_row("SELECT id,pinned FROM runs WHERE project=? AND coverage=? ORDER BY pinned DESC,id DESC LIMIT 1",params![run.project,key],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?))).optional()?;
        if let Some((id, _)) = found {
            let prev = crate::run_store::baseline(&tx, id)?;
            if pin_blocker(&prev).is_none() {
                crate::fingerprint::compare(run, prev);
            } else {
                run.warning.push_str(" Incomplete baseline.");
            }
        }
        if !matches!(found, Some((_, true)))
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs WHERE project=? AND pinned=1)",
                [&run.project],
                |r| r.get::<_, bool>(0),
            )?
        {
            run.warning.push_str(" Pinned run has different coverage")
        }
    } else {
        run.warning.push_str(" Incomplete run")
    }
    run.warning = run.warning.trim().to_string();
    tx.execute(
        "INSERT INTO runs(project,body) VALUES(?1,?2)",
        params![run.project, "{}"],
    )?;
    run.id = tx.last_insert_rowid();
    crate::run_store::write(&tx, run)?;
    if complete(run) {
        comparison.save(&tx, run)?;
    }
    tx.execute(
        "DELETE FROM runs WHERE pinned=0 AND id NOT IN (SELECT run FROM snapshots WHERE expires>unixepoch()) AND id<>?1 AND created<unixepoch()-?2*86400",
        params![run.id, s.history_days],
    )?;
    tx.execute("DELETE FROM runs WHERE id<>?1 AND id IN (SELECT id FROM (SELECT id,sum(bytes) OVER (ORDER BY id DESC) AS bytes FROM runs WHERE pinned=0 AND id NOT IN (SELECT run FROM snapshots WHERE expires>unixepoch())) WHERE bytes>?2*1048576)",params![run.id,s.history_mb])?;
    crate::exclusions::apply(&tx, run, true)?;
    tx.commit()?;
    Ok(())
}
pub fn pin(db: &Connection, id: i64) -> Result<()> {
    let tx = writer(db)?;
    let run = crate::run_store::baseline(&tx, id)?;
    if let Some(reason) = pin_blocker(&run) {
        anyhow::bail!("cannot pin baseline: {reason}");
    }
    tx.execute(
        "UPDATE runs SET pinned=0 WHERE project=? AND coverage=? AND pinned=1",
        params![run.project, coverage(&run)?.to_string()],
    )?;
    tx.execute("UPDATE runs SET pinned=1 WHERE id=?1", [id])?;
    tx.commit()?;
    Ok(())
}
pub fn exclusions(db: &Connection, project: &str) -> Result<Value> {
    let mut stmt=db.prepare("SELECT id,tool,rule,path,directory,author,reason,run,created,hits,last_used,disabled,expires,misses,unixepoch() FROM exclusions WHERE project=?1")?;
    let rows=stmt.query_map([project],|r|{
        let path=r.get::<_,String>(3)?;
        let disabled=r.get::<_,bool>(11)?;
        let expires=r.get::<_,Option<i64>>(12)?;
        let now=r.get::<_,i64>(14)?;
        let state=if disabled {"disabled"} else if expires.is_some_and(|v|v<=now) {"expired"}
            else if Path::new(project).is_dir() && matches!(Path::new(project).join(&path).try_exists(),Ok(false)) {"orphaned"}
            else if r.get::<_,i64>(13)? >=3 {"unused"} else {"active"};
        Ok(json!({
            "id":r.get::<_,i64>(0)?,"tool":r.get::<_,String>(1)?,"rule":r.get::<_,String>(2)?,
            "path":path,"directory":r.get::<_,bool>(4)?,"author":r.get::<_,String>(5)?,
            "reason":r.get::<_,String>(6)?,"run":r.get::<_,i64>(7)?,"created":r.get::<_,i64>(8)?,
            "hits":r.get::<_,i64>(9)?,"last_used":r.get::<_,Option<i64>>(10)?,"expires":expires,"state":state
        }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}
pub fn exclude(
    db: &Connection,
    id: i64,
    tool: &str,
    rule: &str,
    path: &str,
    directory: bool,
    origin: (Author, &str, Option<u32>),
) -> Result<()> {
    let (author, reason, days) = origin;
    ensure!(days.is_none_or(|n| n > 0 && n <= 36500), "invalid expiry");
    let run = load(db, id, false)?;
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
    db.execute("INSERT INTO exclusions(project,tool,rule,path,directory,author,reason,run,expires,coverage) VALUES(?,?,?,?,?,?,?,?,unixepoch()+?*86400,?)",params![run.project,tool,rule,path,directory,author.as_str(),reason,id,days,coverage(&run)?.to_string()])?;
    Ok(())
}
fn matches_path(file: &str, path: &str, dir: bool) -> bool {
    if dir {
        Path::new(file).starts_with(path)
    } else {
        file == path
    }
}
pub use crate::exclusions::has_active;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::StepStatus;
    use crate::{diagnostics::Finding, engine::Report, plan::Step};
    fn fixture() -> Run {
        let step:Step=serde_json::from_value(json!({"tool":"ruff","executable":"ruff","source":"global","profile":"a","profile_source":"global","preset":"a","settings":{},"directory":"/project"})).unwrap();
        let finding:Finding=serde_json::from_value(json!({"tool":"ruff","file":"dir/a.py","code":"F821","line":1,"column":2,"message":"name","severity":"error"})).unwrap();
        Run {
            snapshot: None,
            timings: None,
            git_scope: None,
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
    fn strict_gate_detects_escalation_from_warning_to_error() {
        let mut before = fixture();
        before.id = 1;
        before.reports[0].findings[0].severity = crate::outcome::Severity::Warning;
        let mut now = fixture();
        crate::fingerprint::compare(&mut now, before);
        let q = crate::quality::Policy {
            gate: Some("strict".into()),
            ..Default::default()
        }
        .evaluate(&now);
        assert_eq!(q.new_errors, 1);
        assert_eq!(q.code, Some(1));
    }
    #[test]
    fn text_only_findings_cannot_be_reused_as_a_clean_baseline() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Settings::default();
        let db = store::open(tmp.path(), Path::new("/project"), &s).unwrap();
        let mut text = fixture();
        text.reports[0].findings.clear();
        text.reports[0].original = "warning".into();
        record(&db, &mut text, &s).unwrap();
        assert!(pin(&db, text.id).is_err());
        let mut clean = fixture();
        clean.reports[0].status = StepStatus::Passed;
        clean.reports[0].findings.clear();
        db.execute(
            "UPDATE runs SET coverage=? WHERE id=?",
            params![coverage(&text).unwrap().to_string(), text.id],
        )
        .unwrap();
        let explicit = crate::snapshots::Comparison {
            compare: Some(text.id.to_string()),
            ..Default::default()
        };
        assert!(explicit.previous(&db, &clean).is_err());
        record(&db, &mut clean, &s).unwrap();
        assert_eq!(clean.compared_to, None);
        assert!(clean.resolved.is_empty());
    }
    #[test]
    fn newest_run_per_folder_survives_the_recent_history_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let db = store::open(tmp.path(), Path::new("/project"), &Settings::default()).unwrap();
        let mut run = fixture();
        run.project = "/other/demo".into();
        record(&db, &mut run, &Settings::default()).unwrap();
        db.execute_batch("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<101)
            INSERT INTO runs(project,created,body) SELECT '/dev/demo',x,body FROM runs,n WHERE id=1").unwrap();
        let recent = latest(&db).unwrap();
        assert_eq!(recent[0]["runs"][0]["id"], 102);
        assert_eq!(recent[0]["runs"].as_array().unwrap().len(), 1);
        assert_eq!(recent[1]["project"], "/other/demo");
        assert_eq!(recent[1]["runs"][0]["tools"][0], run.reports[0].tool);
    }
    #[test]
    fn desktop_history_marks_a_stopped_plan_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        let db = store::open(tmp.path(), Path::new("/project"), &Settings::default()).unwrap();
        let mut run = fixture();
        run.plan.push(run.plan[0].clone());
        record(&db, &mut run, &Settings::default()).unwrap();
        assert_eq!(grouped(&db).unwrap()[0]["runs"][0]["incomplete"], true);
    }
    #[test]
    fn desktop_history_groups_by_path_and_preserves_legacy_rows() {
        let tmp = tempfile::tempdir().unwrap();
        let db = store::open(tmp.path(), Path::new("/project"), &Settings::default()).unwrap();
        for path in ["/a/demo", "/b/demo", "/a/demo"] {
            let mut r = fixture();
            r.project = path.to_owned();
            record(&db, &mut r, &Settings::default()).unwrap();
        }
        db.execute("DELETE FROM run_ranks WHERE run=1", []).unwrap();
        pin(&db, 3).unwrap();
        let g = grouped(&db).unwrap();
        assert_eq!(g[0]["project"], "/a/demo");
        assert_eq!(g[1]["project"], "/b/demo");
        assert_eq!(g[0]["runs"][0]["id"], 3);
        assert_eq!(g[0]["runs"][0]["pinned"], true);
        assert_eq!(g[0]["runs"][0]["counts"], json!([1, 0, 0, 0]));
        assert_eq!(g[0]["runs"][1]["id"], 1);
        assert!(g[0]["runs"][1]["level"].is_null());
        assert!(g[0]["runs"][1]["counts"].is_null());
        assert_eq!(list(&db).unwrap()[0].as_array().unwrap().len(), 4);
    }
    #[test]
    fn changing_source_hashes_keeps_the_stored_comparison_key() {
        let mut run = fixture();
        let key = coverage(&run).unwrap().to_string();
        run.plan[0]
            .source_hashes
            .insert("dir/a.py".into(), "new".into());
        assert_eq!(coverage(&run).unwrap().to_string(), key);
    }
    #[test]
    fn usage_tracks_only_real_checks_and_inactivity_requires_comparable_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let db = store::open(tmp.path(), Path::new("/project"), &Settings::default()).unwrap();
        let mut first = fixture();
        let settings = Settings::default();
        record(&db, &mut first, &settings).unwrap();
        exclude(
            &db,
            first.id,
            "ruff",
            "F821",
            "dir",
            true,
            (Author::Agent, "test", Some(7)),
        )
        .unwrap();
        let state = || exclusions(&db, &first.project).unwrap()[0].clone();
        let mut next = fixture();
        record(&db, &mut next, &settings).unwrap();
        assert!(next.reports[0].findings[0].excluded);
        read(&db, next.id).unwrap();
        assert_eq!(state()["hits"], 1);
        assert!(state()["last_used"].is_number());
        for i in 0..5 {
            let mut empty = fixture();
            empty.reports[0].findings.clear();
            empty.reports[0].status = if i == 0 {
                StepStatus::Failed
            } else {
                StepStatus::Passed
            };
            if i == 1 {
                empty.targets.push("unrelated".into());
            }
            record(&db, &mut empty, &settings).unwrap();
            assert_eq!(state()["state"], if i == 4 { "unused" } else { "active" });
        }
        db.execute("UPDATE exclusions SET disabled=1", []).unwrap();
        assert_eq!(state()["state"], "disabled");
        assert!(!read(&db, next.id).unwrap().reports[0].findings[0].excluded);
        db.execute(
            "UPDATE exclusions SET disabled=0, expires=unixepoch()-1",
            [],
        )
        .unwrap();
        assert_eq!(state()["state"], "expired");
        assert!(!read(&db, next.id).unwrap().reports[0].findings[0].excluded);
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
            (Author::Agent, "legacy", None),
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
        last.reports[0].status = StepStatus::Passed;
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
            (Author::Agent, "legacy", None),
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
