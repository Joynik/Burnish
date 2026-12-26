use crate::{
    adapters, git_scope,
    plan::{Request, Step},
    settings::Settings,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub request: Request,
    pub repeated_from: Option<i64>,
    pub saved_settings: bool,
    pub burnish: String,
    pub platform: String,
    pub isolation: String,
    pub git: Option<String>,
    pub runtimes: BTreeMap<String, String>,
    pub rules: BTreeMap<String, BTreeSet<String>>,
    pub custom: BTreeSet<String>,
    pub cache: PathBuf,
    pub temporary: PathBuf,
}

// Store the shape of custom invocations only. Even a literal or option name can be sensitive.
pub(crate) fn arguments(ctx: &adapters::Context<'_>, args: &[String]) -> Vec<String> {
    if ctx.settings.tools.contains_key(&ctx.step.tool) {
        return vec!["<redacted>".into(); args.len()];
    }
    let mut out = vec![];
    for arg in args {
        if Path::new(arg).starts_with(ctx.project) {
            if out.last().is_none_or(|v| v != "<targets>") {
                out.push("<targets>".into());
            }
        } else {
            out.push(arg.replace(ctx.work.to_string_lossy().as_ref(), "<work>"));
        }
    }
    out
}

fn platform() -> String {
    let version = fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
        .ok()
        .and_then(|v| {
            Some(
                v.split_once("<key>ProductVersion</key>")?
                    .1
                    .split_once("<string>")?
                    .1
                    .split_once("</string>")?
                    .0
                    .to_owned(),
            )
        })
        .unwrap_or_default();
    format!(
        "{} {version} · {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

// A pin or venv is evidence about the project, not a reason to execute an interpreter.
fn runtimes(root: &Path, plan: &[Step]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for (name, file) in [
        ("Python", ".python-version"),
        ("Node.js", ".node-version"),
        ("Node.js", ".nvmrc"),
        ("Rust", "rust-toolchain"),
        ("Rust", "rust-toolchain.toml"),
        ("Python (.venv)", ".venv/pyvenv.cfg"),
    ] {
        let path = root.join(file);
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 8192)
            || !path.canonicalize().is_ok_and(|p| p.starts_with(root))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let value = match file {
            ".venv/pyvenv.cfg" => text
                .lines()
                .find_map(|l| l.strip_prefix("version = "))
                .map(str::to_owned),
            "rust-toolchain.toml" => text.parse::<toml::Value>().ok().and_then(|v| {
                v.get("toolchain")?
                    .get("channel")?
                    .as_str()
                    .map(str::to_owned)
            }),
            _ => text.lines().next().map(str::to_owned),
        };
        if let Some(v) = value.filter(|v| {
            (1..=40).contains(&v.len())
                && (v.chars().any(|c| c.is_ascii_digit())
                    || matches!(v.as_str(), "stable" | "beta" | "nightly"))
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        }) {
            found.insert(format!("{name} · {file}"), v);
        }
    }
    for step in plan {
        if matches!(step.tool.as_str(), "bunlint" | "bunfmt") && !step.version.is_empty() {
            found.insert("Bun".into(), step.version.clone());
        }
    }
    found
}

pub(crate) struct Paths<'a> {
    pub project: &'a Path,
    pub root: &'a Path,
    pub temp: &'a Path,
    pub cache: &'a Path,
}

pub(crate) fn capture(
    req: &Request,
    plan: &[Step],
    paths: Paths<'_>,
    settings: &Settings,
    replay: Option<&super::Preview>,
) -> Snapshot {
    let Paths {
        project,
        root,
        temp,
        cache,
    } = paths;
    let mut request = req.clone();
    request.project = project.to_owned();
    request.comparison.save_as = None;
    if request.comparison.compare.is_none() {
        request.comparison.session = None;
    }
    Snapshot {
        request,
        repeated_from: replay.map(|p| p.id),
        saved_settings: replay.is_some_and(|p| p.saved),
        burnish: env!("CARGO_PKG_VERSION").into(),
        platform: platform(),
        isolation: if cfg!(target_os = "macos") {
            "macOS Seatbelt"
        } else {
            "unsupported"
        }
        .into(),
        git: git_scope::state(project, temp),
        runtimes: runtimes(root, plan),
        rules: plan
            .iter()
            .filter_map(|s| Some((s.tool.clone(), s.matched.clone()?)))
            .collect(),
        custom: plan
            .iter()
            .filter(|s| settings.tools.contains_key(&s.tool))
            .map(|s| s.tool.clone())
            .collect(),
        cache: cache.into(),
        temporary: temp.into(),
    }
}
