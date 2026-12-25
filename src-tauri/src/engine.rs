use crate::diagnostics::{self, Finding};
use crate::outcome::StepStatus;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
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
pub struct Run {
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
    let project = req.project.canonicalize()?;
    let root = home()?;
    ensure!(project.is_dir(), "invalid project");
    storage(&project, &root)?;
    let guard = store::location_guard(&root, false)?;
    let settings = Settings::load_locked(&root)?;
    let mut plan = plan::build(req, &settings)?;
    let mut targets = vec![];
    for target in &req.path {
        let path = project.join(target).canonicalize()?;
        ensure!(path.starts_with(&project), "target outside project");
        targets.push(path.to_string_lossy().into_owned());
    }
    let temp = settings.directory(&root, "temporary")?;
    storage(&project, &temp)?;
    let db = store::open(&root, &project, &settings)?;
    let job = crate::jobs::Job::start(&db, &root, &project, source)?;
    drop(guard);
    if !req.no_doctor {
        crate::doctor::inspect(&mut plan, &settings, &project)?;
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
        let lease = crate::maintenance::Cache::for_tool(&project, &cache, &step.tool)?;
        let res = run_step(step, &temp, &project, &targets, &settings, &lease.path);
        let report = res.unwrap_or_else(|e| Report {
            tool: step.tool.clone(),
            status: StepStatus::failure(&e),
            stderr: format!("{e:#}"),
            original: String::new(),
            findings: vec![],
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
    let mut run = Run {
        id: 0,
        targets,
        compared_to: None,
        resolved: vec![],
        warning,
        project: project.display().to_string(),
        plan,
        reports,
    };
    crate::history::record(&db, &mut run, &settings)?;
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
    if let Some(value) = settings.tools.get(&step.tool) {
        let tool: crate::custom::Tool = serde_json::from_value(value.clone())?;
        return tool.run(step, project, work.path(), targets, settings, cache);
    }
    if matches!(step.tool.as_str(), "cargo" | "clippy" | "ty") {
        return crate::native::run(step, work.path(), project, targets, cache);
    }
    if matches!(step.tool.as_str(), "bunlint" | "bunfmt") {
        ensure!(
            step.settings.mode() == crate::outcome::ConfigMode::Project,
            "Bun requires project mode"
        );
        return crate::bun::run(step, work.path(), project, targets, cache);
    }
    ensure!(step.tool == "ruff", "unsupported tool");
    let p = &step.settings;
    let mut args = vec![
        "check".to_string(),
        "--no-fix".into(),
        "--output-format=json".into(),
    ];
    if p.mode() == crate::outcome::ConfigMode::Burnish {
        args.push("--isolated".into());
        if !p.rules.is_empty() {
            args.push(format!("--select={}", p.rules.join(",")))
        }
        if !p.ignore.is_empty() {
            args.push(format!("--ignore={}", p.ignore.join(",")))
        }
        if p.preview {
            args.extend([
                "--preview".into(),
                "--config=lint.explicit-preview-rules=true".into(),
            ])
        }
    }
    args.push("--".into());
    args.extend_from_slice(targets);
    if targets.is_empty() {
        args.push(".".into())
    }
    let output = step.launch(work.path(), Some(cache), &args)?;
    let original = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let mut report = Report {
        tool: step.tool.clone(),
        original,
        stderr,
        status: StepStatus::Failed,
        findings: vec![],
    };
    if matches!(output.status.code(), Some(0 | 1)) {
        match diagnostics::ruff(&report.original, project) {
            Ok(rows) if output.status.success() == rows.is_empty() => {
                report.status = if rows.is_empty() {
                    StepStatus::Passed
                } else {
                    StepStatus::Findings
                };
                report.findings = rows
            }
            _ => report.status = StepStatus::ParseFailed,
        }
    }
    Ok(report)
}
