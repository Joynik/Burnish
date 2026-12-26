//! The adapter describes the tool. Only the runner launches commands.
use crate::{
    custom::{Scope, Tool},
    engine::Report,
    outcome::ConfigMode,
    plan::Step,
    settings::Settings,
};
use anyhow::{Result, ensure};
use std::{path::Path, process::Output};

pub struct Context<'a> {
    pub step: &'a Step,
    pub settings: &'a Settings,
    pub project: &'a Path,
    pub identity: &'a Path,
    pub work: &'a Path,
    pub cache: &'a Path,
    pub targets: &'a [String],
}
#[derive(serde::Serialize, Debug)]
pub struct Capabilities {
    pub scope: Scope,
    pub catalog: bool,
    pub preview: bool,
    pub structured: bool,
    pub probe_version: bool,
}
pub trait ToolAdapter {
    fn capabilities(&self) -> Result<Capabilities>;
    fn validate(&self, step: &Step, restricted: bool) -> Result<()> {
        let caps = self.capabilities()?;
        ensure!(
            !restricted || caps.scope != Scope::Project,
            "this tool only supports whole-project checks"
        );
        ensure!(step.settings.timeout > 0, "timeout must be positive");
        Ok(())
    }
    fn prepare(&self, ctx: &Context<'_>) -> Result<Vec<String>>;
    fn parse(&self, ctx: &Context<'_>, output: Output) -> Result<Report>;
}
#[derive(Clone, Copy)]
enum Builtin {
    Ruff,
    Ty,
    Cargo,
    Clippy,
    BunLint,
    BunFmt,
}
const REGISTRY: [(&str, Builtin); 6] = [
    ("ruff", Builtin::Ruff),
    ("ty", Builtin::Ty),
    ("cargo", Builtin::Cargo),
    ("clippy", Builtin::Clippy),
    ("bunlint", Builtin::BunLint),
    ("bunfmt", Builtin::BunFmt),
];
pub fn names() -> impl Iterator<Item = &'static str> {
    REGISTRY.iter().map(|(name, _)| *name)
}
pub fn resolve(name: &str, s: &Settings) -> Result<Box<dyn ToolAdapter>> {
    if let Some(value) = s.tools.get(name) {
        return Ok(Box::new(serde_json::from_value::<Tool>(value.clone())?));
    }
    let (_, kind) = REGISTRY
        .iter()
        .find(|(id, _)| *id == name)
        .ok_or_else(|| anyhow::anyhow!("no trusted definition for {name}"))?;
    Ok(Box::new(*kind))
}
impl ToolAdapter for Builtin {
    fn capabilities(&self) -> Result<Capabilities> {
        Ok(Capabilities {
            scope: if matches!(self, Self::Cargo | Self::Clippy) {
                Scope::Filter
            } else {
                Scope::Native
            },
            catalog: matches!(self, Self::Ruff | Self::Ty | Self::Clippy),
            preview: matches!(self, Self::Ruff),
            structured: true,
            probe_version: true,
        })
    }
    fn validate(&self, step: &Step, _restricted: bool) -> Result<()> {
        ensure!(step.settings.timeout > 0, "timeout must be positive");
        match self {
            Self::BunFmt | Self::BunLint => ensure!(
                step.settings.mode() == ConfigMode::Project,
                "Bun requires project mode"
            ),
            Self::Cargo | Self::Clippy => ensure!(
                step.directory.join("Cargo.toml").is_file(),
                "missing Cargo.toml"
            ),
            _ => {}
        }
        Ok(())
    }
    fn prepare(&self, c: &Context<'_>) -> Result<Vec<String>> {
        match self {
            Self::Ruff => Ok(crate::ruff::prepare(c.step, c.targets)),
            Self::Ty | Self::Cargo | Self::Clippy => {
                crate::native::prepare(c.step, c.work, c.targets)
            }
            Self::BunLint | Self::BunFmt => crate::bun::prepare(c.step, c.targets),
        }
    }
    fn parse(&self, c: &Context<'_>, out: Output) -> Result<Report> {
        match self {
            Self::Ruff => crate::ruff::parse(c.step, c.project, out),
            Self::Ty | Self::Cargo | Self::Clippy => {
                crate::native::parse(c.step, c.project, c.targets, out)
            }
            Self::BunLint | Self::BunFmt => crate::bun::parse(c.step, c.project, out),
        }
    }
}

pub(crate) fn execute_observed(
    adapter: &dyn ToolAdapter,
    ctx: &Context<'_>,
    recorded: &mut Vec<String>,
) -> Result<Report> {
    adapter.parse(ctx, invoke(adapter, ctx, recorded)?)
}

pub(crate) fn invoke(
    adapter: &dyn ToolAdapter,
    ctx: &Context<'_>,
    recorded: &mut Vec<String>,
) -> Result<Output> {
    adapter.validate(ctx.step, !ctx.targets.is_empty())?;
    let args = adapter.prepare(ctx)?;
    *recorded = crate::replay::arguments(ctx, &args);
    ctx.step.launch(ctx.work, Some(ctx.cache), &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_describes_all_builtin_scopes_and_catalogs() {
        let settings = Settings::default();
        for (name, scope, catalog) in [
            ("ruff", Scope::Native, true),
            ("ty", Scope::Native, true),
            ("cargo", Scope::Filter, false),
            ("clippy", Scope::Filter, true),
            ("bunfmt", Scope::Native, false),
            ("bunlint", Scope::Native, false),
        ] {
            let caps = resolve(name, &settings).unwrap().capabilities().unwrap();
            assert_eq!((caps.scope, caps.catalog), (scope, catalog));
            assert_eq!(caps.preview, name == "ruff");
        }
        assert!(resolve("missing", &settings).is_err());
    }

    #[test]
    fn custom_definitions_are_never_probed_for_versions() {
        let mut s = Settings::default();
        s.tools.insert(
            "test".into(),
            serde_json::json!({"executable":"demo","parser":{"format":"text"}}),
        );
        let caps = resolve("test", &s).unwrap().capabilities().unwrap();
        assert_eq!(caps.scope, Scope::Project);
        assert!(!caps.structured);
        assert!(!caps.probe_version);
    }
}
