//! User-initiated synchronization of a dedicated repository.
use crate::settings::{Preset, Settings};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap as Map, fs, path::Path, process::Command};
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    schema: u32,
    levels: Map<String, String>,
    profiles: Map<String, Vec<String>>,
    presets: Map<String, Preset>,
}
const FILE: &str = "burnish.toml";
pub fn export(s: &Settings) -> Result<String> {
    let mut presets = s.presets.clone();
    for p in presets.values_mut() {
        ensure!(
            Path::new(&p.directory).is_relative(),
            "absolute preset directory"
        );
    }
    Ok(toml::to_string_pretty(&Portable {
        schema: 1,
        levels: s.levels.clone(),
        profiles: s.profiles.clone(),
        presets,
    })?)
}
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("/usr/bin/git")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(dir)
        .output()?;
    ensure!(
        out.status.success(),
        "Git failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}
fn verify(dir: &Path) -> Result<()> {
    ensure!(
        dir.is_absolute() && dir.join(".git").is_dir(),
        "choose a dedicated Git repository"
    );
    ensure!(
        Path::new(git(dir, &["rev-parse", "--show-toplevel"])?.trim()).canonicalize()?
            == dir.canonicalize()?,
        "not a repository root"
    );
    ensure!(
        git(dir, &["ls-files"])?.lines().all(|x| x == FILE),
        "the repository must contain only burnish.toml"
    );
    ensure!(!dir.join(FILE).is_symlink(), "refusing symbolic link");
    ensure!(
        git(dir, &["status", "--porcelain"])?.is_empty(),
        "resolve existing local changes first"
    );
    Ok(())
}
/// Compare portable settings locally without calling Git or accessing a remote.
pub fn changed(s: &Settings) -> Result<bool> {
    let dir = Path::new(&s.repository);
    ensure!(
        dir.is_absolute() && dir.join(".git").is_dir(),
        "choose a dedicated Git repository"
    );
    let file = dir.join(FILE);
    ensure!(!file.is_symlink(), "refusing symbolic link");
    if !file.try_exists()? {
        return Ok(true);
    }
    ensure!(
        file.is_file() && file.metadata()?.len() <= 8 * 1024 * 1024,
        "invalid settings file"
    );
    Ok(fs::read_to_string(file)? != export(s)?)
}

pub fn action(s: &Settings, op: &str, expected: &str) -> Result<String> {
    let dir = Path::new(&s.repository);
    verify(dir)?;
    match op {
        "preview" => export(s),
        "pull" => {
            git(dir, &["pull", "--ff-only"])?;
            verify(dir)?;
            let data = fs::read_to_string(dir.join(FILE))?;
            let p: Portable = crate::settings::parse_profiles(&data)?;
            ensure!(p.schema == 1, "unsupported schema");
            Ok(data)
        }
        "push" => {
            let body = export(s)?;
            ensure!(body == expected, "settings changed since review");
            let file = dir.join(FILE);
            if fs::read_to_string(&file).ok().as_deref() != Some(&body) {
                let tmp = tempfile::NamedTempFile::new_in(dir)?;
                fs::write(tmp.path(), body)?;
                tmp.persist(file)?;
                git(dir, &["add", "--", FILE])?;
                git(
                    dir,
                    &["commit", "-m", "Update Burnish profiles", "--", FILE],
                )?;
            }
            git(dir, &["push", "origin", "HEAD"])?;
            Ok("OK".into())
        }
        _ => anyhow::bail!("unsupported Git operation"),
    }
}
pub fn import(s: &mut Settings, expected: &str) -> Result<()> {
    let dir = Path::new(&s.repository);
    verify(dir)?;
    let text = fs::read_to_string(dir.join(FILE))?;
    ensure!(text == expected, "repository changed since review");
    let p: Portable = crate::settings::parse_profiles(&text)?;
    ensure!(
        p.schema == 1 && p.presets.contains_key("ruff-standard"),
        "unsupported configuration"
    );
    for (k, v) in p.presets {
        if let Some(old) = s.presets.get(&k) {
            ensure!(
                toml::to_string(old)? == toml::to_string(&v)?,
                "preset conflict: {k}"
            )
        } else {
            s.presets.insert(k, v);
        }
    }
    for (k, v) in p.profiles {
        ensure!(
            s.profiles.get(&k).is_none_or(|old| old == &v),
            "profile conflict: {k}"
        );
        s.profiles.insert(k, v);
    }
    for (k, v) in p.levels {
        ensure!(
            s.levels.get(&k).is_none_or(|old| old == &v),
            "level conflict: {k}"
        );
        s.levels.insert(k, v);
    }
    Ok(())
}
#[test]
fn local_review_excludes_private_data() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]).unwrap();
    let mut s = Settings {
        repository: dir.path().display().to_string(),
        ..Default::default()
    };
    s.variables.insert("private".into(), "sensitive".into());
    s.paths.insert("test".into(), "sensitive".into());
    let text = action(&s, "preview", "").unwrap();
    assert!(!text.contains("sensitive"));
    assert!(!text.contains(&s.repository));
    assert!(action(&s, "push", "changed").is_err());
    assert!(!dir.path().join(FILE).exists());
    fs::write(dir.path().join("unrelated"), "data").unwrap();
    assert!(verify(dir.path()).is_err())
}

#[test]
fn status_compares_portable_fields_without_network() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]).unwrap();
    let mut s = Settings {
        repository: dir.path().display().to_string(),
        ..Default::default()
    };
    assert!(changed(&s).unwrap());
    fs::write(dir.path().join(FILE), export(&s).unwrap()).unwrap();
    s.dark = true;
    assert!(!changed(&s).unwrap());
    s.presets.get_mut("ruff-light").unwrap().preview = true;
    assert!(changed(&s).unwrap());
}

#[test]
fn fast_forward_requires_review_before_import() {
    let root = tempfile::tempdir().unwrap();
    let upstream = root.path().join("upstream");
    fs::create_dir(&upstream).unwrap();
    git(&upstream, &["init", "-q"]).unwrap();
    let commit = |settings: &Settings| {
        fs::write(upstream.join(FILE), export(settings).unwrap()).unwrap();
        git(&upstream, &["add", FILE]).unwrap();
        git(
            &upstream,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "Fixture",
            ],
        )
        .unwrap();
    };
    let mut settings = Settings {
        repository: root.path().join("local").display().to_string(),
        ..Default::default()
    };
    commit(&settings);
    git(
        root.path(),
        &["clone", "--quiet", "--no-local", "upstream", "local"],
    )
    .unwrap();
    let before = action(&settings, "preview", "").unwrap();
    let mut remote = Settings::default();
    remote
        .profiles
        .insert("sample".into(), vec!["ruff-standard".into()]);
    commit(&remote);
    let after = action(&settings, "pull", "").unwrap();
    assert!(import(&mut settings, &before).is_err());
    assert!(!settings.profiles.contains_key("sample"));
    import(&mut settings, &after).unwrap();
    assert_eq!(settings.profiles["sample"], ["ruff-standard"]);
    assert!(!changed(&settings).unwrap());
}

#[test]
fn import_legacy_bun_threshold_and_respect_explicit_false() {
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init", "-q"]).unwrap();
    let mut s = Settings {
        repository: root.path().display().to_string(),
        ..Default::default()
    };
    for explicit in [false, true] {
        let mut doc: toml::Table = toml::from_str(&export(&s).unwrap()).unwrap();
        let preset = doc
            .get_mut("presets")
            .unwrap()
            .get_mut("bunlint-light")
            .unwrap()
            .as_table_mut()
            .unwrap();
        if explicit {
            preset.insert("errors_only".into(), false.into());
        } else {
            preset.remove("errors_only");
        }
        let text = toml::to_string(&doc).unwrap();
        fs::write(root.path().join(FILE), &text).unwrap();
        git(root.path(), &["add", FILE]).unwrap();
        git(
            root.path(),
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "fixture",
            ],
        )
        .unwrap();
        if explicit {
            s.presets.remove("bunlint-light");
        }
        import(&mut s, &text).unwrap();
        assert_eq!(s.presets["bunlint-light"].errors_only, !explicit);
    }
}
