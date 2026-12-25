//! The CLI and desktop preview share filters, pagination, status and serialization.
use crate::engine;
use crate::outcome::{RunStatus, StepStatus};
use clap::{Args, ValueEnum};
use std::fmt::Write;

fn page_size() -> usize {
    50
}
#[derive(serde::Serialize)]
pub struct Rendered {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
    pub remaining: usize,
}
#[derive(Args, serde::Deserialize)]
pub struct Options {
    #[arg(long, default_value = "compact")]
    pub format: Format,
    #[arg(long,value_parser=["error","warning","info"])]
    severity: Option<String>,
    #[arg(long)]
    search: Option<String>,
    #[arg(long,value_parser=["file","tool","severity","rule","change"])]
    sort: Option<String>,
    #[arg(long,value_parser=["new","existing","resolved","ambiguous"], conflicts_with="new_only")]
    change: Option<String>,
    #[arg(long)]
    #[serde(default)]
    new_only: bool,
    #[arg(long)]
    #[serde(default)]
    include_excluded: bool,
    #[arg(long, default_value_t = 50)]
    #[serde(default = "page_size")]
    limit: usize,
    #[arg(long, default_value_t = 0)]
    #[serde(default)]
    offset: usize,
    #[arg(long)]
    #[serde(default)]
    summary: bool,
    #[arg(long)]
    pub tool: Option<String>,
}
#[derive(Clone, ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Compact,
    Json,
    Original,
}
pub fn render(run: &engine::Run, o: Options) -> anyhow::Result<Rendered> {
    let reports: Vec<_> = run
        .reports
        .iter()
        .filter(|r| o.tool.as_ref().is_none_or(|v| v == &r.tool))
        .collect();
    anyhow::ensure!(!reports.is_empty(), "tool missing from run");
    anyhow::ensure!(
        !o.new_only || run.compared_to.is_some(),
        "no comparable run"
    );
    if o.new_only {
        anyhow::ensure!(
            !reports
                .iter()
                .flat_map(|r| &r.findings)
                .any(|f| f.change == crate::outcome::Change::Ambiguous
                    && (!f.excluded || o.include_excluded)),
            "ambiguous comparison: inspect --change ambiguous"
        );
    }
    let resolved = o.change.as_deref() == Some("resolved");
    anyhow::ensure!(
        o.change.is_none() || run.compared_to.is_some(),
        "no comparable run"
    );
    let term = o.search.as_deref().unwrap_or_default().to_lowercase();
    let mut rows: Vec<_> = reports
        .iter()
        .flat_map(|r| &r.findings)
        .filter(|_| !resolved)
        .chain(
            run.resolved
                .iter()
                .filter(|f| resolved && o.tool.as_ref().is_none_or(|t| *t == f.tool)),
        )
        .filter(|f| {
            (o.include_excluded || !f.excluded)
                && (resolved || o.change.as_ref().is_none_or(|v| v == f.change.as_str()))
                && (term.is_empty() || f.compact().to_lowercase().contains(&term))
                && (!o.new_only || f.change == crate::outcome::Change::New)
                && o.severity.as_ref().is_none_or(|s| s == f.severity.as_str())
        })
        .collect();
    if let Some(sort) = o.sort.as_deref() {
        rows.sort_by_key(|r| match sort {
            "file" => r.file.as_str(),
            "rule" => &r.code,
            "change" => r.change.as_str(),
            "severity" => match r.severity.as_str() {
                "error" => "0",
                "warning" => "1",
                _ => "2",
            },
            _ => &r.tool,
        });
    }
    let total = rows.len();
    let page: Vec<_> = rows
        .into_iter()
        .skip(o.offset)
        .take(if o.summary { 0 } else { o.limit })
        .collect();
    let remaining = total.saturating_sub(o.offset.saturating_add(page.len()));
    let failed =
        reports.iter().any(|r| !r.status.complete()) || run.plan.len() != run.reports.len();
    let findings = (!resolved && total > 0)
        || reports
            .iter()
            .any(|r| r.findings.is_empty() && r.status == StepStatus::Findings);
    let selected = RunStatus::classify(!failed, findings);
    let status = selected as u8;
    let overall = RunStatus::classify(
        crate::history::complete(run),
        run.reports.iter().any(|r| {
            r.findings.iter().any(|f| !f.excluded)
                || (r.findings.is_empty() && r.status == StepStatus::Findings)
        }),
    );
    let run_status = overall as u8;
    let code = overall.exit(selected);

    let mut stdout = String::new();
    let mut stderr = String::new();
    match o.format {
        Format::Compact => {
            writeln!(
                stdout,
                "#{} total={} returned={} remaining={} resolved={}",
                run.id,
                total,
                page.len(),
                remaining,
                run.resolved.len()
            )?;
            if run_status == 2 && !failed {
                writeln!(stderr, "Incomplete run outside the selected tools")?;
            }
            if !run.warning.is_empty() {
                writeln!(stderr, "{}", run.warning)?;
            }
            for r in &reports {
                writeln!(stdout, "{} {}", r.tool, r.status)?;
                if !r.status.complete() {
                    writeln!(stderr, "{}", r.stderr)?;
                }
            }
            for finding in page {
                if finding.change == crate::outcome::Change::Ambiguous {
                    write!(stdout, "[ambiguous] ")?;
                }
                writeln!(stdout, "{}", finding.compact())?;
            }
        }
        Format::Json => {
            let steps: Vec<_> = reports
                .iter()
                .map(|r| {
                    let step = run.plan.iter().find(|s| s.tool == r.tool);
                    serde_json::json!({
                        "tool":r.tool, "version":step.map(|s|&s.version),
                        "coverage":step.and_then(|s|s.coverage.as_ref()),
                        "status":r.status,
                        "error":if r.status.complete(){""}else{&r.stderr}
                    })
                })
                .collect();
            let data = serde_json::json!({
                "schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),
                "id":run.id,"project":run.project,"status":status,"run_status":run_status,
                "exit_code":code,"compared_to":run.compared_to,"warning":run.warning,
                "resolved":run.resolved.len(),"total":total,"remaining":remaining,
                "returned":page.len(),"findings":page,"steps":steps
            });
            writeln!(stdout, "{data}")?;
        }
        Format::Original => {
            for report in reports {
                stdout.push_str(&report.original);
                stderr.push_str(&report.stderr);
            }
        }
    }
    Ok(Rendered {
        stdout,
        stderr,
        code,
        remaining,
    })
}
