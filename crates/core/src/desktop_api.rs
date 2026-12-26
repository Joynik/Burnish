use crate::{
    engine, history,
    plan::{self, Request},
    settings::Settings,
};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;
fn saved_result(data: Value) -> Result<Value> {
    let id = data
        .as_i64()
        .or_else(|| data["id"].as_i64())
        .unwrap_or_default();
    let db = history::connection()?;
    let tx = db.unchecked_transaction()?;
    let mut run = history::load(&tx, id, false)?;
    for (step, r) in run.reports.iter_mut().enumerate() {
        if r.status == crate::outcome::StepStatus::Findings && r.findings.is_empty() {
            // The inspector previews text-only diagnostics. Full output has its own action.
            r.original = tx.query_row(
                "SELECT substr(original,1,8192) FROM run_streams WHERE run=? AND step=?",
                rusqlite::params![id, step as i64],
                |row| row.get(0),
            )?;
        }
    }
    drop(tx);
    drop(db);
    desktop_result(
        run,
        serde_json::from_value(data.get("policy").cloned().unwrap_or_else(|| json!({})))?,
    )
}
fn desktop_result(mut run: engine::Run, policy: crate::quality::Policy) -> Result<Value> {
    let summary = policy.evaluate(&run);
    let blocker = history::pin_blocker(&run);
    let previous = history::previous_ms(&*history::connection()?, run.id)?;
    let mut budget = 100;
    let mut counts = vec![];
    for report in &mut run.reports {
        counts.push(report.findings.len());
        if report.status == crate::outcome::StepStatus::Findings && report.findings.is_empty() {
            report.original.truncate(
                report
                    .original
                    .floor_char_boundary(8192.min(report.original.len())),
            );
        } else {
            report.original.clear();
        }
        report.stderr.truncate(
            report
                .stderr
                .floor_char_boundary(2048.min(report.stderr.len())),
        );
        report.findings.truncate(budget);
        budget -= report.findings.len();
    }
    run.resolved.clear();
    run.plan.clear();
    run.targets.clear();
    if let Some(meta) = run.git_scope.as_mut().and_then(Value::as_object_mut) {
        meta.remove("ranges");
    }
    let mut value = serde_json::to_value(&run)?;
    for (i, count) in counts.into_iter().enumerate() {
        value["reports"][i]["count"] = count.into();
    }
    value["pin_blocker"] = json!(blocker);
    value["quality"] = json!(summary);
    value["previous_ms"] = json!(previous);
    value["policy"] = json!(policy);
    Ok(value)
}
pub fn dispatch(op: &str, data: Value) -> Result<Value> {
    let root = engine::home()?;
    if matches!(
        op,
        "check"
            | "explain"
            | "doctor"
            | "plan_doctor"
            | "git_files"
            | "preview_tool"
            | "preview_preset"
    ) && let Some(project) = data["project"].as_str()
    {
        engine::validate_storage(&Path::new(project).canonicalize()?, &root)?;
    }
    // Hold the shared lock across read/modify/write and preview job registration.
    let _location = if matches!(
        op,
        "save" | "git" | "preview_tool" | "reset_project" | "project_data"
    ) {
        std::fs::create_dir_all(&root)?;
        Some(crate::store::location_guard(&root, false)?)
    } else {
        None
    };
    let settings = Settings::load(&root)?;
    match op {
        "local_changes" => Ok(json!(crate::sync::changed(&serde_json::from_value(data)?)?)),
        "git" => {
            let action = data["action"].as_str().unwrap_or_default();
            let expected = data["expected"].as_str().unwrap_or_default();
            if action == "import" {
                let mut s = settings.clone();
                crate::sync::import(&mut s, expected)?;
                s.save_checked(&root, &settings)?;
                Ok(json!(s))
            } else {
                Ok(json!(crate::sync::action(&settings, action, expected)?))
            }
        }
        "jobs" => crate::jobs::list(),
        "cancel" => {
            crate::jobs::cancel(data.as_i64().unwrap_or_default())?;
            Ok(Value::Null)
        }
        "link" => Ok(json!(crate::links::manage(
            data["project"].as_str().map(Path::new),
            data["kind"].as_str().unwrap_or_default(),
            data["install"] == true
        )?)),
        "editor_package" => crate::signed::editor(&root, &data),
        "catalog" => crate::packs::read(&root, data.as_str().unwrap_or_default()),
        "preview_catalog" => crate::packs::preview(
            &root,
            data["tool"].as_str().unwrap_or_default(),
            data["text"].as_str().unwrap_or_default(),
        ),
        "update_catalog" => crate::packs::install(
            &root,
            data["tool"].as_str().unwrap_or_default(),
            data["text"].as_str(),
        ),
        "preview_preset" => engine::preview_preset(serde_json::from_value(data)?),
        "preview_tool" => Ok(json!(crate::custom::preview_output(
            &settings,
            Path::new(data["project"].as_str().unwrap_or_default()),
            serde_json::from_value(data["definition"].clone())?,
            data["target"].as_str().unwrap_or_default()
        )?)),
        "parse" => {
            let parser: crate::parser::Parser = serde_json::from_value(data["parser"].clone())?;
            Ok(json!(parser.parse(
                data["sample"].as_str().unwrap_or_default(),
                "sample",
                Path::new("/")
            )?))
        }
        "locations" => {
            let mut settings = settings;
            if !data.is_null() {
                settings.paths = serde_json::from_value(data)?;
            }
            let mut result = json!({"root":root,"tools":{}});
            for name in crate::adapters::names().chain(["uv", "mise"]) {
                let (path, _) = plan::global_executable(&settings, name);
                if path.is_absolute() && path.is_file() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if path.metadata()?.permissions().mode() & 0o111 == 0 {
                            continue;
                        }
                    }
                    result["tools"][name] = json!(path);
                }
            }
            Ok(result)
        }
        "factory" => Ok(json!(Settings::default())),
        "load" => Ok(json!(settings)),
        "relocate" => {
            let mut next = settings.clone();
            next.database = data
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("choose a directory"))?
                .to_owned();
            crate::store::relocate(&root, &settings, &next)?;
            Ok(json!(next))
        }
        "save" => {
            let (expected, next) = if let Some(previous) = data.get("expected") {
                (
                    serde_json::from_value(previous.clone())?,
                    data["next"].clone(),
                )
            } else {
                (settings, data)
            };
            let s: Settings = serde_json::from_value(next)?;
            anyhow::ensure!(
                s.database == expected.database,
                "use verified database relocation"
            );
            s.save_checked(&root, &expected)?;
            Ok(json!(s))
        }
        "languages" => Ok(json!(plan::languages(Path::new(
            data.as_str().unwrap_or_default()
        )))),
        "clear_cache" => Ok(json!(crate::maintenance::clean(
            &settings.directory(&root, "cache")?,
            0,
            0
        )?)),
        "storage" => {
            let mut rows = vec![];
            for k in ["database", "cache", "temporary", "logs", "backups"] {
                let dir = if matches!(k, "logs" | "backups") {
                    root.join(k)
                } else {
                    settings.directory(&root, k)?
                };
                rows.push(json!([k, dir, crate::maintenance::owned_bytes(&dir, k)]))
            }
            Ok(json!(rows))
        }
        "check" | "explain" | "doctor" | "plan_doctor" => {
            let policy: crate::quality::Policy =
                serde_json::from_value(data.get("policy").cloned().unwrap_or_else(|| json!({})))?;
            let mut req: Request = serde_json::from_value(data)?;
            policy.prepare(&mut req)?;
            if op == "check" {
                desktop_result(
                    engine::execute_from(&req, crate::outcome::Source::Desktop)?,
                    policy,
                )
            } else {
                let project = req.project.canonicalize()?;
                let selection = if req.git.active() {
                    let temp = settings.directory(&root, "temporary")?;
                    engine::storage(&project, &temp)?;
                    engine::scope(&req, &project, &temp, &settings)?.0
                } else {
                    None
                };
                let check_root = selection.as_ref().map_or(project.as_path(), |s| &s.root);
                let mut steps =
                    engine::checked_plan(&req, &settings, check_root, selection.as_ref(), None)?;
                if op == "plan_doctor" {
                    // Diagnostic rows are independent. The execution preflight remains strict.
                    let mut rows = Vec::with_capacity(steps.len());
                    for step in &mut steps {
                        let result = crate::doctor::inspect(
                            std::slice::from_mut(step),
                            &settings,
                            &req.project,
                        );
                        step.restore_project(check_root, &project)?;
                        let mut row = json!(step);
                        row["probe"] = match result {
                            Ok(()) if step.version.is_empty() => "validated",
                            Ok(()) => "ready",
                            Err(e) => {
                                row["probe_error"] = json!(format!("{e:#}"));
                                if !step.executable.is_absolute() || !step.executable.is_file() {
                                    "missing"
                                } else {
                                    "failed"
                                }
                            }
                        }
                        .into();
                        rows.push(row);
                    }
                    return Ok(Value::Array(rows));
                }
                if op == "doctor" {
                    crate::doctor::inspect(&mut steps, &settings, &req.project)?;
                }
                for step in &mut steps {
                    step.restore_project(check_root, &project)?;
                }
                Ok(json!(steps))
            }
        }
        "latest_runs" => history::latest(&*history::connection()?),
        "history_groups" => history::grouped(&*history::connection()?),
        "history" => history::list(&*history::connection()?),
        "original" => {
            let db = history::connection()?;
            let id = data["id"].as_i64().unwrap_or_default();
            let tool = data["tool"].as_str().unwrap_or_default();
            let mut stmt=db.prepare("SELECT s.original||s.stderr FROM run_streams s JOIN runs r ON r.id=s.run WHERE s.run=?1 AND (?2='' OR json_extract(r.body, '$.reports['||s.step||'].tool')=?2) ORDER BY s.step")?;
            let streams = stmt
                .query_map(rusqlite::params![id, tool], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            anyhow::ensure!(!streams.is_empty(), "no matching streams");
            Ok(json!(streams.join("\n")))
        }
        "render" => {
            let id = serde_json::from_value(data["id"].clone())?;
            let options = serde_json::from_value(data["options"].clone())?;
            Ok(json!(crate::output::saved(
                &*history::connection()?,
                id,
                options
            )?))
        }
        "results" => saved_result(data),
        "page" => crate::output::page(
            &*history::connection()?,
            serde_json::from_value(data["id"].clone())?,
            serde_json::from_value(data["options"].clone())?,
        ),
        "inspection" | "open_editor" => {
            let id = serde_json::from_value(data["id"].clone())?;
            let number = serde_json::from_value(data["number"].clone())?;
            let db = history::connection()?;
            if op == "inspection" {
                crate::inspection::inspect(&db, id, number, &settings.language)
            } else {
                crate::inspection::open(
                    &db,
                    id,
                    number,
                    serde_json::from_value(data["editor"].clone())?,
                )?;
                Ok(Value::Null)
            }
        }
        "git_files" => {
            let req: Request = serde_json::from_value(data)?;
            let project = req.project.canonicalize()?;
            let temp = settings.directory(&root, "temporary")?;
            engine::storage(&project, &temp)?;
            let scope = crate::git_scope::select(
                &project,
                &temp,
                &req.git,
                settings.paths.get("git").map(String::as_str),
            )?;
            Ok(json!(scope.files))
        }
        "pin" => {
            history::pin(&*history::connection()?, data.as_i64().unwrap_or_default())?;
            Ok(Value::Null)
        }
        "exclusions" => {
            history::exclusions(&*history::connection()?, data.as_str().unwrap_or_default())
        }
        "revoke" if data.is_i64() => {
            // Legacy callers pass the numeric id directly.
            history::connection()?
                .execute("DELETE FROM exclusions WHERE id=?1", [data.as_i64()])?;
            Ok(Value::Null)
        }
        "set_exclusion_disabled" | "revoke" => {
            let id = serde_json::from_value::<i64>(data["id"].clone())?;
            let project = data["project"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing project"))?;
            let db = history::connection()?;
            let tx = history::writer(&db)?;
            // SQLite can reuse an id between rendering the list and confirming an action.
            let expected = &data["expected"];
            anyhow::ensure!(
                expected["id"] == id
                    && history::exclusions(&tx, project)?
                        .as_array()
                        .is_some_and(|list| list.contains(expected)),
                "exclusion changed, refresh the list"
            );
            if op == "revoke" {
                tx.execute(
                    "DELETE FROM exclusions WHERE project=?1 AND id=?2",
                    rusqlite::params![project, id],
                )?;
            } else {
                let disabled = serde_json::from_value::<bool>(data["disabled"].clone())?;
                tx.execute(
                    "UPDATE exclusions SET disabled=?1 WHERE project=?2 AND id=?3",
                    rusqlite::params![disabled, project, id],
                )?;
            }
            tx.commit()?;
            Ok(Value::Null)
        }
        "project_data" | "reset_project" => crate::maintenance::project_data(
            &root,
            &settings,
            data.as_str().unwrap_or_default(),
            &mut *history::connection()?,
            op == "reset_project",
        ),
        "revoke_agents" => {
            history::connection()?.execute(
                "DELETE FROM exclusions WHERE project=? AND author='Agent'",
                [data.as_str()],
            )?;
            Ok(Value::Null)
        }
        "clear_history" => {
            history::connection()?.execute("DELETE FROM runs WHERE project=?1", [data.as_str()])?;
            Ok(Value::Null)
        }
        "exclude" => {
            let db = history::connection()?;
            let tx = history::writer(&db)?;
            history::exclude(
                &tx,
                data["id"].as_i64().unwrap_or_default(),
                data["tool"].as_str().unwrap_or_default(),
                data["code"].as_str().unwrap_or_default(),
                data["file"].as_str().unwrap_or_default(),
                data["directory"] == true,
                (crate::outcome::Author::User, "Desktop", None),
            )?;
            tx.commit()?;
            Ok(Value::Null)
        }
        _ => anyhow::bail!("unknown operation"),
    }
}
