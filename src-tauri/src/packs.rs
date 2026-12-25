use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{fs, path::Path};
pub fn builtin(tool: &str) -> Result<&'static str> {
    Ok(match tool {
        "ruff" => include_str!("../packs/ruff.json"),
        "ty" => include_str!("../packs/ty.json"),
        "clippy" => include_str!("../packs/clippy.json"),
        _ => anyhow::bail!("no catalog"),
    })
}
fn validate(tool: &str, text: &str) -> Result<Value> {
    ensure!(text.len() <= 8 * 1024 * 1024, "catalog too large");
    let v: Value = serde_json::from_str(text)?;
    ensure!(
        v["schema"] == 1
            && v["tool"] == tool
            && v["version"].as_str().is_some_and(|s| !s.trim().is_empty())
            && v["upstream"].is_string(),
        "incompatible pack"
    );
    let rows = v["rules"].as_array().context("missing rules")?;
    let mut seen = std::collections::HashSet::new();
    ensure!(!rows.is_empty(), "empty pack");
    for r in rows {
        let key = r["code"].as_str().context("missing rule")?;
        ensure!(
            !key.is_empty()
                && seen.insert(key)
                && r["en"].is_string()
                && r["group"].is_string()
                && r["preview"].is_boolean()
                && r.get("ru")
                    .is_none_or(|value| value.as_str().is_some_and(|s| !s.trim().is_empty()))
                && r["url"].as_str().is_some_and(|s| s.starts_with("https://")),
            "invalid or duplicate rule {key}"
        );
    }
    Ok(v)
}
pub fn read(root: &Path, tool: &str) -> Result<Value> {
    let fallback = builtin(tool)?;
    let path = root.join("catalogs").join(format!("{tool}.json"));
    match fs::read_to_string(path) {
        Ok(text) => validate(tool, &text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => validate(tool, fallback),
        Err(e) => Err(e.into()),
    }
}
pub fn install(root: &Path, tool: &str, text: Option<&str>) -> Result<Value> {
    let old = read(root, tool)?;
    let dir = root.join("catalogs");
    fs::create_dir_all(&dir)?;
    let backup = dir.join(format!("{tool}.previous"));
    let new = if let Some(t) = text {
        t.to_string()
    } else {
        fs::read_to_string(&backup)?
    };
    let v = validate(tool, &new)?;
    let write = |path: &Path, content: &str| -> Result<()> {
        let f = tempfile::NamedTempFile::new_in(&dir)?;
        fs::write(f.path(), content)?;
        f.persist(path)?;
        Ok(())
    };
    write(&backup, &old.to_string())?;
    write(&dir.join(format!("{tool}.json")), &new)?;
    Ok(v)
}
#[test]
fn bundled_and_rollback() {
    let d = tempfile::tempdir().unwrap();
    for name in ["ruff", "ty", "clippy"] {
        let mut data = read(d.path(), name).unwrap();
        assert!(data["rules"].as_array().unwrap().len() > 100);
        data["version"] = "1.1.0".into();
        install(d.path(), name, Some(&data.to_string())).unwrap();
        assert!(install(d.path(), name, Some("{}")).is_err());
        assert_eq!(read(d.path(), name).unwrap()["version"], "1.1.0");
        assert_eq!(install(d.path(), name, None).unwrap()["version"], "1.0.0");
    }
}
