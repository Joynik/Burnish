//! Always evaluate the complete run before filtering the output.
use crate::{
    engine::Run,
    history,
    outcome::{Change, Severity, StepStatus},
    plan::Request,
};
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, clap::Args, Deserialize, Serialize)]
#[serde(default)]
pub struct Policy {
    /// Strict allows no new errors or warnings. Standard allows five new warnings.
    #[arg(long,value_parser=["strict","standard"])]
    pub gate: Option<String>,
    #[arg(long)]
    pub max_new_errors: Option<usize>,
    #[arg(long)]
    pub max_new_warnings: Option<usize>,
    #[arg(long = "require-tool", value_delimiter = ',')]
    pub require_tool: Vec<String>,
    #[arg(long)]
    pub deny_excluded: bool,
}
#[derive(Default, Serialize)]
pub struct Summary {
    pub files: usize,
    pub new_errors: usize,
    pub new_warnings: usize,
    pub new_other: usize,
    pub existing: usize,
    pub resolved: usize,
    pub ambiguous: usize,
    pub excluded: usize,
    pub missing: Vec<String>,
    pub code: Option<u8>,
    pub reason: &'static str,
}
impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "files={} new_errors={} new_warnings={} new_other={} existing={} resolved={} ambiguous={} excluded={} {} {}",
            self.files,
            self.new_errors,
            self.new_warnings,
            self.new_other,
            self.existing,
            self.resolved,
            self.ambiguous,
            self.excluded,
            self.reason,
            self.missing.join(",")
        )
    }
}
pub fn structured(run: &Run) -> bool {
    history::complete(run)
        && run
            .reports
            .iter()
            .all(|r| r.status != StepStatus::Findings || !r.findings.is_empty())
}
impl Policy {
    pub fn enabled(&self) -> bool {
        self.gate.is_some()
            || self.max_new_errors.is_some()
            || self.max_new_warnings.is_some()
            || !self.require_tool.is_empty()
            || self.deny_excluded
    }
    pub fn prepare(&self, req: &mut Request) -> anyhow::Result<()> {
        anyhow::ensure!(
            matches!(self.gate.as_deref(), None | Some("strict" | "standard")),
            "invalid gate"
        );
        req.policy = self.clone();
        if self.enabled() && req.git.active() && req.comparison.compare.is_none() {
            req.git.review = true;
        }
        Ok(())
    }
    /// Effective limits, including defaults for a gate saved by the CLI.
    pub fn limits(&self) -> (usize, usize) {
        let warnings = if self.gate.as_deref() == Some("standard") {
            5
        } else {
            0
        };
        (
            self.max_new_errors.unwrap_or(0),
            self.max_new_warnings.unwrap_or(warnings),
        )
    }
    pub fn evaluate(&self, run: &Run) -> Summary {
        let mut q = Summary {
            files: run.targets.len(),
            resolved: run.resolved.iter().filter(|r| !r.excluded).count(),
            ..Default::default()
        };
        let mut unknown = false;
        for f in run.reports.iter().flat_map(|r| &r.findings) {
            if f.excluded {
                q.excluded += 1;
                continue;
            }
            match f.change {
                Change::New => match f.severity {
                    Severity::Error => q.new_errors += 1,
                    Severity::Warning => q.new_warnings += 1,
                    Severity::Info => q.new_other += 1,
                    Severity::Custom(_) => {
                        unknown = true;
                        q.new_other += 1
                    }
                },
                Change::Existing => q.existing += 1,
                Change::Ambiguous => q.ambiguous += 1,
                _ => unknown = true,
            }
        }
        q.missing = self
            .require_tool
            .iter()
            .filter(|t| {
                !run.reports
                    .iter()
                    .any(|r| r.tool == **t && r.status.complete())
            })
            .cloned()
            .collect();
        let (errors, warnings) = self.limits();
        let (code, reason) = if !structured(run) {
            (2, "incomplete")
        } else if !q.missing.is_empty() {
            (2, "missing")
        } else if run.compared_to.is_none() {
            (2, "baseline")
        } else if unknown || q.ambiguous > 0 {
            (2, "ambiguous")
        } else if self.deny_excluded && q.excluded > 0 {
            (1, "excluded")
        } else if q.new_errors > errors || q.new_warnings > warnings {
            (1, "threshold")
        } else {
            (0, "passed")
        };
        if self.enabled() {
            q.code = Some(code);
            q.reason = reason
        } else if code == 2 && reason == "incomplete" {
            q.code = Some(2);
            q.reason = reason
        }
        q
    }
}
