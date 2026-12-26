//! Rebuild the check from declarative settings. Never replay a stored command.
mod context;
mod diff;
use crate::{
    engine::{self, Run},
    history,
    incremental::digest,
    plan::{self, Request, Step},
    settings::Settings,
};
use anyhow::{Context, Result, ensure};
pub use context::Snapshot;
pub(crate) use context::{Paths, arguments, capture};
pub use diff::{Difference, Field};
use serde::Serialize;
use std::path::Path;

// All executable paths, runners, custom definitions, variables and trust come from live settings.
pub(crate) fn build(
    req: &Request,
    s: &Settings,
    root: &Path,
    saved: Option<&[Step]>,
) -> Result<Vec<Step>> {
    let Some(old) = saved else {
        return plan::build_in(req, s, root);
    };
    let mut local = s.clone();
    let mut input = req.clone();
    let name = "__burnish_replay__".to_owned();
    input.profile = Some(name.clone());
    let project = local
        .projects
        .entry(req.project.display().to_string())
        .or_default();
    project
        .profiles
        .insert(name, old.iter().map(|s| s.preset.clone()).collect());
    for step in old {
        let mut effective = step.settings.clone();
        effective.parent.clear();
        local.presets.insert(step.preset.clone(), effective);
    }
    let mut steps = plan::build_in(&input, &local, root)?;
    ensure!(steps.len() == old.len(), "invalid saved plan");
    for (step, prior) in steps.iter_mut().zip(old) {
        ensure!(
            step.tool == prior.tool && step.settings.directory == prior.settings.directory,
            "saved tool or directory changed"
        );
        step.settings.parent.clone_from(&prior.settings.parent);
        step.rule_sources.clone_from(&prior.rule_sources);
        step.profile.clone_from(&prior.profile);
        step.profile_source.clone_from(&prior.profile_source);
        step.definition_source.clone_from(&prior.definition_source);
        step.web_scope.clone_from(&prior.web_scope);
    }
    Ok(steps)
}

#[derive(Serialize)]
pub struct Preview {
    id: i64,
    saved: bool,
    request: Request,
    pub differences: Vec<Difference>,
    pub legacy: bool,
    changed_commands: Vec<String>,
    #[serde(skip)]
    previous: Run,
    #[serde(skip)]
    identity: String,
    #[serde(skip)]
    environment: String,
}

fn identity(plan: &[Step], root: &Path) -> Result<String> {
    let mut normalized = plan.to_vec();
    for s in &mut normalized {
        s.directory = s.directory.strip_prefix(root)?.into();
        s.candidates.clear();
    }
    Ok(digest(&serde_json::to_vec(&normalized)?))
}

fn environment(snapshot: &Snapshot, plan: &[Step], targets: &[String]) -> Result<String> {
    let versions = plan
        .iter()
        .map(|s| (&s.tool, &s.version, &s.catalog))
        .collect::<Vec<_>>();
    Ok(digest(&serde_json::to_vec(&(
        versions,
        &snapshot.rules,
        &snapshot.runtimes,
        &snapshot.git,
        &snapshot.cache,
        &snapshot.temporary,
        targets,
    ))?))
}

impl Preview {
    pub fn request(&self) -> &Request {
        &self.request
    }
    pub fn changed_commands(&self) -> &[String] {
        &self.changed_commands
    }
    pub fn changes(&self) -> usize {
        self.differences.iter().filter(|r| r.changed()).count()
    }
    pub(crate) fn saved_plan(&self) -> Option<&[Step]> {
        self.saved.then_some(&self.previous.plan)
    }
    pub(crate) fn validate_source(&self, db: &rusqlite::Connection) -> Result<()> {
        let (source, _) = crate::run_store::metadata(db, self.id)?;
        ensure!(
            source.project == self.previous.project
                && serde_json::to_vec(&source)? == serde_json::to_vec(&self.previous)?,
            "history changed; refresh replay"
        );
        ensure!(
            self.request.project.canonicalize()? == self.request.project,
            "project moved"
        );
        Ok(())
    }
    pub(crate) fn check_plan(&self, plan: &[Step], root: &Path) -> Result<()> {
        ensure!(
            self.identity == identity(plan, root)?,
            "command or settings changed; refresh replay"
        );
        Ok(())
    }
    pub(crate) fn check_environment(
        &self,
        snapshot: &Snapshot,
        plan: &[Step],
        targets: &[String],
    ) -> Result<()> {
        ensure!(
            self.environment == environment(snapshot, plan, targets)?,
            "environment or scope changed; refresh replay"
        );
        Ok(())
    }
    pub fn execute(
        &self,
        accept_commands: bool,
        source: crate::outcome::Source,
        registered: impl FnOnce(i64),
        progress: &dyn Fn(engine::Progress<'_>),
    ) -> Result<Run> {
        ensure!(
            self.changed_commands.is_empty() || accept_commands,
            "review changed custom commands first"
        );
        engine::execute_inner(&self.request, source, registered, progress, Some(self))
    }
}

fn input(old: &Run, meta: &serde_json::Value, saved: bool) -> Result<Request> {
    ensure!(
        old.git_scope
            .as_ref()
            .is_none_or(|g| g.get("reference").is_none()),
        "reference run; replay its review instead"
    );
    let mut request = if let Some(snapshot) = &old.snapshot {
        snapshot.request.clone()
    } else {
        ensure!(!saved, "no saved settings for this run");
        let git: crate::git_scope::GitOptions = match &old.git_scope {
            Some(v) => serde_json::from_value(v["options"].clone())?,
            None => Default::default(),
        };
        Request {
            level: meta["level"].as_str().unwrap_or("standard").into(),
            tool: meta["tool"].as_str().map(str::to_owned),
            profile: meta["profile"].as_str().map(str::to_owned),
            path: if git.active() {
                vec![]
            } else {
                old.targets.iter().map(Into::into).collect()
            },
            git,
            ..Default::default()
        }
    };
    request.project = old.project.clone().into();
    ensure!(
        request.project.is_absolute() && request.project.canonicalize()? == request.project,
        "project moved"
    );
    request.comparison.save_as = None;
    if request.comparison.compare.is_some() {
        request.comparison.compare = Some(
            old.compared_to
                .context("missing comparison run")?
                .to_string(),
        );
        request.comparison.session = None;
    }
    request.comparison.validate()?;
    request.policy.clone().prepare(&mut request)?;
    Ok(request)
}

pub fn preview(id: i64, saved: bool) -> Result<Preview> {
    preview_with_policy(id, saved, &crate::quality::Policy::default())
}

pub fn preview_with_policy(
    id: i64,
    saved: bool,
    policy: &crate::quality::Policy,
) -> Result<Preview> {
    let (previous, meta) = crate::run_store::metadata(&*history::connection()?, id)?;
    let mut request = input(&previous, &meta, saved)?;
    if policy.enabled() {
        policy.prepare(&mut request)?;
    }
    let project = &request.project;
    let home = engine::home()?;
    engine::validate_storage(project, &home)?;
    let settings = Settings::load(&home)?;
    let temp = settings.directory(&home, "temporary")?;
    engine::storage(project, &temp)?;
    let cache = settings.directory(&home, "cache")?;
    let (selection, targets) = engine::scope(&request, project, &temp, &settings)?;
    let root = selection.as_ref().map_or(project.as_path(), |s| &s.root);
    let mut plan = engine::checked_plan(
        &request,
        &settings,
        root,
        selection.as_ref(),
        saved.then_some(&previous.plan),
    )?;
    let identity = identity(&plan, root)?;
    let mut changed_commands = vec![];
    for step in &plan {
        if let Some(value) = settings.tools.get(&step.tool) {
            let command: crate::custom::Tool = serde_json::from_value(value.clone())?;
            ensure!(command.trusted, "untrusted tool: {}", step.tool);
            command.validate_variables(&settings, project)?;
            if !previous.plan.iter().any(|p| {
                p.tool == step.tool
                    && p.executable == step.executable
                    && p.revision == step.revision
                    && p.launcher == step.launcher
                    && p.runner == step.runner
                    && p.profile == step.profile
                    && p.directory.strip_prefix(project).ok()
                        == step.directory.strip_prefix(root).ok()
            }) {
                changed_commands.push(step.tool.clone());
            }
        }
    }
    if request.no_doctor {
        plan::doctor(&plan, &settings)?;
    } else {
        crate::doctor::preflight(
            &mut plan,
            &settings,
            project,
            (settings.cache_mb > 0).then_some(cache.as_path()),
        )?;
    }
    let now = capture(
        &request,
        &plan,
        Paths {
            project,
            root,
            temp: &temp,
            cache: &cache,
        },
        &settings,
        None,
    );
    let environment = environment(&now, &plan, &targets)?;
    let differences = diff::compare(&previous, &now, &plan, &targets);
    Ok(Preview {
        id,
        saved,
        request,
        legacy: previous.snapshot.is_none(),
        differences,
        changed_commands,
        previous,
        identity,
        environment,
    })
}
