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
    pub tool: String,
    pub elapsed_ms: u64,
    pub cache_directory: PathBuf,
    pub cache_nonempty: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Timings {
    pub setup_ms: u64,
    pub queue_ms: u64,
    pub doctor_ms: Option<u64>,
    pub steps: Vec<StepTime>,
    pub total_ms: u64,
}
fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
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
pub fn execute(req: &Request) -> Result<Run> {
    execute_from(req, crate::outcome::Source::Cli)
}
pub fn execute_from(req: &Request, source: crate::outcome::Source) -> Result<Run> {
    let started = Instant::now();
    req.comparison.validate()?;
    let project = req.project.canonicalize()?;
    let root = home()?;
    ensure!(project.is_dir(), "invalid project");
    storage(&project, &root)?;
    let guard = store::location_guard(&root, false)?;
    let settings = Settings::load_locked(&root)?;
    let mut plan = plan::build(req, &settings)?;
    if req.comparison.save_as.is_some() || req.comparison.compare.is_some() {
        ensure!(
            !plan.iter().any(|s| s.settings.project_mode),
            "external project settings cannot be compared"
        );
    }
    let mut targets = vec![];
    for target in &req.path {
        let path = project.join(target).canonicalize()?;
        ensure!(path.starts_with(&project), "target outside project");
        targets.push(path.to_string_lossy().into_owned());
    }
    let temp = settings.directory(&root, "temporary")?;
    storage(&project, &temp)?;
    let db = store::open(&root, &project, &settings)?;
    let mut timings = Timings {
        setup_ms: elapsed(started),
        ..Default::default()
    };
    let queued = Instant::now();
    let job = crate::jobs::Job::start(&db, &root, &project, source)?;
    timings.queue_ms = elapsed(queued);
    drop(guard);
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
            &project,
            &temp,
            &req.git,
            settings.paths.get("git").map(String::as_str),
        )?;
        plan.retain(|step| {
            !scope
                .targets(&step.tool, settings.tools.contains_key(&step.tool))
                .is_empty()
        });
        ensure!(!plan.is_empty(), "no matching tools for changed files");
        targets = scope
            .files
            .iter()
            .map(|p| project.join(p).display().to_string())
            .collect();
        Some(scope)
    } else {
        None
    };
    if !req.no_doctor {
        let probe = Instant::now();
        crate::doctor::inspect(&mut plan, &settings, &project)?;
        timings.doctor_ms = Some(elapsed(probe));
    }
    let cache = settings.directory(&root, "cache")?;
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
    crate::maintenance::log(&root, "application", "check started");
    let mut reports = vec![];
    for step in &plan {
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
        let step_start = Instant::now();
        let lease = crate::maintenance::Cache::for_tool(&project, &cache, &step.tool)?;
        let cache_nonempty = fs::read_dir(&lease.path)?.next().transpose()?.is_some();
        let check_root = selection
            .as_ref()
            .map_or(project.as_path(), |scope| scope.root.as_path());
        let mut actual = step.clone();
        let selected;
        let step_targets = if let Some(scope) = &selection {
            actual.directory = check_root
                .join(step.directory.strip_prefix(&project)?)
                .canonicalize()?;
            ensure!(
                actual.directory.starts_with(check_root),
                "invalid snapshot directory"
            );
            selected = scope.targets(&step.tool, settings.tools.contains_key(&step.tool));
            &selected
        } else {
            &targets
        };
        let res = run_step(
            &actual,
            &temp,
            check_root,
            step_targets,
            &settings,
            &lease.path,
        );
        let mut report = res.unwrap_or_else(|e| Report {
            tool: step.tool.clone(),
            status: StepStatus::failure(&e),
            stderr: format!("{e:#}"),
            original: String::new(),
            findings: vec![],
        });
        if let Some(scope) = &selection {
            scope.filter(&mut report);
        }
        crate::fingerprint::capture(check_root, &mut report.findings);
        timings.steps.push(StepTime {
            tool: step.tool.clone(),
            elapsed_ms: elapsed(step_start),
            cache_directory: lease.path.clone(),
            cache_nonempty,
        });
        let stop = report.status == StepStatus::Cancelled
            || (!report.status.complete() && step.settings.stop_on_error)
            || (report.status == StepStatus::Findings
                && step.settings.stop_on_findings
                && crate::history::has_active(&db, &project.to_string_lossy(), &report)?);
        crate::maintenance::log(
            &root,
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
    timings.total_ms = elapsed(started);
    let mut run = Run {
        timings: Some(timings),
        git_scope: selection
            .as_ref()
            .map(|scope| serde_json::json!({"options":req.git,"ranges":scope.lines})),
        id: 0,
        targets,
        compared_to: None,
        resolved: vec![],
        warning,
        project: project.display().to_string(),
        plan,
        reports,
    };
    crate::history::record_with(&db, &mut run, &settings, &req.comparison)?;
    if crate::maintenance::prune(&root, &settings).is_err() {
        crate::maintenance::log(&root, "errors", "cache cleanup failed")
    }
    Ok(run)
}
fn run_step(
    step: &Step,
    temp: &Path,
    project: &Path,
    targets: &[String],
    settings: &Settings,
    cache: &Path,
) -> Result<Report> {
    ensure!(
        step.executable.is_absolute() && step.executable.is_file(),
        "missing tool {}",
        step.tool
    );

    let work = crate::workspace::Workspace::create(temp)?;
    let adapter = crate::adapters::resolve(&step.tool, settings)?;
    crate::adapters::execute(
        adapter.as_ref(),
        &crate::adapters::Context {
            step,
            project,
            work: work.path(),
            cache,
            targets,
            settings,
        },
    )
}
