#![cfg(target_os = "macos")]
use burnish::{desktop_api::dispatch, engine};
use serde_json::{Value, json};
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

#[test]
fn stale_exclusion_actions_preserve_the_replacement() {
    if std::env::var_os("BURNISH_STALE_FIXTURE").is_none() {
        let t = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "stale_exclusion_actions_preserve_the_replacement",
                "--nocapture",
            ])
            .env("BURNISH_STALE_FIXTURE", "1")
            .env("BURNISH_HOME", t.path())
            .current_dir(t.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        return;
    }
    assert_eq!(
        engine::home().unwrap().canonicalize().unwrap(),
        std::env::current_dir().unwrap()
    );
    let db = burnish::history::connection().unwrap();
    let insert = |path| {
        db.execute("INSERT INTO exclusions(project,tool,rule,path,directory,author,reason,run) VALUES('p','ruff','F401',?,0,'User','example',1)",[path]).unwrap()
    };
    insert("first.py");
    let list = || dispatch("exclusions", json!("p")).unwrap();
    let before = list()[0].clone();
    dispatch("revoke", before["id"].clone()).unwrap();
    insert("second.py");
    let replacement = list();
    let data = json!({"id":before["id"],"expected":before,"project":"p","disabled":true});
    for op in ["set_exclusion_disabled", "revoke"] {
        assert!(dispatch(op, data.clone()).is_err());
        assert_eq!(list(), replacement);
    }
    dispatch(
        "revoke",
        json!({"id":replacement[0]["id"],"expected":replacement[0],"project":"p"}),
    )
    .unwrap();
    assert_eq!(list(), json!([]));
}

#[test]
fn git_preview_rejects_overlapping_home_before_migration() {
    if std::env::var_os("BURNISH_GIT_PREVIEW_FIXTURE").is_none() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("state");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("settings.toml"), "schema=0").unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "git_preview_rejects_overlapping_home_before_migration",
                "--nocapture",
            ])
            .env("BURNISH_GIT_PREVIEW_FIXTURE", "1")
            .env("BURNISH_HOME", &home)
            .current_dir(t.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(home.read_dir().unwrap().count(), 1);
        assert_eq!(
            std::fs::read_to_string(home.join("settings.toml")).unwrap(),
            "schema=0"
        );
        return;
    }
    let project = std::env::current_dir().unwrap();
    assert_eq!(
        engine::home().unwrap().canonicalize().unwrap(),
        project.join("state")
    );
    assert!(
        dispatch(
            "git_files",
            json!({"project":project,"git":{"changed":true}})
        )
        .is_err()
    );
}

#[test]
fn stale_desktop_save_cannot_restore_revoked_trust() {
    if std::env::var_os("BURNISH_STALE_SAVE").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "stale_desktop_save_cannot_restore_revoked_trust",
                "--nocapture",
            ])
            .env("BURNISH_STALE_SAVE", "1")
            .env("BURNISH_HOME", dir.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        return;
    }
    let mut settings = dispatch("load", Value::Null).unwrap();
    settings["tools"]["sample"] = json!({"executable":"/usr/bin/true","trusted":true});
    let previous = dispatch("save", settings).unwrap();
    let mut change = previous.clone();
    change["dark"] = json!(true);
    let mut revoked = previous.clone();
    revoked["tools"]["sample"]["trusted"] = false.into();
    let current = dispatch("save", revoked).unwrap();
    assert!(dispatch("save", json!({"expected":previous,"next":change})).is_err());
    assert_eq!(dispatch("load", Value::Null).unwrap(), current);
    change["tools"] = current["tools"].clone();
    let saved = dispatch("save", json!({"expected":current,"next":change})).unwrap();
    assert_eq!(saved["tools"]["sample"]["trusted"], false);
    assert_eq!(saved["dark"], true);
}

#[test]
fn desktop_doctor_keeps_later_steps_when_one_program_is_missing() {
    if std::env::var_os("BURNISH_PLAN_FIXTURE").is_none() {
        let t = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "desktop_doctor_keeps_later_steps_when_one_program_is_missing",
                "--nocapture",
            ])
            .env("BURNISH_PLAN_FIXTURE", "1")
            .env("BURNISH_HOME", t.path().join("state"))
            .current_dir(t.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        return;
    }
    let project = std::env::current_dir().unwrap().join("demo");
    std::fs::create_dir(&project).unwrap();
    let mut settings = dispatch("load", Value::Null).unwrap();
    settings["paths"]["ty"] = json!(project.join("missing"));
    settings["presets"]["ty-local"] = json!({});
    settings["profiles"]["demo"] = json!(["ty-local", "ruff-light"]);
    dispatch("save", settings).unwrap();
    let req = json!({"project":project,"level":"light","profile":"demo","path":[]});
    let plan = dispatch("explain", req.clone()).unwrap();
    assert!(plan[1]["version"].as_str().unwrap_or_default().is_empty());
    let checked = dispatch("plan_doctor", req.clone()).unwrap();
    assert_eq!(checked[0]["probe"], "missing");
    assert_eq!(checked[1]["probe"], "ready");
    assert!(!checked[1]["version"].as_str().unwrap().is_empty());
    assert!(dispatch("doctor", req).is_err());
}
