use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap as Map,
    fs,
    path::{Path, PathBuf},
};

#[derive(PartialEq, Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Project {
    pub runners: Map<String, String>,
    pub languages: Vec<String>,
    pub levels: Map<String, String>,
    pub paths: Map<String, String>,
    pub variables: Map<String, String>,
    pub profiles: Map<String, Vec<String>>,
}
#[derive(PartialEq, Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Preset {
    pub parent: String,
    pub rules: Vec<String>,
    pub ignore: Vec<String>,
    pub preview: bool,
    pub project_mode: bool,
    pub timeout: u64,
    pub stop_on_error: bool,
    pub stop_on_findings: bool,
    pub directory: String,
    pub disabled: bool,
    pub errors_only: bool,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            parent: String::new(),
            rules: vec![],
            ignore: vec![],
            preview: false,
            project_mode: false,
            timeout: 120,
            stop_on_error: false,
            stop_on_findings: false,
            directory: ".".into(),
            disabled: false,
            errors_only: false,
        }
    }
}
#[derive(PartialEq, Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub schema: u32,
    pub repository: String,
    pub language: String,
    pub dark: bool,
    pub color: usize,
    pub cache: String,
    pub database: String,
    pub temporary: String,
    pub paths: Map<String, String>,
    pub levels: Map<String, String>,
    pub variables: Map<String, String>,
    pub projects: Map<String, Project>,
    pub profiles: Map<String, Vec<String>>,
    pub presets: Map<String, Preset>,
    pub tools: Map<String, serde_json::Value>,
    pub history_days: u32,
    pub history_mb: u32,
    pub cache_mb: u32,
}
impl Default for Settings {
    fn default() -> Self {
        let mut s = Self {
            schema: 1,
            repository: String::new(),
            language: "en".into(),
            dark: false,
            color: 0,
            cache: String::new(),
            database: String::new(),
            temporary: String::new(),
            paths: Map::new(),
            levels: Map::new(),
            variables: Map::new(),
            projects: Map::new(),
            profiles: Map::new(),
            presets: Map::new(),
            tools: Map::new(),
            history_days: 30,
            history_mb: 1024,
            cache_mb: 5120,
        };
        for (level, rules) in [
            ("light", "E9,F63,F7,F82"),
            ("standard", "E4,E7,E9,F"),
            ("strict", "E,F,I,B,UP,SIM"),
        ] {
            let key = format!("python-{level}");
            s.presets.insert(
                format!("ruff-{level}"),
                Preset {
                    rules: rules.split(',').map(String::from).collect(),
                    ..Default::default()
                },
            );
            s.profiles
                .insert(key.clone(), vec![format!("ruff-{level}")]);
            s.levels.insert(key.clone(), key.clone());
            for tool in ["ty", "cargo", "clippy"] {
                let mut preset = Preset::default();
                if level == "strict" {
                    preset.rules = match tool {
                        "ty" => vec!["all".into()],
                        "clippy" => vec!["pedantic".into()],
                        _ => vec![],
                    }
                }
                s.presets.insert(format!("{tool}-{level}"), preset);
            }
            if level != "light" {
                s.profiles
                    .get_mut(&key)
                    .unwrap()
                    .push(format!("ty-{level}"));
            }
            let js = format!("javascript-{level}");
            let mut js_steps = vec![format!("bunlint-{level}")];
            if level == "strict" {
                js_steps.push(format!("bunfmt-{level}"));
            }
            for step in &js_steps {
                s.presets.insert(
                    step.clone(),
                    Preset {
                        project_mode: true,
                        errors_only: level == "light",
                        ..Default::default()
                    },
                );
            }
            s.profiles.insert(js.clone(), js_steps);
            s.levels.insert(js.clone(), js);
            let rust = format!("rust-{level}");
            let mut steps = vec![format!("cargo-{level}")];
            if level != "light" {
                steps.push(format!("clippy-{level}"))
            }
            s.profiles.insert(rust.clone(), steps);
            s.levels.insert(rust.clone(), rust);
        }
        s
    }
}
impl Preset {
    pub fn mode(&self) -> crate::outcome::ConfigMode {
        if self.project_mode {
            crate::outcome::ConfigMode::Project
        } else {
            crate::outcome::ConfigMode::Burnish
        }
    }
}
pub(crate) fn parse_profiles<T: serde::de::DeserializeOwned>(data: &str) -> Result<T> {
    let mut raw: toml::Table = toml::from_str(data)?;
    // Legacy files omitted this field. A saved false is an explicit user choice.
    if let Some(light) = raw
        .get_mut("presets")
        .and_then(|p| p.get_mut("bunlint-light"))
        .and_then(toml::Value::as_table_mut)
    {
        light.entry("errors_only").or_insert(true.into());
    }
    Ok(raw.try_into()?)
}
impl Settings {
    pub fn load(root: &Path) -> Result<Self> {
        if !root.try_exists()? {
            return Ok(Self::default());
        }
        let _guard = crate::store::location_guard(root, false)?;
        Self::load_locked(root)
    }
    // Schema migration may write settings. The caller already holds a location lock.
    pub(crate) fn load_locked(root: &Path) -> Result<Self> {
        let path = root.join("settings.toml");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let data = fs::read_to_string(&path)?;
        let mut s: Self = parse_profiles(&data).context("invalid settings.toml")?;
        ensure!(s.schema <= 1, "unsupported settings schema");
        if s.schema == 0 {
            let backup = root.join("backups");
            ensure!(!backup.is_symlink(), "invalid backup directory");
            fs::create_dir_all(&backup)?;
            let mut f = tempfile::NamedTempFile::new_in(&backup)?;
            use std::io::Write;
            f.write_all(data.as_bytes())?;
            f.keep()?;
            s.schema = 1;
            s.save(root)?;
        }
        Ok(s)
    }
    /// Never start a queued job with stale command, trust or project bindings.
    pub(crate) fn after_queue(&self, root: &Path, project: &Path) -> Result<Self> {
        let live = Self::load_locked(root)?;
        let name = project.to_string_lossy();
        ensure!(
            live.database == self.database
                && live.temporary == self.temporary
                && live.cache == self.cache
                && live.paths == self.paths
                && live.tools == self.tools
                && live.variables == self.variables
                && live.levels == self.levels
                && live.profiles == self.profiles
                && live.presets == self.presets
                && live.projects.get(name.as_ref()) == self.projects.get(name.as_ref()),
            "check settings changed while queued; review and retry"
        );
        Ok(live)
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        self.write(root, None)
    }

    pub(crate) fn save_checked(&self, root: &Path, expected: &Self) -> Result<()> {
        self.write(root, Some(expected))
    }

    fn write(&self, root: &Path, expected: Option<&Self>) -> Result<()> {
        ensure!(
            self.schema == 1 && matches!(self.language.as_str(), "en" | "ru") && self.color < 4,
            "invalid settings"
        );
        for name in self.presets.keys() {
            self.preset(name)?;
        }
        fs::create_dir_all(root)?;
        let f = tempfile::NamedTempFile::new_in(root)?;
        fs::write(f.path(), toml::to_string_pretty(self)?)?;
        f.as_file().sync_all()?;
        let lock_path = root.join("settings.lock");
        ensure!(!lock_path.is_symlink(), "invalid settings lock");
        let writer = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock_path)?;
        writer.lock()?;
        let path = root.join("settings.toml");
        if let Some(expected) = expected {
            let current: Self = if path.try_exists()? {
                parse_profiles(&fs::read_to_string(&path)?)?
            } else {
                Self::default()
            };
            ensure!(
                current == *expected,
                "settings changed on disk; reload before saving"
            );
        }
        f.persist(path)?;
        Ok(())
    }
    pub fn preset(&self, key: &str) -> Result<Preset> {
        let mut p = self
            .presets
            .get(key)
            .with_context(|| format!("unknown preset {key}"))?
            .clone();
        if !p.parent.is_empty() {
            let base = self.presets.get(&p.parent).context("missing parent")?;
            ensure!(
                base.parent.is_empty(),
                "only one level of inheritance is supported"
            );
            p.rules.extend(base.rules.clone());
            p.rules.sort();
            p.rules.dedup();
            p.ignore.extend(base.ignore.clone());
            p.ignore.sort();
            p.ignore.dedup();
        }
        Ok(p)
    }
    pub fn directory(&self, root: &Path, kind: &str) -> Result<PathBuf> {
        let val = match kind {
            "cache" => &self.cache,
            "database" => &self.database,
            "temporary" => &self.temporary,
            _ => anyhow::bail!("unknown directory"),
        };
        if val.is_empty() {
            return Ok(root.join(kind));
        }
        let path = PathBuf::from(val);
        ensure!(path.is_absolute(), "absolute path required");
        if path.starts_with("/Volumes")
            && !path
                .ancestors()
                .any(|p| p.parent() == Some(Path::new("/Volumes")) && p.is_dir())
        {
            ensure!(kind == "cache", "storage volume unavailable");
            return Ok(root.join(kind));
        }
        Ok(path)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bun_light_threshold_distinguishes_missing_from_explicit_false() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("settings.toml"),
            "[presets.bunlint-light]\ntimeout=60",
        )
        .unwrap();
        let mut s = Settings::load(d.path()).unwrap();
        assert!(s.presets["bunlint-light"].errors_only);
        s.presets.get_mut("bunlint-light").unwrap().errors_only = false;
        s.save(d.path()).unwrap();
        assert!(!Settings::load(d.path()).unwrap().presets["bunlint-light"].errors_only);
    }
    #[test]
    fn migration_and_future_schema() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings.toml");
        fs::write(&path, "schema=0\nlanguage='ru'").unwrap();
        let s = Settings::load(d.path()).unwrap();
        assert_eq!(s.language, "ru");
        assert!(d.path().join("backups").is_dir());
        fs::write(&path, "schema=2").unwrap();
        assert!(Settings::load(d.path()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "schema=2");
    }
    #[test]
    fn external_cache_falls_back_only_for_cache() {
        let root = Path::new("/example");
        let missing = "/Volumes/burnish-missing-000/path".to_string();
        let s = Settings {
            cache: missing.clone(),
            database: missing,
            ..Default::default()
        };
        assert_eq!(s.directory(root, "cache").unwrap(), root.join("cache"));
        assert!(s.directory(root, "database").is_err());
    }
    #[test]
    fn inheritance_does_not_mutate_parent() {
        let mut s = Settings::default();
        s.presets.insert(
            "ruff-personal".into(),
            Preset {
                parent: "ruff-light".into(),
                rules: vec!["B006".into()],
                ..Default::default()
            },
        );
        assert_eq!(s.preset("ruff-personal").unwrap().rules.len(), 5);
        assert_eq!(s.preset("ruff-light").unwrap().rules.len(), 4);
        s.presets.get_mut("ruff-light").unwrap().parent = "ruff-personal".into();
        assert!(s.preset("ruff-personal").is_err());
    }
}

#[cfg(unix)]
#[test]
fn migration_refuses_a_redirected_backup_without_touching_settings() {
    let t = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(project.path(), t.path().join("backups")).unwrap();
    let file = t.path().join("settings.toml");
    fs::write(&file, "schema=0").unwrap();
    assert!(Settings::load(t.path()).is_err());
    assert_eq!(project.path().read_dir().unwrap().count(), 0);
    assert_eq!(fs::read_to_string(file).unwrap(), "schema=0");
}
