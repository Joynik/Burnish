use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::Path;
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
                && r["en"].as_str().is_some_and(|v| !v.trim().is_empty())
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
fn translated(tool: &str, mut pack: Value) -> Result<Value> {
    let translations: Value = serde_json::from_str(match tool {
        "ruff" => include_str!("../packs/ruff.ru.json"),
        "ty" => include_str!("../packs/ty.ru.json"),
        "clippy" => include_str!("../packs/clippy.ru.json"),
        _ => anyhow::bail!("unknown catalog"),
    })?;
    // Join by both identifier and source text. A changed meaning needs a new translation.
    let original: Value = serde_json::from_str(builtin(tool)?)?;
    let source: std::collections::HashMap<_, _> = original["rules"]
        .as_array()
        .context("missing bundled rules")?
        .iter()
        .filter_map(|row| Some((row["code"].as_str()?, &row["en"])))
        .collect();
    for rule in pack["rules"].as_array_mut().context("missing rules")? {
        let code = rule["code"].as_str().context("missing code")?;
        if rule.get("ru").is_none()
            && source.get(code) == Some(&&rule["en"])
            && let Some(ru) = translations.get(code)
        {
            rule["ru"] = ru.clone();
        }
    }
    Ok(pack)
}
#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    catalog: Option<String>,
    locale: Option<String>,
}
fn pair(text: Option<&str>) -> Result<Pair> {
    Ok(match text {
        Some(t) => serde_json::from_str(t)?,
        None => Pair::default(),
    })
}
fn resolve(root: &Path, tool: &str, pair: Pair) -> Result<Value> {
    let mut data = if let Some(text) = pair.catalog {
        let manifest = crate::signed::checked(root, "catalog", tool, &text)?;
        ensure!(
            manifest.data["version"] == manifest.version,
            "catalog version mismatch"
        );
        let mut data = validate(tool, &manifest.data.to_string())?;
        data["issuer"] = manifest.issuer.into();
        data
    } else {
        validate(tool, builtin(tool)?)?
    };
    data = translated(tool, data)?;
    if let Some(text) = pair.locale {
        let locale = crate::signed::checked(root, "locale", tool, &text)?;
        ensure!(
            locale.data["catalog"] == data["version"]
                && locale.data["upstream"] == data["upstream"],
            "locale targets a different catalog"
        );
        let map = locale.data["ru"]
            .as_object()
            .context("missing Russian dictionary")?;
        let rules = data["rules"].as_array_mut().context("missing rules")?;
        ensure!(rules.len() == map.len(), "locale key mismatch");
        for row in rules {
            let key = row["code"].as_str().context("missing code")?;
            row["ru"] = map.get(key).context("missing translation")?.clone();
        }
        data["locale_version"] = locale.version.into();
        data["issuer"] = locale.issuer.into();
    }
    ensure!(
        data["rules"]
            .as_array()
            .context("missing rules")?
            .iter()
            .all(|r| r["ru"]
                .as_str()
                .is_some_and(|s| s.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')))),
        "incomplete Russian explanations"
    );
    Ok(data)
}
pub fn read(root: &Path, tool: &str) -> Result<Value> {
    builtin(tool)?;
    let slot = crate::signed::slot(root, "rules", tool)?;
    read_active(root, tool, slot.active.as_deref())
}
pub(crate) fn read_active(root: &Path, tool: &str, active: Option<&str>) -> Result<Value> {
    resolve(root, tool, pair(active)?)
}
fn candidate(root: &Path, tool: &str, text: &str) -> Result<Pair> {
    let m = crate::signed::verify(root, text)?;
    ensure!(m.id == tool, "wrong catalog");
    match m.kind.as_str() {
        "catalog" => Ok(Pair {
            catalog: Some(text.into()),
            locale: None,
        }),
        "locale" => {
            let old = crate::signed::slot(root, "rules", tool)?;
            let mut value = pair(old.active.as_deref())?;
            value.locale = Some(text.into());
            Ok(value)
        }
        _ => anyhow::bail!("expected catalog or locale"),
    }
}
pub fn install(root: &Path, tool: &str, text: Option<&str>) -> Result<Value> {
    builtin(tool)?;
    let input = || {
        text.map(|text| -> Result<String> {
            Ok(serde_json::to_string(&candidate(root, tool, text)?)?)
        })
        .transpose()
    };
    crate::signed::change(root, "rules", tool, input, |next| {
        resolve(root, tool, pair(next)?)
    })
}
#[test]
fn bundled_and_rollback() {
    let d = tempfile::tempdir().unwrap();
    for name in ["ruff", "ty", "clippy"] {
        let mut data = read(d.path(), name).unwrap();
        assert!(data["rules"].as_array().unwrap().len() > 100);
        data["version"] = "1.1.0".into();
        let signed = crate::signed::fixture(d.path(), "catalog", name, data);
        install(d.path(), name, Some(&signed)).unwrap();
        assert!(install(d.path(), name, Some("{}")).is_err());
        assert_eq!(read(d.path(), name).unwrap()["version"], "1.1.0");
        assert_eq!(install(d.path(), name, None).unwrap()["version"], "1.0.0");
    }
}

#[test]
fn catalog_update_and_rollback_preserve_profile_with_removed_rule() {
    use crate::settings::{Preset, Settings};
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let mut settings = Settings::default();
    settings.presets.insert(
        "ruff-local".into(),
        Preset {
            rules: vec!["F821".into()],
            ..Default::default()
        },
    );
    settings
        .profiles
        .insert("local".into(), vec!["ruff-local".into()]);
    settings
        .projects
        .entry("/fixture".into())
        .or_default()
        .profiles
        .insert("override".into(), vec!["ruff-local".into()]);
    settings.save(root).unwrap();
    let config = root.join("settings.toml");
    let saved = std::fs::read(&config).unwrap();
    let mut data = read(root, "ruff").unwrap();
    data["version"] = "1.1.0".into();
    data["rules"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["code"] != "F821");
    let signed = crate::signed::fixture(root, "catalog", "ruff", data);
    for update in [Some(signed.as_str()), None] {
        install(root, "ruff", update).unwrap();
        let catalog = read(root, "ruff").unwrap();
        assert_eq!(
            catalog["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["code"] == "F821"),
            update.is_none()
        );
        assert_eq!(std::fs::read(&config).unwrap(), saved);
        let loaded = Settings::load(root).unwrap();
        assert_eq!(loaded.preset("ruff-local").unwrap().rules, ["F821"]);
        assert_eq!(loaded.profiles["local"], ["ruff-local"]);
        assert_eq!(
            loaded.projects["/fixture"].profiles["override"],
            ["ruff-local"]
        );
    }
}

#[test]
fn russian_resources_match_source_codes() {
    let dir = tempfile::tempdir().unwrap();
    for (name, translations) in [
        ("ty", include_str!("../packs/ty.ru.json")),
        ("ruff", include_str!("../packs/ruff.ru.json")),
        ("clippy", include_str!("../packs/clippy.ru.json")),
    ] {
        let rows = read(dir.path(), name).unwrap();
        let map: Value = serde_json::from_str(translations).unwrap();
        let rules = rows["rules"].as_array().unwrap();
        let n = rules
            .iter()
            .filter(|r| {
                r["ru"]
                    .as_str()
                    .is_some_and(|s| s.contains(['а', 'е', 'и', 'о', 'у', 'ы', 'я']))
            })
            .count();
        assert_eq!(map.as_object().unwrap().len(), n);
        assert_eq!(n, rules.len(), "{name}: incomplete translations");
        for rule in rules {
            let code = rule["code"].as_str().unwrap();
            assert_eq!(rule["ru"], map[code], "{name}: {code}");
            assert_ne!(rule["ru"], rule["en"], "{name}: {code}");
        }
    }
}
#[test]
fn changed_meaning_does_not_reuse_old_translation() {
    let mut source: Value = serde_json::from_str(builtin("ty").unwrap()).unwrap();
    source["rules"][0]["en"] = "Updated meaning".into();
    assert!(
        translated("ty", source).unwrap()["rules"][0]
            .get("ru")
            .is_none()
    );
}

pub fn preview(root: &Path, tool: &str, text: &str) -> Result<Value> {
    let current = read(root, tool)?;
    let next = resolve(root, tool, candidate(root, tool, text)?)?;
    let indexed = |pack: &Value| -> Result<std::collections::BTreeMap<String, Value>> {
        pack["rules"]
            .as_array()
            .context("invalid catalog")?
            .iter()
            .map(|r| {
                Ok((
                    r["code"].as_str().context("missing code")?.to_string(),
                    r.clone(),
                ))
            })
            .collect()
    };
    let old = indexed(&current)?;
    let new = indexed(&next)?;
    let added = new
        .keys()
        .filter(|id| !old.contains_key(*id))
        .collect::<Vec<_>>();
    let removed = old
        .keys()
        .filter(|id| !new.contains_key(*id))
        .collect::<Vec<_>>();
    let changed = new
        .keys()
        .filter(|id| old.get(*id).is_some_and(|r| r != &new[*id]))
        .collect::<Vec<_>>();
    Ok(
        serde_json::json!({"issuer":next["issuer"],"from":current["version"],"to":next["version"],"locale":next["locale_version"],"upstream":next["upstream"],"added":added,"removed":removed,"changed":changed}),
    )
}
#[test]
fn preview_reports_changed_removed_and_added_without_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut data = read(dir.path(), "ty").unwrap();
    data["rules"][0]["code"] = "replacement".into();
    data["rules"][1]["en"] = "A new explanation".into();
    let signer = tempfile::tempdir().unwrap();
    let text = crate::signed::fixture(signer.path(), "catalog", "ty", data);
    std::fs::rename(
        signer.path().join("publishers"),
        dir.path().join("publishers"),
    )
    .unwrap();
    let diff = preview(dir.path(), "ty", &text).unwrap();
    for field in ["added", "changed", "removed"] {
        assert_eq!(diff[field].as_array().unwrap().len(), 1)
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(!dir.path().join("packages").exists());
}

#[test]
fn locale_updates_bind_to_complete_matching_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = read(root, "ty").unwrap();
    let mut ru: Value = serde_json::from_str(include_str!("../packs/ty.ru.json")).unwrap();
    let code = old["rules"][0]["code"].as_str().unwrap();
    ru[code] = "Перевод проверки".into();
    let sign = |version: &str, map: &Value| {
        crate::signed::fixture(
            root,
            "locale",
            "ty",
            serde_json::json!({"catalog":version,"upstream":old["upstream"],"ru":map}),
        )
    };
    assert!(install(root, "ty", Some(&sign("9.9.9", &ru))).is_err());
    assert!(install(root, "ty", Some(&sign("1.0.0", &serde_json::json!({})))).is_err());
    install(root, "ty", Some(&sign("1.0.0", &ru))).unwrap();
    assert_eq!(
        read(root, "ty").unwrap()["rules"][0]["ru"],
        "Перевод проверки"
    );
    assert_eq!(install(root, "ty", None).unwrap(), old);
}
