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
fn dispatch(op: &str, data: Value) -> Result<Value> {
    let root = engine::home()?;
    let settings = Settings::load(&root)?;
    match op {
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
        "catalog" => my_project::packs::read(&root, data.as_str().unwrap_or_default()),
        "update_catalog" => my_project::packs::install(
            &root,
            data["tool"].as_str().unwrap_or_default(),
            data["text"].as_str(),
        ),
        "parse" => {
            let parser: my_project::parser::Parser =
                serde_json::from_value(data["parser"].clone())?;
            Ok(json!(parser.parse(
                data["sample"].as_str().unwrap_or_default(),
                "sample",
                Path::new("/")
            )?))
        }
        "factory" => Ok(json!(Settings::default())),
        "load" => Ok(json!(settings)),
        "save" => {
            let s: Settings = serde_json::from_value(data)?;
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
                rows.push(json!([k, dir, my_project::maintenance::bytes(&dir)]))
            }
            Ok(json!(rows))
        }
        "check" | "explain" | "doctor" => {
            let req: Request = serde_json::from_value(data)?;
            if op == "check" {
                Ok(json!(engine::execute_from(&req, "Desktop")?))
            } else {
                let mut steps = plan::build(&req, &settings)?;
                if op == "doctor" {
                    my_project::doctor::inspect(&mut steps, &settings, &req.project)?;
                }
                Ok(json!(steps))
            }
        }
        "history" => history::list(&history::connection()?),
        "results" => Ok(json!(history::read(
            &history::connection()?,
            data.as_i64().unwrap_or_default()
        )?)),
        "pin" => {
            history::pin(&history::connection()?, data.as_i64().unwrap_or_default())?;
            Ok(Value::Null)
        }
        "exclusions" => {
            history::exclusions(&history::connection()?, data.as_str().unwrap_or_default())
        }
        "revoke" => {
            history::connection()?
                .execute("DELETE FROM exclusions WHERE id=?1", [data.as_i64()])?;
            Ok(Value::Null)
        }
        "clear_history" => {
            history::connection()?.execute("DELETE FROM runs WHERE project=?1", [data.as_str()])?;
            Ok(Value::Null)
        }
        "exclude" => {
            let db = history::connection()?;
            let tx = db.unchecked_transaction()?;
            history::exclude(
                &tx,
                data["id"].as_i64().unwrap_or_default(),
                data["tool"].as_str().unwrap_or_default(),
                data["code"].as_str().unwrap_or_default(),
                data["file"].as_str().unwrap_or_default(),
                data["directory"] == true,
                "Desktop",
            )?;
            tx.execute(
                "UPDATE exclusions SET author='User' WHERE id=last_insert_rowid()",
                [],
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
