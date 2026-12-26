use crate::{
    engine,
    settings::{Preset, Settings},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Debug, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct Request {
    pub policy: crate::quality::Policy,
    pub project: PathBuf,
    pub level: String,
    pub profile: Option<String>,
    pub lang: Option<String>,
    pub tool: Option<String>,
    pub path: Vec<PathBuf>,
    pub timeout: Option<u64>,
    pub no_doctor: bool,
    pub incremental: bool,
    pub git: crate::git_scope::GitOptions,
    pub comparison: crate::snapshots::Comparison,
}
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Step {
    #[serde(skip)]
    pub(crate) matched: Option<std::collections::BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub source_hashes: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub runner: String,
    #[serde(default)]
    pub launcher: Option<PathBuf>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub catalog: String,
    #[serde(default)]
    pub coverage: Option<crate::coverage::RuleCoverage>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub candidates: Vec<PathBuf>,
    #[serde(default)]
    pub rule_sources: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub web_scope: Option<String>,
    pub tool: String,
    pub executable: PathBuf,
    pub source: String,
    pub profile: String,
    pub profile_source: String,
    #[serde(default)]
    pub definition_source: String,
    pub preset: String,
    pub settings: Preset,
    pub directory: PathBuf,
}
impl Step {
    /// A temporary Git checkout disappears before the client can use its paths.
    pub(crate) fn restore_project(&mut self, checkout: &Path, project: &Path) -> Result<()> {
        if checkout != project {
            let relative = self.directory.strip_prefix(checkout)?;
            self.directory = if relative.as_os_str().is_empty() {
                project.to_owned()
            } else {
                project.join(relative)
            };
            self.candidates.clear();
        }
        Ok(())
    }
}
pub fn languages(root: &Path) -> Vec<String> {
    let mut out = vec![];
    for (name, markers) in [
        (
            "python",
            &["pyproject.toml", "setup.py", "requirements.txt"][..],
        ),
        ("rust", &["Cargo.toml", "src-tauri/Cargo.toml"][..]),
        ("javascript", &["package.json"][..]),
        ("typescript", &["tsconfig.json"][..]),
    ] {
        if markers.iter().any(|m| root.join(m).is_file()) {
            out.push(name.to_string())
        }
    }
    if !out.iter().any(|v| v == "python")
        && root
            .read_dir()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.path().extension().is_some_and(|v| v == "py"))
    {
        out.push("python".into())
    }
    if out.is_empty() {
        out.push("python".into())
    }
    out
}
fn program_name<'a>(s: &'a Settings, tool: &'a str) -> &'a str {
    s.tools
        .get(tool)
        .and_then(|v| v["executable"].as_str())
        .unwrap_or(match tool {
            "bunlint" | "bunfmt" => "bun",
            "clippy" => "cargo-clippy",
            _ => tool,
        })
}

pub fn global_executable(s: &Settings, tool: &str) -> (PathBuf, &'static str) {
    if let Some(path) = s.paths.get(tool).filter(|p| !p.is_empty()) {
        return (
            engine::resolve(path).unwrap_or_else(|_| PathBuf::from(path)),
            "global",
        );
    }
    let program = program_name(s, tool);
    let exe = if matches!(tool, "cargo" | "clippy") {
        crate::native::rust_bin(tool).or_else(|| engine::resolve(program).ok())
    } else {
        engine::resolve(program).ok()
    };
    (exe.unwrap_or_else(|| PathBuf::from(program)), "discovery")
}

pub fn build(req: &Request, s: &Settings) -> Result<Vec<Step>> {
    build_in(req, s, &req.project.canonicalize()?)
}
pub fn build_in(req: &Request, s: &Settings, root: &Path) -> Result<Vec<Step>> {
    let identity = req.project.canonicalize()?;
    ensure!(root.is_dir(), "project must be a directory");
    let local = s
        .projects
        .get(identity.to_string_lossy().as_ref())
        .cloned()
        .unwrap_or_default();
    let langs: Vec<String> = if let Some(l) = &req.lang {
        l.split(',')
            .map(|x| x.trim().to_ascii_lowercase())
            .collect()
    } else if !local.languages.is_empty() {
        local.languages.clone()
    } else {
        languages(root)
    };
    let has = |id: &str| langs.iter().any(|v| v == id);
    let web_scope =
        if req.lang.is_some() && req.profile.is_none() && has("javascript") != has("typescript") {
            Some(
                if has("typescript") {
                    "typescript"
                } else {
                    "javascript"
                }
                .to_owned(),
            )
        } else {
            None
        };
    let mut profiles = vec![];
    if let Some(name) = &req.profile {
        profiles.push((name.clone(), "explicit"))
    } else {
        for lang in langs {
            let lookup = |language: &str| {
                let key = format!("{}-{}", language, req.level);
                local
                    .levels
                    .get(&key)
                    .map(|n| (n.clone(), "project"))
                    .or_else(|| s.levels.get(&key).map(|n| (n.clone(), "global")))
            };
            let mapped = lookup(&lang).or_else(|| {
                if lang == "typescript" {
                    lookup("javascript")
                } else {
                    None
                }
            });
            if let Some(entry) = mapped {
                if !profiles.iter().any(|(n, _)| n == &entry.0) {
                    profiles.push(entry)
                }
            } else {
                anyhow::bail!("no matching tools or level for {lang}");
            }
        }
    }
    let mut out: Vec<Step> = vec![];
    for (name, origin) in profiles {
        let steps = local
            .profiles
            .get(&name)
            .or_else(|| s.profiles.get(&name))
            .context("missing profile")?;
        for preset in steps {
            let tool = preset.split_once('-').map(|x| x.0).unwrap_or(preset);
            if req.tool.as_deref().is_some_and(|v| v != tool) {
                continue;
            }
            let mut settings = s.preset(preset)?;
            if settings.disabled {
                continue;
            }
            if let Some(value) = s.tools.get(tool) {
                let custom: crate::custom::Tool = serde_json::from_value(value.clone())?;
                custom
                    .scope_for(req.git.active() || !req.path.is_empty())
                    .with_context(|| format!("invalid scope for {tool}"))?;
            }
            ensure!(!out.iter().any(|e| e.tool == tool), "duplicate tool {tool}");
            if let Some(t) = req.timeout {
                settings.timeout = t
            }
            if matches!(tool, "cargo" | "clippy")
                && settings.directory == "."
                && !root.join("Cargo.toml").exists()
                && root.join("src-tauri/Cargo.toml").is_file()
            {
                settings.directory = "src-tauri".into();
            }
            let directory = root.join(&settings.directory).canonicalize()?;
            ensure!(
                directory.is_dir() && directory.starts_with(root),
                "invalid step directory"
            );
            let program = program_name(s, tool);
            let (executable, source) =
                if let Some(path) = local.paths.get(tool).filter(|v| !v.is_empty()) {
                    (
                        engine::resolve(path).unwrap_or_else(|_| PathBuf::from(path)),
                        "project",
                    )
                } else {
                    global_executable(s, tool)
                };
            // Compare only runs with matching executables and effective custom definitions.
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut revision = DefaultHasher::new();
            if let Some(definition) = s.tools.get(tool) {
                crate::incremental::executable_stamp(&executable).hash(&mut revision);
                definition.to_string().hash(&mut revision);
                s.variables.hash(&mut revision);
                local.variables.hash(&mut revision);
            } else if let Ok(m) = executable.metadata() {
                m.len().hash(&mut revision);
                m.modified().ok().hash(&mut revision);
            }
            let candidates = crate::discovery::candidates(&directory, tool, program);
            let mut rule_sources = std::collections::BTreeMap::<String, Vec<String>>::new();
            for id in [&settings.parent, preset] {
                if let Some(p) = s.presets.get(id) {
                    for code in &p.rules {
                        rule_sources
                            .entry(code.clone())
                            .or_default()
                            .push(format!("+ {id}"))
                    }
                    for code in &p.ignore {
                        rule_sources
                            .entry(code.clone())
                            .or_default()
                            .push(format!("- {id}"))
                    }
                }
            }
            let runner = local.runners.get(tool).cloned().unwrap_or_default();
            let launcher = match runner.as_str() {
                "" | "direct" => None,
                "uv" | "mise" => Some(engine::resolve(
                    s.paths
                        .get(&runner)
                        .filter(|v| !v.is_empty())
                        .unwrap_or(&runner),
                )?),
                _ => anyhow::bail!("unknown runner {runner}"),
            };
            if let Some(path) = &launcher {
                crate::incremental::executable_stamp(path).hash(&mut revision);
            }
            out.push(Step {
                matched: None,
                source_hashes: Default::default(),
                runner,
                launcher,
                version: String::new(),
                catalog: String::new(),
                coverage: None,
                notes: vec![],
                candidates,
                rule_sources,
                web_scope: if matches!(tool, "bunlint" | "bunfmt") {
                    web_scope.clone()
                } else {
                    None
                },
                revision: format!("{:016x}", revision.finish()),
                tool: tool.to_owned(),
                executable,
                source: source.into(),
                profile: name.clone(),
                profile_source: origin.into(),
                definition_source: if local.profiles.contains_key(&name) {
                    "project"
                } else {
                    "global"
                }
                .into(),
                preset: preset.clone(),
                settings,
                directory,
            });
        }
    }
    ensure!(!out.is_empty(), "no matching tools or level");
    Ok(out)
}
pub fn doctor(steps: &[Step], s: &Settings) -> Result<()> {
    #[cfg(target_os = "macos")]
    ensure!(
        Path::new("/usr/bin/sandbox-exec").is_file(),
        "sandbox unavailable"
    );
    for step in steps {
        ensure!(
            step.executable.is_absolute() && step.executable.is_file(),
            "{} executable unavailable",
            step.tool
        );
        crate::adapters::resolve(&step.tool, s)?.validate(step, false)?;
    }
    Ok(())
}
#[test]
fn project_wins() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    let root = d.path().canonicalize().unwrap();
    let local = s.projects.entry(root.display().to_string()).or_default();
    local
        .levels
        .insert("python-strict".into(), "python-light".into());
    let steps = build(
        &Request {
            project: root,
            level: "strict".into(),
            ..Default::default()
        },
        &s,
    )
    .unwrap();
    assert_eq!(steps[0].profile_source, "project");
    assert_eq!(steps[0].preset, "ruff-light");
}

#[test]
fn mixed_tauri_project_uses_nested_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("src-tauri");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "").unwrap();
    std::fs::write(tmp.path().join("package.json"), "{}").unwrap();
    let req = Request {
        project: tmp.path().into(),
        level: "standard".into(),
        ..Default::default()
    };
    let steps = build(&req, &Settings::default()).unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].directory, dir.canonicalize().unwrap());
    assert_eq!(steps[2].directory, tmp.path().canonicalize().unwrap());
}

#[test]
fn multiple_languages_resolve_once_and_scope_bun() {
    let root = tempfile::tempdir().unwrap();
    let s = Settings::default();
    let mut req = Request {
        project: root.path().into(),
        level: "light".into(),
        lang: Some("python,typescript,python".into()),
        ..Default::default()
    };
    let steps = build(&req, &s).unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].tool, "ruff");
    assert_eq!(steps[1].web_scope.as_deref(), Some("typescript"));
    req.lang = Some("javascript,typescript".into());
    let both = build(&req, &s).unwrap();
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].web_scope, None);
    req.lang = Some("python,unknown".into());
    assert!(build(&req, &s).is_err());
}

#[test]
fn missing_implicit_mapping_does_not_silently_reduce_scope() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    let project = d.path().canonicalize().unwrap();
    s.projects
        .entry(project.display().to_string())
        .or_default()
        .languages = vec!["python".into(), "shell".into()];
    let req = Request {
        project,
        level: "strict".into(),
        ..Default::default()
    };
    assert!(build(&req, &s).unwrap_err().to_string().contains("shell"));
}
#[test]
fn shadowed_profile_reports_both_sources() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    let project = d.path().canonicalize().unwrap();
    s.projects
        .entry(project.display().to_string())
        .or_default()
        .profiles
        .insert("python-standard".into(), vec!["ruff-light".into()]);
    let req = Request {
        project,
        level: "standard".into(),
        ..Default::default()
    };
    let steps = build(&req, &s).unwrap();
    assert_eq!(steps[0].profile_source, "global");
    assert_eq!(steps[0].definition_source, "project");
    assert_eq!(steps[0].preset, "ruff-light");
}
