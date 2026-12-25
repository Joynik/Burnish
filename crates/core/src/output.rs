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
    #[command(flatten)]
    #[serde(flatten)]
    pub policy: crate::quality::Policy,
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
    #[arg(skip)]
    #[serde(default)]
    excluded_only: bool,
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
    #[arg(long)]
    pub max_bytes: Option<usize>,
}
#[derive(Clone, ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Compact,
    Json,
    Original,
    Agent,
}
pub fn render(run: &engine::Run, o: Options) -> anyhow::Result<Rendered> {
    render_inner(run, o, None)
}
pub fn saved(db: &rusqlite::Connection, id: i64, o: Options) -> anyhow::Result<Rendered> {
    let tx = db.unchecked_transaction()?;
    let original = matches!(o.format, Format::Original);
    if !original
        && !o.policy.enabled()
        && !o.excluded_only
        && !matches!(o.format, Format::Agent)
        && !o.new_only
        && o.change.is_none()
        && o.severity.is_none()
        && o.search.as_deref().is_none_or(str::is_empty)
        && o.sort.as_deref().is_none_or(|sort| sort == "severity")
        && let Some(w) = crate::run_store::window(
            &tx,
            id,
            o.offset,
            if o.summary { 0 } else { o.limit },
            o.tool.as_deref(),
            o.sort.is_some() || o.max_bytes.is_some(),
        )?
        && !is_review(&w.run)
    {
        return render_inner(&w.run, o, Some((w.total, w.resolved)));
    }
    render(&crate::history::load(&tx, id, original)?, o)
}
fn render_inner(
    run: &engine::Run,
    o: Options,
    window: Option<(usize, usize)>,
) -> anyhow::Result<Rendered> {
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
    let mut rows: Vec<_> = crate::inspection::all(run)
        .enumerate()
        .filter(|(_, f)| {
            (resolved == (f.change == crate::outcome::Change::Resolved))
                && o.matches(f, &term)
                && o.tool_matches(f)
                && o.severity_matches(f)
        })
        .collect();
    if let Some(sort) = o.sort.as_deref().or(o.max_bytes.map(|_| "severity")) {
        rows.sort_by_key(|(_, f)| rank(f, sort));
    }
    let total = window.map_or(rows.len(), |w| w.0);
    let resolved_count = window.map_or(run.resolved.len(), |w| w.1);
    let page: Vec<_> = rows
        .into_iter()
        .skip(if window.is_some() { 0 } else { o.offset })
        .take(if o.summary { 0 } else { o.limit })
        .collect();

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
    let review = is_review(run);
    let agent = matches!(o.format, Format::Agent);
    let quality = if agent || o.policy.enabled() || review {
        Some(o.policy.evaluate(run))
    } else {
        None
    };
    let code = quality
        .as_ref()
        .and_then(|q| q.code)
        .unwrap_or_else(|| overall.exit(selected));
    let encode = |length: usize| -> anyhow::Result<Rendered> {
        let page = &page[..length];
        let remaining = total.saturating_sub(o.offset.saturating_add(length));
        let next = (remaining > 0 && length > 0).then(|| o.offset.saturating_add(length));
        let mut stdout = String::new();
        let mut stderr = String::new();
        match o.format {
            Format::Agent => {
                let items: Vec<_> = page
                    .iter()
                    .map(|&(i, f)| {
                        serde_json::json!([
                            i + 1,
                            f.file,
                            f.line,
                            f.column,
                            f.severity,
                            f.tool,
                            f.code,
                            f.change,
                            f.message
                        ])
                    })
                    .collect();
                let steps: Vec<_> = run.reports.iter().map(|r| (&r.tool, r.status)).collect();
                let data = serde_json::json!({"schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),"id":run.id,"exit_code":code,"run_status":run_status,"quality":quality,"total":total,"next_offset":next,"items":items,"steps":steps,"compared_to":run.compared_to,"warning":run.warning});
                writeln!(stdout, "{data}")?;
            }
            Format::Compact => {
                if let Some(q) = &quality {
                    writeln!(stdout, "{q}")?;
                }
                writeln!(
                    stdout,
                    "#{} total={} returned={} remaining={} resolved={}",
                    run.id,
                    total,
                    page.len(),
                    remaining,
                    resolved_count
                )?;
                if let Some(next) = next {
                    writeln!(stdout, "next_offset={next}")?;
                }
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
                for (_, finding) in page {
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
                let findings: Vec<_> = page.iter().map(|(_, f)| f).collect();
                let mut data = serde_json::json!({
                    "schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),
                    "id":run.id,"project":run.project,"git_scope":run.git_scope,"status":status,"run_status":run_status,
                    "exit_code":code,"compared_to":run.compared_to,"warning":run.warning,
                    "resolved":resolved_count,"total":total,"remaining":remaining,
                    "next_offset":next,"returned":page.len(),"findings":findings,"steps":steps
                });
                if let Some(q) = &quality {
                    data["quality"] = serde_json::to_value(q)?;
                }
                writeln!(stdout, "{data}")?;
            }
            Format::Original => {
                for report in &reports {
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
    };
    let Some(budget) = o.max_bytes else {
        return encode(page.len());
    };
    let fits = |r: &Rendered| r.stdout.len().saturating_add(r.stderr.len()) <= budget;
    let mut low = 0;
    let mut high = page.len();
    let mut best = encode(0)?;
    if !fits(&best) {
        return Ok(budget_error(&o.format, budget, run.id));
    }
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        let rendered = encode(mid)?;
        if fits(&rendered) {
            low = mid;
            best = rendered;
        } else {
            high = mid - 1;
        }
    }
    if low == 0 && !page.is_empty() {
        return Ok(budget_error(&o.format, budget, run.id));
    }
    Ok(best)
}

fn budget_error(format: &Format, budget: usize, id: i64) -> Rendered {
    let mut body=match format {
        Format::Json|Format::Agent=>serde_json::json!({"schema_version":1,"id":id,"status":2,"error":"increase --max-bytes"}).to_string(),
        _=>format!("#{id} increase --max-bytes")
    };
    if body.len() > budget {
        body = if matches!(format, Format::Json | Format::Agent) && budget >= 12 {
            r#"{"status":2}"#.into()
        } else if matches!(format, Format::Json | Format::Agent) && budget >= 2 {
            "{}".into()
        } else if matches!(format, Format::Json | Format::Agent) && budget == 1 {
            "2".into()
        } else {
            String::new()
        };
    }
    Rendered {
        stdout: body,
        stderr: String::new(),
        code: 2,
        remaining: 0,
    }
}

fn is_review(run: &engine::Run) -> bool {
    run.git_scope
        .as_ref()
        .is_some_and(|v| v["options"]["review"] == true)
}

use crate::diagnostics::Finding;
impl Options {
    fn matches(&self, f: &Finding, term: &str) -> bool {
        (if self.excluded_only {
            f.excluded
        } else {
            self.include_excluded || !f.excluded
        }) && self.change.as_ref().is_none_or(|v| v == f.change.as_str())
            && (term.is_empty() || f.compact().to_lowercase().contains(term))
            && (!self.new_only || f.change == crate::outcome::Change::New)
    }
    fn tool_matches(&self, f: &Finding) -> bool {
        self.tool.as_ref().is_none_or(|v| v == &f.tool)
    }
    fn severity_matches(&self, f: &Finding) -> bool {
        self.severity
            .as_ref()
            .is_none_or(|v| v == f.severity.as_str())
    }
}
fn rank<'a>(r: &'a Finding, sort: &str) -> &'a str {
    match sort {
        "file" => &r.file,
        "rule" => &r.code,
        "change" => r.change.as_str(),
        "severity" => ["0", "1", "2", "3"][r.severity.rank()],
        _ => &r.tool,
    }
}

/// Stream diagnostic chunks. For sorted pages, retain only the requested prefix plus one chunk.
pub fn page(db: &rusqlite::Connection, id: i64, o: Options) -> anyhow::Result<serde_json::Value> {
    use std::collections::BTreeMap;
    let tx = db.unchecked_transaction()?;
    let body: String = tx.query_row("SELECT body FROM runs WHERE id=?", [id], |r| r.get(0))?;
    let summary: serde_json::Value = serde_json::from_str(&body)?;
    let active = summary["reports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["count"].as_u64())
        .sum::<u64>() as usize;
    let index =
        crate::exclusions::Index::load(&tx, summary["project"].as_str().unwrap_or_default())?;
    let resolved = o.change.as_deref() == Some("resolved");
    let mut number = if resolved { active } else { 0 };
    let start = number;
    let mut tools = BTreeMap::<String, usize>::new();
    let mut levels = BTreeMap::<String, usize>::new();
    let mut total = 0;
    let mut retained = Vec::new();
    let term = o.search.as_deref().unwrap_or_default().to_lowercase();
    let limit = o.limit.min(100);
    let end = o.offset.saturating_add(limit);
    let mut stmt =
        tx.prepare("SELECT body FROM run_pages WHERE run=? AND (step=-1)=? ORDER BY step,page")?;
    let mut pages = stmt.query(rusqlite::params![id, resolved])?;
    let mut chunks = Vec::new();
    while let Some(row) = pages.next()? {
        let chunk: Vec<Finding> = serde_json::from_str(&row.get::<_, String>(0)?)?;
        for mut f in chunk {
            number += 1;
            f.excluded = !resolved && index.matches(&f, |_| {});
            if !o.matches(&f, &term) {
                continue;
            }
            if o.tool_matches(&f) {
                *levels.entry(f.severity.to_string()).or_default() += 1;
            }
            if o.severity_matches(&f) {
                *tools.entry(f.tool.clone()).or_default() += 1;
            }
            if !o.tool_matches(&f) || !o.severity_matches(&f) {
                continue;
            }
            if let Some(sort) = o.sort.as_deref() {
                chunks.push((rank(&f, sort).to_owned(), number, f));
            } else if (o.offset..end).contains(&total) {
                retained.push((number, f));
            }
            total += 1;
        }
        if chunks.len() > end.saturating_add(128) {
            chunks.select_nth_unstable_by(end, order);
            chunks.truncate(end);
        }
    }
    let expected = if resolved {
        summary["resolved_count"].as_u64().unwrap_or_default() as usize
    } else {
        active
    };
    anyhow::ensure!(number - start == expected, "missing diagnostic page");
    if o.sort.is_some() {
        chunks.sort_unstable_by(order);
        retained.extend(
            chunks
                .into_iter()
                .skip(o.offset)
                .take(limit)
                .map(|(_, n, f)| (n, f)),
        );
    }
    let items: Vec<_> = retained
        .into_iter()
        .map(|(number, f)| {
            let mut row = serde_json::json!(f);
            row["number"] = number.into();
            row
        })
        .collect();
    Ok(serde_json::json!({"items":items,"total":total,"tools":tools,"levels":levels}))
}
fn order(a: &(String, usize, Finding), b: &(String, usize, Finding)) -> std::cmp::Ordering {
    (&a.0, a.1).cmp(&(&b.0, b.1))
}
