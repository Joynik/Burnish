use anyhow::Result;
use my_project::{
    engine, history,
    plan::{self, Request},
    settings::Settings,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn pick(app: tauri::AppHandle) -> Option<PathBuf> {
    app.dialog().file().blocking_pick_folder()?.into_path().ok()
}
fn desktop_result(mut run: engine::Run, policy: my_project::quality::Policy) -> Result<Value> {
    let summary = policy.evaluate(&run);
    let blocker = history::pin_blocker(&run);
    let previous = history::previous_ms(&*history::connection()?, run.id)?;
    let mut budget = 100;
    let mut counts = vec![];
    for report in &mut run.reports {
        counts.push(report.findings.len());
        if report.status == my_project::outcome::StepStatus::Findings && report.findings.is_empty()
        {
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
fn dispatch(op: &str, data: Value) -> Result<Value> {
    let root = engine::home()?;
    // Hold the shared lock across read/modify/write and preview job registration.
    let _location = if matches!(
        op,
        "save" | "git" | "preview_tool" | "reset_project" | "project_data"
    ) {
        std::fs::create_dir_all(&root)?;
        Some(my_project::store::location_guard(&root, false)?)
    } else {
        None
    };
    let settings = Settings::load(&root)?;
    match op {
        "local_changes" => Ok(json!(my_project::sync::changed(&serde_json::from_value(
            data
        )?)?)),
        "git" => {
            let action = data["action"].as_str().unwrap_or_default();
            let expected = data["expected"].as_str().unwrap_or_default();
            if action == "import" {
                let mut s = settings;
                my_project::sync::import(&mut s, expected)?;
                s.save(&root)?;
                Ok(json!(s))
            } else {
                Ok(json!(my_project::sync::action(
                    &settings, action, expected
                )?))
            }
        }
        "jobs" => my_project::jobs::list(),
        "cancel" => {
            my_project::jobs::cancel(data.as_i64().unwrap_or_default())?;
            Ok(Value::Null)
        }
        "link" => Ok(json!(my_project::links::manage(
            data["project"].as_str().map(Path::new),
            data["kind"].as_str().unwrap_or_default(),
            data["install"] == true
        )?)),
        "editor_package" => my_project::signed::editor(&root, &data),
        "catalog" => my_project::packs::read(&root, data.as_str().unwrap_or_default()),
        "preview_catalog" => my_project::packs::preview(
            &root,
            data["tool"].as_str().unwrap_or_default(),
            data["text"].as_str().unwrap_or_default(),
        ),
        "update_catalog" => my_project::packs::install(
            &root,
            data["tool"].as_str().unwrap_or_default(),
            data["text"].as_str(),
        ),
        "preview_preset" => engine::preview_preset(serde_json::from_value(data)?),
        "preview_tool" => Ok(json!(my_project::custom::preview(
            &settings,
            Path::new(data["project"].as_str().unwrap_or_default()),
            serde_json::from_value(data["definition"].clone())?,
            data["target"].as_str().unwrap_or_default()
        )?)),
        "parse" => {
            let parser: my_project::parser::Parser =
                serde_json::from_value(data["parser"].clone())?;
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
            for name in my_project::adapters::names().chain(["uv", "mise"]) {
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
            my_project::store::relocate(&root, &settings, &next)?;
            Ok(json!(next))
        }
        "save" => {
            let s: Settings = serde_json::from_value(data)?;
            anyhow::ensure!(
                s.database == settings.database,
                "use verified database relocation"
            );
            s.save(&root)?;
            Ok(json!(s))
        }
        "languages" => Ok(json!(plan::languages(Path::new(
            data.as_str().unwrap_or_default()
        )))),
        "clear_cache" => Ok(json!(my_project::maintenance::clean(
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
                rows.push(json!([
                    k,
                    dir,
                    my_project::maintenance::owned_bytes(&dir, k)
                ]))
            }
            Ok(json!(rows))
        }
        "check" | "explain" | "doctor" => {
            let policy: my_project::quality::Policy =
                serde_json::from_value(data.get("policy").cloned().unwrap_or_else(|| json!({})))?;
            let mut req: Request = serde_json::from_value(data)?;
            if op == "check" {
                policy.prepare(&mut req)?;
                desktop_result(
                    engine::execute_from(&req, my_project::outcome::Source::Desktop)?,
                    policy,
                )
            } else {
                let mut steps = plan::build(&req, &settings)?;
                if op == "doctor" {
                    my_project::doctor::inspect(&mut steps, &settings, &req.project)?;
                }
                Ok(json!(steps))
            }
        }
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
            Ok(json!(my_project::output::saved(
                &*history::connection()?,
                id,
                options
            )?))
        }
        "results" => desktop_result(
            history::load(
                &*history::connection()?,
                data.as_i64()
                    .or_else(|| data["id"].as_i64())
                    .unwrap_or_default(),
                false,
            )?,
            serde_json::from_value(data.get("policy").cloned().unwrap_or_else(|| json!({})))?,
        ),
        "page" => my_project::output::page(
            &*history::connection()?,
            serde_json::from_value(data["id"].clone())?,
            serde_json::from_value(data["options"].clone())?,
        ),
        "inspection" | "open_editor" => {
            let id = serde_json::from_value(data["id"].clone())?;
            let number = serde_json::from_value(data["number"].clone())?;
            let db = history::connection()?;
            if op == "inspection" {
                my_project::inspection::inspect(&db, id, number, &settings.language)
            } else {
                my_project::inspection::open(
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
            let scope = my_project::git_scope::select(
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
        "set_exclusion_disabled" => {
            let id = serde_json::from_value::<i64>(data["id"].clone())?;
            let disabled = serde_json::from_value::<bool>(data["disabled"].clone())?;
            let project = data["project"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing project"))?;
            anyhow::ensure!(
                history::connection()?.execute(
                    "UPDATE exclusions SET disabled=?1 WHERE project=?2 AND id=?3",
                    rusqlite::params![disabled, project, id]
                )? == 1,
                "unknown exclusion"
            );
            Ok(Value::Null)
        }
        "revoke" => {
            history::connection()?
                .execute("DELETE FROM exclusions WHERE id=?1", [data.as_i64()])?;
            Ok(Value::Null)
        }
        "project_data" | "reset_project" => my_project::maintenance::project_data(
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
                (my_project::outcome::Author::User, "Desktop", None),
            )?;
            tx.commit()?;
            Ok(Value::Null)
        }
        _ => anyhow::bail!("unknown operation"),
    }
}
#[tauri::command]
async fn api(op: String, data: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || dispatch(&op, data))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![api, pick])
        .run(tauri::generate_context!())
        .expect("Burnish desktop failed");
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::{fs, process::Command};
    #[test]
    fn desktop_dispatch_round_trip() {
        // Run on a fresh home without mutating environment variables in the test process.
        if std::env::var_os("BURNISH_DESKTOP_FIXTURE").is_none() {
            let dir = tempfile::tempdir().unwrap();
            let out = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::desktop_dispatch_round_trip",
                    "--nocapture",
                ])
                .env("BURNISH_DESKTOP_FIXTURE", "1")
                .env("BURNISH_HOME", dir.path().join("state"))
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            assert!(dir.path().join("state/settings.toml").is_file());
            return;
        }
        let tmp = std::env::current_dir().unwrap();
        assert!(tmp.starts_with(std::env::temp_dir().canonicalize().unwrap()));
        assert_eq!(
            engine::home()
                .unwrap()
                .parent()
                .unwrap()
                .canonicalize()
                .unwrap(),
            tmp
        );
        let project = tmp.join("fixture");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("a.py"), "print(missing)\n").unwrap();
        let mut s = dispatch("load", Value::Null).unwrap();
        s["paths"]["ruff"] = json!("/bin/echo");
        s["paths"]["ty"] = json!(tmp.join("missing"));
        dispatch("save", s.clone()).unwrap();
        let locations = dispatch("locations", Value::Null).unwrap();
        assert_eq!(locations["tools"]["ruff"], "/bin/echo");
        assert!(locations["tools"]["ty"].is_null());
        s["paths"] = json!({});
        s["language"] = json!("ru");
        s["projects"][project.display().to_string()] = json!({"languages":["python"]});
        dispatch("save", s).unwrap();
        assert_eq!(dispatch("load", Value::Null).unwrap()["language"], "ru");
        assert_eq!(dispatch("factory", Value::Null).unwrap()["language"], "en");
        let req = json!({"project":project,"level":"light","path":[],"no_doctor":false,"profile":null,"lang":null});
        let plan = dispatch("explain", req.clone()).unwrap();
        assert_eq!(plan[0]["preset"], "ruff-light");
        let draft = json!({"project":project,"target":"a.py","definition":{"executable":"/bin/echo","args":["{target}"],"parser":{"format":"text"},"trusted":true}});
        let preview = dispatch("preview_tool", draft.clone()).unwrap();
        assert_eq!(preview["status"], "passed");
        assert!(preview["original"].as_str().unwrap().contains("a.py"));
        let mut blocked = draft;
        blocked["definition"]["trusted"] = false.into();
        assert!(dispatch("preview_tool", blocked).is_err());
        assert_eq!(dispatch("history", Value::Null).unwrap(), json!([]));
        let settings = dispatch("load", Value::Null).unwrap();
        let mut candidate = settings["presets"]["ruff-light"].clone();
        candidate["ignore"] = json!(["F821"]);
        let config = fs::read(engine::home().unwrap().join("settings.toml")).unwrap();
        let impact = dispatch(
            "preview_preset",
            json!({"project":project,"name":"ruff-light","candidate":candidate,"execute":true}),
        )
        .unwrap();
        assert_eq!(impact["removed"], json!(["F821"]));
        assert_eq!(impact["quality"]["resolved"], 1);
        assert_eq!(impact["before"], 1);
        assert_eq!(impact["after"], 0);
        assert_eq!(dispatch("history", Value::Null).unwrap(), json!([]));
        assert_eq!(dispatch("jobs", Value::Null).unwrap(), json!([]));
        assert_eq!(
            fs::read(engine::home().unwrap().join("settings.toml")).unwrap(),
            config
        );
        let result = dispatch("check", req).unwrap();
        let id = result["id"].clone();
        assert_eq!(result["reports"][0]["original"], "");
        let page = dispatch(
            "page",
            json!({"id":id,"options":{"format":"json","sort":"file","search":"missing"}}),
        )
        .unwrap();
        assert_eq!(page["items"][0]["number"], 1);
        assert_eq!(page["levels"]["error"], 1);
        let detail = dispatch("inspection", json!({"id":id,"number":1})).unwrap();
        assert_eq!(detail["context"][0][1], "print(missing)");
        assert_eq!(detail["rule"]["language"], "ru");
        let original = dispatch("original", json!({"id":id,"tool":"ruff"})).unwrap();
        assert!(original.as_str().unwrap().contains("F821"));
        let preview = dispatch("render", json!({"id":id,"options":{"format":"json"}})).unwrap();
        let output: Value = serde_json::from_str(preview["stdout"].as_str().unwrap()).unwrap();
        assert_eq!(output["status"], 1);
        assert_eq!(output["steps"][0]["tool"], "ruff");
        assert_eq!(output["findings"][0]["code"], "F821");
        let compact = dispatch(
            "render",
            json!({"id":id,"options":{"format":"compact","limit":0}}),
        )
        .unwrap();
        assert_eq!(compact["remaining"], 1);
        assert!(compact["stdout"].as_str().unwrap().contains("returned=0"));
        let mut finding = result["reports"][0]["findings"][0].clone();
        assert_eq!(finding["code"], "F821");
        finding["id"] = id.clone();
        dispatch("exclude", finding).unwrap();
        let exclusions = dispatch("exclusions", json!(project)).unwrap();
        assert_eq!(exclusions[0]["author"], "User");
        assert_eq!(
            dispatch("results", id.clone()).unwrap()["reports"][0]["findings"][0]["excluded"],
            true
        );
        dispatch("revoke", exclusions[0]["id"].clone()).unwrap();
        dispatch("pin", id).unwrap();
        assert_eq!(dispatch("history", Value::Null).unwrap()[0][3], true);
        dispatch("clear_history", json!(project)).unwrap();
        assert_eq!(dispatch("history", Value::Null).unwrap(), json!([]));
        assert_eq!(dispatch("jobs", Value::Null).unwrap(), json!([]));
        assert_eq!(fs::read_dir(project).unwrap().count(), 1);
    }
}
