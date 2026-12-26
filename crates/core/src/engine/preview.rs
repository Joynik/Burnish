//! Preset drafts use a transient single-step profile and disposable tool caches.
use super::{Request, Run, Settings, Timings, Worker, home, plan, storage, store};
use crate::{
    coverage, doctor, exclusions, fingerprint, jobs::Job, outcome::Source, packs, quality,
    settings::Preset, workspace::Workspace,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(serde::Deserialize)]
pub struct Draft {
    name: String,
    candidate: Preset,
    project: Option<PathBuf>,
    execute: bool,
}

pub fn preview_preset(draft: Draft) -> Result<Value> {
    let root = home()?;
    let guard = store::location_guard(&root, false)?;
    let mut settings = Settings::load_locked(&root)?;
    let name = draft.name;
    let tool = name.split('-').next().context("unknown preset")?;
    let previous = settings.preset(&name)?;
    let affected = |steps: &Vec<String>| {
        steps
            .iter()
            .any(|key| key == &name || settings.presets.get(key).is_some_and(|p| p.parent == name))
    };
    let mut profiles = BTreeSet::new();
    let mut projects = BTreeSet::new();
    for (id, steps) in &settings.profiles {
        if affected(steps) {
            profiles.insert(id.clone());
        }
    }
    for (path, p) in &settings.projects {
        for (id, steps) in &p.profiles {
            if affected(steps) {
                profiles.insert(format!("{path} · {id}"));
                projects.insert(path.clone());
            }
        }
        let bindings = settings
            .levels
            .iter()
            .filter(|(level, _)| !p.levels.contains_key(*level))
            .chain(&p.levels);
        if bindings.into_iter().any(|(_, id)| {
            p.profiles
                .get(id)
                .or_else(|| settings.profiles.get(id))
                .is_some_and(affected)
        }) {
            projects.insert(path.clone());
        }
    }
    let old = settings
        .presets
        .insert(name.clone(), draft.candidate)
        .context("missing original")?;
    let next = settings.preset(&name)?;
    let mut impact = json!({"profiles":profiles,"projects":projects});
    if matches!(tool, "ruff" | "ty" | "clippy") && !previous.project_mode && !next.project_mode {
        let catalog = packs::read(&root, tool)?;
        let rows = catalog["rules"]
            .as_array()
            .context("missing catalog rules")?;
        let before = coverage::selected(tool, &previous, rows);
        let after = coverage::selected(tool, &next, rows);
        impact["added"] = json!(after.difference(&before).collect::<Vec<_>>());
        impact["removed"] = json!(before.difference(&after).collect::<Vec<_>>());
        impact["missing"] = json!(coverage::inspect(tool, &next, rows, true).missing);
    }
    if !draft.execute {
        return Ok(impact);
    }
    let path = draft.project.context("select a project")?;
    let project = path.canonicalize()?;
    ensure!(
        project.is_dir()
            && settings
                .projects
                .keys()
                .any(|p| std::path::Path::new(p) == project),
        "select a registered project"
    );
    storage(&project, &root)?;
    let temp = settings.directory(&root, "temporary")?;
    storage(&project, &temp)?;
    let db = store::open(&root, &project, &settings)?;
    let job = Job::start(&db, &root, &project, Source::Desktop)?;
    let candidate = settings
        .presets
        .insert(name.clone(), old)
        .context("missing draft")?;
    settings = settings.after_queue(&root, &project)?;
    drop(guard);
    let profile = "__burnish_preview__".to_owned();
    settings
        .profiles
        .insert(profile.clone(), vec![name.clone()]);
    if let Some(p) = settings
        .projects
        .get_mut(project.to_string_lossy().as_ref())
    {
        p.profiles.remove(&profile);
    }
    let request = Request {
        project: project.clone(),
        profile: Some(profile),
        ..Default::default()
    };
    let trial = |settings: &Settings| -> Result<Run> {
        let mut plan = if settings.preset(&name)?.disabled {
            vec![]
        } else {
            plan::build(&request, settings)?
        };
        let cache = Workspace::create(&temp)?;
        let worker = Worker {
            progress: &|_| {},
            baseline: false,
            project: &project,
            root: &root,
            temp: &temp,
            cache: cache.path(),
            settings,
            db: &db,
            job: &job,
        };
        let reports = if plan.is_empty() {
            vec![]
        } else {
            doctor::inspect(&mut plan, settings, &project)?;
            worker.run(&mut plan, None, &[], false, &mut Timings::default())?
        };
        let run = Run {
            snapshot: None,
            id: 0,
            project: project.display().to_string(),
            plan,
            reports,
            targets: vec![],
            timings: None,
            git_scope: None,
            compared_to: None,
            resolved: vec![],
            warning: String::new(),
        };
        ensure!(
            quality::structured(&run),
            "incomplete or unstructured preset preview: {}",
            run.reports
                .first()
                .map(|r| r.stderr.as_str())
                .unwrap_or_default()
        );
        Ok(run)
    };
    let mut before = trial(&settings)?;
    settings.presets.insert(name.clone(), candidate);
    let mut after = trial(&settings)?;
    let tx = db.unchecked_transaction()?;
    for (k, run) in [("before", &mut before), ("after", &mut after)] {
        exclusions::apply(&tx, run, false)?;
        impact[k] = json!(
            run.reports
                .iter()
                .flat_map(|r| &r.findings)
                .filter(|f| !f.excluded)
                .count()
        );
    }
    fingerprint::compare(&mut after, before);
    impact["quality"] = json!(quality::Policy::default().evaluate(&after));
    impact["sample"] = json!(
        after
            .reports
            .iter()
            .flat_map(|r| &r.findings)
            .chain(&after.resolved)
            .filter(|f| !f.excluded && f.change != crate::outcome::Change::Existing)
            .take(20)
            .map(|f| (f.change, f.compact()))
            .collect::<Vec<_>>()
    );
    Ok(impact)
}
