use anyhow::Result;
use my_project::{
    engine,
    plan::{self, Request},
    settings::Settings,
    store,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn pick(app: tauri::AppHandle) -> Option<PathBuf> {
    app.dialog().file().blocking_pick_folder()?.into_path().ok()
}
fn usage(p: &Path) -> u64 {
    let Ok(m) = p.symlink_metadata() else {
        return 0;
    };
    if m.is_symlink() {
        0
    } else if m.is_dir() {
        p.read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| usage(&e.path()))
            .sum()
    } else {
        m.len()
    }
}
fn dispatch(op: &str, data: Value) -> Result<Value> {
    let root = engine::home()?;
    let settings = Settings::load(&root)?;
    match op {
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
        "load" => Ok(json!(settings)),
        "save" => {
            let s: Settings = serde_json::from_value(data)?;
            s.save(&root)?;
            Ok(json!(s))
        }
        "languages" => Ok(json!(plan::languages(Path::new(
            data.as_str().unwrap_or_default()
        )))),
        "storage" => {
            let mut rows = vec![];
            for k in ["database", "cache", "temporary", "logs", "backups"] {
                let dir = if matches!(k, "logs" | "backups") {
                    root.join(k)
                } else {
                    settings.directory(&root, k)?
                };
                rows.push(json!([k, dir, usage(&dir)]))
            }
            Ok(json!(rows))
        }
        "check" | "explain" => {
            let req: Request = serde_json::from_value(data)?;
            if op == "check" {
                Ok(json!(engine::execute(&req)?))
            } else {
                Ok(json!(plan::build(&req, &settings)?))
            }
        }
        "history" => {
            let db = store::open(&root, Path::new("/__burnish_unused__"), &settings)?;
            let mut stmt = db
                .prepare("SELECT id,project,created,pinned FROM runs ORDER BY id DESC LIMIT 100")?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(json!([
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, bool>(3)?
                    ]))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!(rows))
        }
        "results" => {
            let db = store::open(&root, Path::new("/__burnish_unused__"), &settings)?;
            let body: String =
                db.query_row("SELECT body FROM runs WHERE id=?1", [data.as_i64()], |r| {
                    r.get(0)
                })?;
            let mut value: Value = serde_json::from_str(&body)?;
            value["id"] = data;
            Ok(value)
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
