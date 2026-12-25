//! Offline discovery. Never emit settings variables or execute user-defined probes.
use crate::{adapters, engine, packs, plan, sandbox, settings::Settings, workspace::Workspace};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeSet, ffi::OsStr, path::Path};

pub fn rule(tool: &str, code: &str, language: &str) -> Result<Value> {
    ensure!(matches!(language, "en" | "ru"), "unsupported language");
    let pack = packs::read(&engine::home()?, tool)?;
    let code = code
        .strip_prefix("clippy::")
        .filter(|_| tool == "clippy")
        .unwrap_or(code);
    let row = pack["rules"]
        .as_array()
        .context("invalid catalog")?
        .iter()
        .find(|r| {
            r["code"]
                .as_str()
                .is_some_and(|id| id.eq_ignore_ascii_case(code))
        })
        .with_context(|| format!("unknown rule {tool} {code}"))?;
    Ok(
        json!({"schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),
        "tool":tool,"code":row["code"],"group":row["group"],"preview":row["preview"]==true,
        "language":language,"description":row[language],"url":row["url"],"catalog":pack["version"]}),
    )
}

pub fn capabilities(project: &Path) -> Result<Value> {
    let project = project.canonicalize()?;
    ensure!(project.is_dir(), "invalid project");
    let root = engine::home()?;
    engine::storage(&project, &root)?;
    let settings = Settings::load(&root)?;
    let local = settings
        .projects
        .get(project.to_string_lossy().as_ref())
        .cloned()
        .unwrap_or_default();
    let mut profiles = settings.profiles;
    profiles.extend(local.profiles);
    let mut levels = settings.levels;
    levels.extend(local.levels);
    let settings = Settings {
        profiles,
        levels,
        ..settings
    };
    let temp = settings.directory(&root, "temporary")?;
    engine::storage(&project, &temp)?;
    let names: BTreeSet<_> = adapters::names()
        .map(str::to_owned)
        .chain(settings.tools.keys().cloned())
        .collect();
    let mut tools = vec![];
    for name in names {
        let id = name.as_str();
        let caps = match adapters::resolve(id, &settings).and_then(|a| a.capabilities()) {
            Ok(c) => c,
            Err(e) => {
                tools.push(json!({"id":id,"error":e.to_string()}));
                continue;
            }
        };
        let (path, source) = if let Some(path) = local.paths.get(id).filter(|v| !v.is_empty()) {
            (
                engine::resolve(path).unwrap_or_else(|_| path.into()),
                "project",
            )
        } else {
            plan::global_executable(&settings, id)
        };
        let version = if path.is_file() && caps.probe_version {
            let work = Workspace::create(&temp)?;
            sandbox::timed(&project, work.path(), &path, &[OsStr::new("--version")], 5)
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok())
                .and_then(|text| {
                    text.lines()
                        .next()
                        .map(|s| s.chars().take(200).collect::<String>())
                })
        } else {
            None
        };
        let catalog = if caps.catalog {
            match packs::read(&root, id) {
                Ok(p) => json!({"version":p["version"],"upstream":p["upstream"]}),
                Err(e) => json!({"error":e.to_string()}),
            }
        } else {
            Value::Null
        };
        tools.push(json!({"id":id,"found":path.is_file(),"source":source,"path":path,"version":version,
            "capabilities":caps,"catalog":catalog,"trusted":settings.tools.get(id).is_none_or(|v|v["trusted"]==true)}));
    }
    let languages = if local.languages.is_empty() {
        plan::languages(&project)
    } else {
        local.languages
    };
    Ok(
        json!({"schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),
        "formats":["compact","json","original","agent"],"languages":languages,
        "profiles":settings.profiles.keys().collect::<Vec<_>>(),"levels":settings.levels,"tools":tools}),
    )
}
