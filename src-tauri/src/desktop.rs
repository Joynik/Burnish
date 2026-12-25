use my_project::desktop_api::dispatch;
#[cfg(test)]
use my_project::engine;
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::path::PathBuf;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn pick(app: tauri::AppHandle) -> Option<PathBuf> {
    app.dialog().file().blocking_pick_folder()?.into_path().ok()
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
