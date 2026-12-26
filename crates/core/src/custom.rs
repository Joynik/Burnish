use crate::cases::{Event, Sample};
use crate::outcome::StepStatus;
use crate::{engine::Report, parser::Parser, plan::Step, settings::Settings};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Native,
    Filter,
    Project,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tool {
    pub executable: String,
    pub args: Vec<String>,
    pub scope: Option<Scope>,
    pub parser: Parser,
    pub trusted: bool,
    pub config: String,
    pub extension: String,
    pub stream: String,
    pub findings: Vec<i32>,
    pub variables: BTreeMap<String, String>,
}
fn variable_pattern() -> &'static regex::Regex {
    static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\{([a-zA-Z_][a-zA-Z_0-9]*)\}").expect("static variable pattern")
    });
    &PATTERN
}
impl Tool {
    pub fn validate_variables(&self, s: &Settings, project: &Path) -> Result<()> {
        let local = s.projects.get(project.to_string_lossy().as_ref());
        for value in self
            .args
            .iter()
            .filter(|a| a.as_str() != "{target}")
            .chain([&self.config])
        {
            for m in variable_pattern().captures_iter(value) {
                let name = &m[1];
                ensure!(
                    matches!(
                        name,
                        "config" | "temp" | "cache" | "project" | "venv" | "python" | "profile"
                    ) || self.variables.contains_key(name)
                        || s.variables.contains_key(name)
                        || local.is_some_and(|l| l.variables.contains_key(name)),
                    "unknown variable {name}"
                );
            }
        }
        Ok(())
    }
    pub(crate) fn scope_for(&self, restricted: bool) -> Result<Scope> {
        let target = self.args.iter().any(|a| a == "{target}");
        let scope = self.scope.unwrap_or(if target {
            Scope::Native
        } else {
            Scope::Project
        });
        match scope {
            Scope::Native => ensure!(
                target,
                "native scope requires a standalone {{target}} argument"
            ),
            Scope::Filter => ensure!(
                self.parser.format != "text",
                "filtered scope requires structured output with file paths"
            ),
            Scope::Project => ensure!(!restricted, "this tool only supports whole-project checks"),
        }
        Ok(scope)
    }
}
impl crate::adapters::ToolAdapter for Tool {
    fn capabilities(&self) -> Result<crate::adapters::Capabilities> {
        Ok(crate::adapters::Capabilities {
            scope: self.scope_for(false)?,
            catalog: false,
            preview: false,
            structured: self.parser.format != "text",
            probe_version: false,
        })
    }
    fn validate(&self, step: &Step, restricted: bool) -> Result<()> {
        ensure!(step.settings.timeout > 0, "timeout must be positive");
        self.scope_for(restricted)?;
        ensure!(self.trusted, "review and trust the tool before use");
        ensure!(
            matches!(self.extension.as_str(), "" | "toml" | "json" | "yaml"),
            "unsupported config type"
        );
        Ok(())
    }
    fn prepare(&self, ctx: &crate::adapters::Context<'_>) -> Result<Vec<String>> {
        let (step, project, work, targets, s, cache) = (
            ctx.step,
            ctx.project,
            ctx.work,
            ctx.targets,
            ctx.settings,
            ctx.cache,
        );
        let scope = self.scope_for(!targets.is_empty())?;
        let file = work.join(format!("config.{}", self.extension));
        let mut vars = s.variables.clone();
        if let Some(local) = s.projects.get(ctx.identity.to_string_lossy().as_ref()) {
            vars.extend(local.variables.clone())
        }
        vars.extend(self.variables.clone());
        for (key, path) in [
            ("config", file.clone()),
            ("temp", work.join("tmp")),
            ("cache", cache.to_path_buf()),
            ("project", project.into()),
            ("venv", project.join(".venv")),
            ("python", project.join(".venv/bin/python")),
        ] {
            vars.insert(key.into(), path.display().to_string());
        }
        vars.insert("profile".into(), step.profile.clone());
        let re = variable_pattern();
        let expand = |text: &str| -> Result<String> {
            for m in re.captures_iter(text) {
                ensure!(vars.contains_key(&m[1]), "unknown variable {}", &m[1])
            }
            Ok(re
                .replace_all(text, |m: &regex::Captures| vars[&m[1]].clone())
                .into_owned())
        };
        if !self.config.is_empty() {
            fs::write(&file, expand(&self.config)?)?
        }
        let mut args = vec![];
        for arg in &self.args {
            if arg == "{target}" {
                if scope != Scope::Native || targets.is_empty() {
                    args.push(step.directory.display().to_string())
                } else {
                    args.extend_from_slice(targets)
                }
            } else {
                args.push(expand(arg)?)
            }
        }
        Ok(args)
    }
    fn parse(
        &self,
        ctx: &crate::adapters::Context<'_>,
        out: std::process::Output,
    ) -> Result<Report> {
        self.interpret(
            &ctx.step.tool,
            ctx.project,
            &ctx.step.directory,
            ctx.targets,
            Sample::from_output(out)?,
        )
    }
}

impl Tool {
    pub(crate) fn interpret(
        &self,
        tool: &str,
        project: &Path,
        directory: &Path,
        targets: &[String],
        sample: Sample,
    ) -> Result<Report> {
        let scope = self.scope_for(!targets.is_empty())?;
        let filter = scope == Scope::Filter && !targets.is_empty();
        let mut report = Report {
            tool: tool.into(),
            original: sample.stdout,
            stderr: sample.stderr,
            status: StepStatus::Failed,
            findings: vec![],
        };
        let Event::Exit(code) = sample.event else {
            report.status = StepStatus::TimedOut;
            return Ok(report);
        };
        let code = i32::from(code);
        if code == 0 || self.findings.contains(&code) {
            let raw = if self.stream == "stderr" {
                &report.stderr
            } else {
                &report.original
            };
            match self.parser.parse_in(raw, tool, project, directory) {
                Ok((mut rows, n)) => {
                    let had_rows = !rows.is_empty();
                    if filter {
                        if rows.iter().any(|f| f.file.is_empty()) {
                            report.status = StepStatus::ParseFailed;
                            report
                                .stderr
                                .push_str("\ncannot filter diagnostics without file paths");
                            return Ok(report);
                        }
                        rows.retain(|f| {
                            targets
                                .iter()
                                .any(|path| project.join(&f.file).starts_with(path))
                        });
                    }
                    report.status = if n > 0 {
                        StepStatus::Partial
                    } else if !rows.is_empty() {
                        StepStatus::Findings
                    } else if code == 0 || (filter && had_rows) {
                        StepStatus::Passed
                    } else if self.parser.format == "text" && !raw.trim().is_empty() {
                        StepStatus::Findings
                    } else {
                        StepStatus::ParseFailed
                    };
                    report.findings = rows
                }
                Err(e) => {
                    report.status = StepStatus::ParseFailed;
                    report.stderr.push_str(&format!("\n{e}"))
                }
            }
        }
        Ok(report)
    }
}
#[test]
fn template_round_trip() {
    let tool = Tool {
        executable: "example".into(),
        args: vec!["{target}".into()],
        ..Default::default()
    };
    let parsed: Tool = toml::from_str(&toml::to_string(&tool).unwrap()).unwrap();
    assert_eq!(parsed.args, tool.args);
    assert!(!parsed.trusted)
}

#[derive(Serialize, Deserialize)]
pub struct Preview {
    #[serde(flatten)]
    pub report: Report,
    pub event: Event,
    // The parser may append diagnostic text after the original stderr bytes.
    pub stderr_bytes: usize,
}

impl Preview {
    pub fn sample(&self) -> Result<Sample> {
        Ok(Sample {
            event: self.event,
            stdout: self.report.original.clone(),
            stderr: self
                .report
                .stderr
                .get(..self.stderr_bytes)
                .context("invalid preview stream")?
                .to_owned(),
        })
    }
}

/// Execute a reviewed draft without persisting the command, its cache or its report.
pub fn preview(s: &Settings, project: &Path, draft: Tool, target: &str) -> Result<Report> {
    Ok(preview_output(s, project, draft, target)?.report)
}
pub fn preview_output(s: &Settings, project: &Path, draft: Tool, target: &str) -> Result<Preview> {
    use crate::{engine, plan, workspace::Workspace};
    ensure!(draft.trusted, "review and trust the command first");
    let project = project.canonicalize()?;
    let local = s
        .projects
        .get(project.to_string_lossy().as_ref())
        .context("select a registered project")?;
    let mut targets = vec![];
    if !target.trim().is_empty() {
        let path = project.join(target).canonicalize()?;
        ensure!(path.starts_with(&project), "target outside project");
        targets.push(path.display().to_string());
    }
    let mut preview = Settings::default();
    preview
        .tools
        .insert("draft".into(), serde_json::to_value(&draft)?);
    preview.presets.insert(
        "draft-test".into(),
        crate::settings::Preset {
            timeout: 30,
            ..Default::default()
        },
    );
    preview
        .profiles
        .insert("preview".into(), vec!["draft-test".into()]);
    let request = plan::Request {
        project: project.clone(),
        profile: Some("preview".into()),
        ..Default::default()
    };
    let steps = plan::build(&request, &preview)?;
    plan::doctor(&steps, &preview)?;
    let root = engine::home()?;
    engine::storage(&project, &root)?;
    let temp = s.directory(&root, "temporary")?;
    engine::storage(&project, &temp)?;
    let db = crate::store::open(&root, &project, s)?;
    let job = crate::jobs::Job::start(&db, &root, &project, crate::outcome::Source::Desktop)?;
    s.after_queue(&root, &project)?;
    job.step("preview")?;
    let work = Workspace::create(&temp)?;
    let cache = work.path().join("preview-cache");
    fs::create_dir(&cache)?;
    preview.variables.clone_from(&s.variables);
    preview
        .projects
        .insert(project.display().to_string(), local.clone());
    let ctx = crate::adapters::Context {
        step: &steps[0],
        project: &project,
        identity: &project,
        work: work.path(),
        targets: &targets,
        settings: &preview,
        cache: &cache,
    };
    let sample = match crate::adapters::invoke(&draft, &ctx, &mut vec![]) {
        Ok(out) => Sample::from_output(out)?,
        Err(error) if StepStatus::failure(&error) == StepStatus::TimedOut => Sample {
            event: Event::Timeout,
            stdout: String::new(),
            stderr: String::new(),
        },
        Err(error) => return Err(error),
    };
    let event = sample.event;
    let stderr_bytes = sample.stderr.len();
    let report = draft.interpret(
        &ctx.step.tool,
        ctx.project,
        &ctx.step.directory,
        ctx.targets,
        sample,
    )?;
    Ok(Preview {
        report,
        event,
        stderr_bytes,
    })
}
