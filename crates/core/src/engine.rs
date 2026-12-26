use crate::diagnostics::Finding;
use crate::outcome::StepStatus;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Report {
    pub tool: String,
    pub status: StepStatus,
    pub original: String,
    pub stderr: String,
    pub findings: Vec<Finding>,
}

pub fn resolve(name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() {
        ensure!(path.is_file(), "missing executable: {name}");
        return Ok(path.to_owned());
    }
    ensure!(path.components().count() == 1, "use an absolute path");
    if name == "rustfmt"
        && let Some(binary) = crate::native::rust_bin("rustfmt")
    {
        return Ok(binary);
    }
    let paths = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&paths)
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from))
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .with_context(|| format!("tool unavailable: {name}"))
}
pub fn home() -> Result<PathBuf> {
    let root = env::var_os("BURNISH_HOME").map(PathBuf::from).unwrap_or(
        PathBuf::from(env::var_os("HOME").context("HOME missing")?).join(".config/.burnish"),
    );
    ensure!(root.is_absolute(), "use absolute BURNISH_HOME");
    Ok(root)
}
pub fn storage(project: &Path, path: &Path) -> Result<()> {
    validate_storage(project, path)?;
    fs::create_dir_all(path)?;
    Ok(())
}
pub fn validate_storage(project: &Path, path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path
                .components()
                .any(|x| x == std::path::Component::ParentDir),
        "invalid storage path"
    );
    let ancestor = path
        .ancestors()
        .find(|p| p.exists())
        .context("no storage volume")?;
    ensure!(
        !ancestor.canonicalize()?.starts_with(project),
        "storage inside project"
    );
    if path.exists() {
        ensure!(
            !project.starts_with(path.canonicalize()?),
            "storage contains the project"
        );
    }
    Ok(())
}
use crate::{
    plan::{self, Request, Step},
    settings::Settings,
    store,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepTime {
    #[serde(default)]
    pub reused: usize,
    pub tool: String,
    pub elapsed_ms: u64,
    pub cache_directory: PathBuf,
    pub cache_nonempty: bool,
    #[serde(default)]
    pub cache_bytes: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Timings {
    pub arguments: std::collections::BTreeMap<String, Vec<String>>,
    pub git_ms: u64,
    pub reference_ms: u64,
    pub history_ms: u64,
    pub cleanup_ms: u64,
    pub process_peak_bytes: Option<u64>,
    pub setup_ms: u64,
    pub queue_ms: u64,
    pub doctor_ms: Option<u64>,
    pub doctor_reused: usize,
    pub steps: Vec<StepTime>,
    pub total_ms: u64,
}
fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Box<crate::replay::Snapshot>>,
    #[serde(default)]
    pub timings: Option<Timings>,
    #[serde(default)]
    pub git_scope: Option<serde_json::Value>,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub compared_to: Option<i64>,
    #[serde(default)]
    pub resolved: Vec<Finding>,
    #[serde(default)]
    pub warning: String,
    pub id: i64,
    pub project: String,
    pub plan: Vec<Step>,
    pub reports: Vec<Report>,
}
pub(crate) fn scope(
    req: &Request,
    project: &Path,
    temp: &Path,
    settings: &Settings,
) -> Result<(Option<crate::git_scope::Selection>, Vec<String>)> {
    let mut targets = vec![];
    for target in &req.path {
        let path = project.join(target).canonicalize()?;
        ensure!(path.starts_with(project), "target outside project");
        targets.push(path.to_string_lossy().into_owned());
    }
    ensure!(
        !req.git.lines || req.git.active(),
        "--lines needs --staged, --changed or --since"
    );

    let selection = if req.git.active() {
        ensure!(
            req.path.is_empty(),
            "Git scope conflicts with explicit paths"
        );
        let scope = crate::git_scope::select(
            project,
            temp,
            &req.git,
            settings.paths.get("git").map(String::as_str),
        )?;
        targets = scope
            .files
            .iter()
            .map(|p| project.join(p).display().to_string())
            .collect();
        Some(scope)
    } else {
        None
    };
    Ok((selection, targets))
}

pub(crate) fn checked_plan(
    req: &Request,
    settings: &Settings,
    check_root: &Path,
    selection: Option<&crate::git_scope::Selection>,
    saved: Option<&[Step]>,
) -> Result<Vec<Step>> {
    let mut plan = crate::replay::build(req, settings, check_root, saved)?;
    if let Some(scope) = selection {
        plan.retain(|step| {
            !scope
                .targets(step, settings.tools.contains_key(&step.tool))
                .is_empty()
        });
        ensure!(!plan.is_empty(), "no matching tools for changed files");
    }
    if req.git.review || req.comparison.save_as.is_some() || req.comparison.compare.is_some() {
        ensure!(
            !plan.iter().any(|s| s.settings.project_mode),
            "external project settings cannot be compared"
        );
    }
    Ok(plan)
}

pub fn execute(req: &Request) -> Result<Run> {
    execute_from(req, crate::outcome::Source::Cli)
}
pub fn execute_from(req: &Request, source: crate::outcome::Source) -> Result<Run> {
    execute_with_progress(req, source, &|_| {})
}

/// A borrowed snapshot from the running worker. Do not block the worker in the callback.
pub struct Progress<'a> {
    pub baseline: bool,
    pub tool: &'a str,
    pub total: usize,
    pub completed: &'a [Report],
    pub timings: &'a [StepTime],
}

pub fn execute_with_progress(
    req: &Request,
    source: crate::outcome::Source,
    progress: &dyn Fn(Progress<'_>),
) -> Result<Run> {
    execute_tracked(req, source, |_| {}, progress)
}
/// Report the owned job id after registration, including time spent in the queue.
pub fn execute_tracked(
    req: &Request,
    source: crate::outcome::Source,
    registered: impl FnOnce(i64),
    progress: &dyn Fn(Progress<'_>),
) -> Result<Run> {
    execute_inner(req, source, registered, progress, None)
}

pub(crate) fn execute_inner(
    req: &Request,
    source: crate::outcome::Source,
    registered: impl FnOnce(i64),
    progress: &dyn Fn(Progress<'_>),
    replay: Option<&crate::replay::Preview>,
) -> Result<Run> {
    let started = Instant::now();
    req.comparison.validate()?;
    let project = req.project.canonicalize()?;
    let root = home()?;
    ensure!(project.is_dir(), "invalid project");
    storage(&project, &root)?;
    let guard = store::location_guard(&root, false)?;
    let settings = Settings::load_locked(&root)?;
    let temp = settings.directory(&root, "temporary")?;
    storage(&project, &temp)?;
    let db = store::open(&root, &project, &settings)?;
    let mut timings = Timings {
        setup_ms: elapsed(started),
        ..Default::default()
    };
    let queued = Instant::now();
    let job = crate::jobs::Job::start_notifying(&db, &root, &project, source, registered)?;
    timings.queue_ms = elapsed(queued);
    ensure!(
        req.project.canonicalize()? == project,
        "project changed while queued"
    );
    // Resolve project overrides against the same identity as the job, even for aliases.
    let canonical;
    let req = if req.project == project {
        req
    } else {
        canonical = Request {
            project: project.clone(),
            ..req.clone()
        };
        &canonical
    };
    let settings = if let Some(preview) = replay {
        preview.validate_source(&db)?;
        let live = Settings::load_locked(&root)?;
        ensure!(
            live.directory(&root, "temporary")? == temp && live.database == settings.database,
            "storage changed; refresh replay"
        );
        live
    } else {
        settings.after_queue(&root, &project)?
    };
    drop(guard);
    let git_start = Instant::now();
    let (selection, targets) = scope(req, &project, &temp, &settings)?;
    timings.git_ms = elapsed(git_start);
    let setup = Instant::now();
    let check_root = selection
        .as_ref()
        .map_or(project.as_path(), |scope| scope.root.as_path());
    let mut plan = checked_plan(
        req,
        &settings,
        check_root,
        selection.as_ref(),
        replay.and_then(|p| p.saved_plan()),
    )?;

    timings.setup_ms += elapsed(setup);
    let cache = settings.directory(&root, "cache")?;
    if let Some(preview) = replay {
        preview.check_plan(&plan, check_root)?;
    }
    if !req.no_doctor {
        let probe = Instant::now();
        timings.doctor_reused = crate::doctor::preflight(
            &mut plan,
            &settings,
            &project,
            (settings.cache_mb > 0).then_some(cache.as_path()),
        )?;
        timings.doctor_ms = Some(elapsed(probe));
    }
    let snapshot = crate::replay::capture(
        req,
        &plan,
        crate::replay::Paths {
            project: &project,
            root: check_root,
            temp: &temp,
            cache: &cache,
        },
        &settings,
        replay,
    );
    if let Some(preview) = replay {
        preview.check_environment(&snapshot, &plan, &targets)?;
    }
    let mut warning = plan
        .iter()
        .flat_map(|s| s.notes.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    if !settings.cache.is_empty() && cache != Path::new(&settings.cache) {
        warning.push_str(" External cache unavailable. Using local cache.")
    }
    if plan.iter().any(|step| {
        matches!(
            step.tool.as_str(),
            "bunlint" | "bunfmt" | "cargo" | "clippy"
        )
    }) {
        warning.push_str(" Bun and Cargo may use project settings.");
    }
    if !targets.is_empty()
        && plan
            .iter()
            .any(|step| matches!(step.tool.as_str(), "cargo" | "clippy"))
    {
        warning.push_str(" Cargo scans the project and filters diagnostics by path.");
    }
    let worker = Worker {
        progress,
        baseline: false,
        project: &project,
        root: &root,
        temp: &temp,
        cache: &cache,
        settings: &settings,
        job: &job,
        db: &db,
    };
    let reference = if req.git.review {
        ensure!(req.comparison.compare.is_none(), "choose one comparison");
        let git = selection.as_ref().context("review needs Git")?;
        let git_started = Instant::now();
        let before = git.reference(&project, &temp)?;
        timings.git_ms += elapsed(git_started);
        let mut base_plan = plan.clone();
        for step in &mut base_plan {
            step.directory = before.root.join(step.directory.strip_prefix(check_root)?);
            if !before
                .targets(step, settings.tools.contains_key(&step.tool))
                .is_empty()
            {
                step.directory = step.directory.canonicalize()?;
                ensure!(
                    step.directory.starts_with(&before.root),
                    "invalid base directory"
                );
            }
        }
        let mut base_times = Timings::default();
        let start = Instant::now();
        let reports = Worker {
            baseline: true,
            ..worker
        }
        .run(&mut base_plan, Some(&before), &[], false, &mut base_times)?;
        base_times.total_ms = elapsed(start);
        timings.reference_ms = base_times.total_ms;
        for step in &mut base_plan {
            step.restore_project(&before.root, &project)?;
        }
        ensure!(
            reports.iter().all(|r| r.status.complete()
                && (r.status != StepStatus::Findings || !r.findings.is_empty())),
            "reference check incomplete or unstructured: {}",
            reports
                .iter()
                .filter(|r| r.status != StepStatus::Passed)
                .map(|r| format!("{} {} {}", r.tool, r.status, r.stderr))
                .collect::<Vec<_>>()
                .join(" ")
        );
        Some(Run {
            snapshot: None,
            id: 0,
            timings: Some(base_times),
            git_scope: Some(serde_json::json!({"reference":git.base,"ranges":before.lines})),
            targets: before
                .files
                .iter()
                .map(|v| project.join(v).display().to_string())
                .collect(),
            compared_to: None,
            resolved: vec![],
            warning: String::new(),
            project: project.display().to_string(),
            plan: base_plan,
            reports,
        })
    } else {
        None
    };
    let reports = worker.run(
        &mut plan,
        selection.as_ref(),
        &targets,
        req.incremental,
        &mut timings,
    )?;
    for step in &mut plan {
        step.restore_project(check_root, &project)?;
    }
    timings.total_ms = elapsed(started);
    let mut run = Run {
        snapshot: Some(Box::new(snapshot)),
        timings: Some(timings),
        git_scope: selection.as_ref().map(|scope| {
            let mut meta = serde_json::json!({"options":req.git,"ranges":scope.lines});
            if req.git.review {
                meta["base"] = scope.base.clone().into();
            }
            meta
        }),
        id: 0,
        targets,
        compared_to: None,
        resolved: vec![],
        warning,
        project: project.display().to_string(),
        plan,
        reports,
    };
    let saving = Instant::now();
    crate::history::record_with(&db, &mut run, &settings, &req.comparison, reference)?;
    let t = run.timings.as_mut().context("missing timings")?;
    t.history_ms = elapsed(saving);
    let cleaning = Instant::now();
    if crate::maintenance::prune(&root, &settings, &t.steps).is_err() {
        crate::maintenance::log(&root, "errors", "cache cleanup failed")
    }
    t.cleanup_ms = elapsed(cleaning);
    t.total_ms = elapsed(started);
    #[cfg(target_os = "macos")]
    {
        use nix::sys::resource::{UsageWho, getrusage};
        t.process_peak_bytes = getrusage(UsageWho::RUSAGE_SELF)
            .ok()
            .map(|u| u.max_rss() as u64);
    }
    // A post-commit telemetry failure cannot invalidate the saved result.
    if db
        .execute(
            "UPDATE runs SET body=json_set(body,'$.timings',json(?),'$.level',?,'$.profile',?,'$.tool',?) WHERE id=?",
            rusqlite::params![serde_json::to_string(t)?, req.level, req.profile, req.tool, run.id],
        )
        .is_err()
    {
        crate::maintenance::log(&root, "errors", "timing update failed");
    }
    Ok(run)
}

mod preview;
pub use preview::preview_preset;
struct Worker<'a> {
    progress: &'a dyn Fn(Progress<'_>),
    baseline: bool,
    project: &'a Path,
    root: &'a Path,
    temp: &'a Path,
    cache: &'a Path,
    settings: &'a Settings,
    job: &'a crate::jobs::Job<'a>,
    db: &'a rusqlite::Connection,
}
impl Worker<'_> {
    fn run(
        &self,
        plan: &mut [Step],
        selection: Option<&crate::git_scope::Selection>,
        targets: &[String],
        incremental: bool,
        timings: &mut Timings,
    ) -> Result<Vec<Report>> {
        let Self {
            progress,
            baseline,
            project,
            root,
            temp,
            cache,
            settings,
            job,
            db,
        } = *self;
        let check_root = selection.map_or(project, |s| s.root.as_path());
        crate::maintenance::log(root, "application", "check started");
        let mut reports = vec![];
        let total = plan.len();
        for step in plan.iter_mut() {
            if let Err(e) = job.step(&step.tool) {
                reports.push(Report {
                    tool: step.tool.clone(),
                    status: StepStatus::Cancelled,
                    stderr: e.to_string(),
                    original: String::new(),
                    findings: vec![],
                });
                break;
            }
            progress(Progress {
                baseline,
                tool: &step.tool,
                total,
                completed: &reports,
                timings: &timings.steps,
            });
            let step_start = Instant::now();
            let lease = crate::maintenance::Cache::for_tool(project, cache, &step.tool)?;
            let cache_nonempty = fs::read_dir(&lease.path)?.next().transpose()?.is_some();
            let selected;
            let step_targets = if let Some(scope) = selection {
                selected = scope.targets(step, settings.tools.contains_key(&step.tool));
                &selected
            } else {
                targets
            };
            if selection.is_some() && step_targets.is_empty() {
                reports.push(Report {
                    tool: step.tool.clone(),
                    status: StepStatus::Passed,
                    original: String::new(),
                    stderr: String::new(),
                    findings: vec![],
                });
                continue;
            }
            let mut reused = 0;
            let res = (|| -> Result<Report> {
                ensure!(
                    step.executable.is_absolute() && step.executable.is_file(),
                    "missing tool {}",
                    step.tool
                );
                let work = crate::workspace::Workspace::create(temp)?;
                let ctx = crate::adapters::Context {
                    step,
                    project: check_root,
                    identity: project,
                    work: work.path(),
                    cache: &lease.path,
                    targets: step_targets,
                    settings,
                };
                let adapter = crate::adapters::resolve(&step.tool, settings)?;
                let recorded = timings.arguments.entry(step.tool.clone()).or_default();
                if incremental && step.tool == "ruff" && !settings.tools.contains_key("ruff") {
                    adapter.validate(step, !step_targets.is_empty())?;
                    crate::incremental::run(&ctx, &mut reused, recorded)
                } else {
                    crate::adapters::execute_observed(adapter.as_ref(), &ctx, recorded)
                }
            })();
            let mut report = res.unwrap_or_else(|e| Report {
                tool: step.tool.clone(),
                status: StepStatus::failure(&e),
                stderr: format!("{e:#}"),
                original: String::new(),
                findings: vec![],
            });
            if let Some(scope) = selection {
                scope.filter(&mut report);
            }
            crate::fingerprint::capture(check_root, &mut report.findings, &mut step.source_hashes);
            timings.steps.push(StepTime {
                reused,
                tool: step.tool.clone(),
                elapsed_ms: elapsed(step_start),
                cache_directory: lease.path.clone(),
                cache_nonempty,
                cache_bytes: crate::maintenance::bytes(&lease.path),
            });
            let stop = report.status == StepStatus::Cancelled
                || (!report.status.complete() && step.settings.stop_on_error)
                || (report.status == StepStatus::Findings
                    && step.settings.stop_on_findings
                    && crate::history::has_active(db, &project.to_string_lossy(), &report)?);
            crate::maintenance::log(
                root,
                if report.status.complete() {
                    "runner"
                } else {
                    "errors"
                },
                report.status.as_str(),
            );
            reports.push(report);
            if stop {
                break;
            }
        }
        for step in plan.iter().skip(reports.len()) {
            reports.push(Report {
                tool: step.tool.clone(),
                status: StepStatus::Skipped,
                stderr: String::new(),
                original: String::new(),
                findings: vec![],
            });
        }

        Ok(reports)
    }
}
