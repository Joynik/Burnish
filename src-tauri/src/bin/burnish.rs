use clap::{Args, Parser, Subcommand, ValueEnum};
use my_project::{
    engine, history,
    plan::{self, Request},
    settings::Settings,
};
use std::{path::PathBuf, process::ExitCode};
#[derive(Parser)]
#[command(version, about = "Offline code diagnostics")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    History,
    Exclusions {
        #[arg(long, default_value = ".")]
        project: PathBuf,
    },
    Jobs,
    Cancel {
        id: i64,
    },
    Results {
        id: i64,
        #[command(flatten)]
        output: Options,
    },
    Exclude {
        id: i64,
        #[arg(long)]
        tool: String,
        #[arg(long)]
        rule: String,
        #[arg(long)]
        path: String,
        #[arg(long)]
        directory: bool,
        #[arg(long)]
        reason: String,
    },
    Check(Input),
    Doctor(Input),
    Explain(Input),
}
#[derive(Args)]
struct Input {
    #[arg(conflicts_with = "project")]
    root: Option<PathBuf>,
    #[arg(long)]
    project: Option<PathBuf>,
    #[arg(long)]
    path: Vec<PathBuf>,
    #[arg(long, default_value = "standard")]
    level: String,
    #[arg(long)]
    lang: Option<String>,

    #[arg(long)]
    profile: Option<String>,
    #[arg(long)]
    no_doctor: bool,
    #[command(flatten)]
    output: Options,
    #[arg(long)]
    timeout: Option<u64>,
}
#[derive(Args)]
struct Options {
    #[arg(long, default_value = "compact")]
    format: Format,
    #[arg(long,value_parser=["error","warning","info"])]
    severity: Option<String>,
    #[arg(long)]
    search: Option<String>,
    #[arg(long,value_parser=["file","tool","severity","rule","change"])]
    sort: Option<String>,
    #[arg(long,value_parser=["new","existing","resolved"], conflicts_with="new_only")]
    change: Option<String>,
    #[arg(long)]
    new_only: bool,
    #[arg(long)]
    include_excluded: bool,
    #[arg(long, default_value_t = 50)]
    limit: usize,
    #[arg(long, default_value_t = 0)]
    offset: usize,
    #[arg(long)]
    summary: bool,
    #[arg(long)]
    tool: Option<String>,
}
#[derive(Clone, ValueEnum)]
enum Format {
    Compact,
    Json,
    Original,
}
fn run() -> anyhow::Result<u8> {
    let action = Cli::parse().command;
    let check = matches!(action, Action::Check(_));
    let doctor = matches!(action, Action::Doctor(_));
    let a = match action {
        Action::Check(a) | Action::Doctor(a) | Action::Explain(a) => a,
        Action::Jobs => {
            println!("{}", my_project::jobs::list()?);
            return Ok(0);
        }
        Action::Cancel { id } => {
            my_project::jobs::cancel(id)?;
            return Ok(0);
        }
        Action::Exclusions { project } => {
            println!(
                "{}",
                history::exclusions(
                    &history::connection()?,
                    project.canonicalize()?.to_string_lossy().as_ref()
                )?
            );
            return Ok(0);
        }
        Action::History => {
            println!("{}", history::list(&history::connection()?)?);
            return Ok(0);
        }
        Action::Results { id, output } => {
            return render(history::read(&history::connection()?, id)?, output);
        }
        Action::Exclude {
            id,
            tool,
            rule,
            path,
            directory,
            reason,
        } => {
            history::exclude(
                &history::connection()?,
                id,
                &tool,
                &rule,
                &path,
                directory,
                &reason,
            )?;
            return Ok(0);
        }
    };
    let req = Request {
        project: a.project.or(a.root).unwrap_or_else(|| ".".into()),
        path: a.path,
        level: a.level,
        timeout: a.timeout,
        lang: a.lang,
        tool: a.output.tool.clone(),
        profile: a.profile,
        no_doctor: a.no_doctor,
    };
    if !check {
        let mut steps = plan::build(&req, &Settings::load(&engine::home()?)?)?;
        if doctor {
            my_project::doctor::inspect(
                &mut steps,
                &Settings::load(&engine::home()?)?,
                &req.project,
            )?;
        }
        println!("{}", serde_json::to_string_pretty(&steps)?);
        return Ok(if doctor && steps.iter().any(|s| !s.executable.is_file()) {
            2
        } else {
            0
        });
    }
    let run = engine::execute(&req)?;
    render(run, a.output)
}
fn render(run: engine::Run, o: Options) -> anyhow::Result<u8> {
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
                && (resolved || o.change.as_ref().is_none_or(|v| *v == f.change))
                && (term.is_empty() || f.compact().to_lowercase().contains(&term))
                && (!o.new_only || f.change == "new")
                && o.severity.as_ref().is_none_or(|s| s == &f.severity)
        })
        .collect();
    if let Some(sort) = o.sort.as_deref() {
        rows.sort_by_key(|r| match sort {
            "file" => r.file.as_str(),
            "rule" => &r.code,
            "change" => &r.change,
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
    let failed = reports
        .iter()
        .any(|r| !matches!(r.status.as_str(), "passed" | "findings"))
        || run.plan.len() != run.reports.len();
    let findings = (!resolved && total > 0)
        || reports
            .iter()
            .any(|r| r.findings.is_empty() && r.status == "findings");
    let code = if failed { 2 } else { u8::from(findings) };
    match o.format {
        Format::Compact => {
            println!(
                "#{} total={} returned={} remaining={} resolved={}",
                run.id,
                total,
                page.len(),
                remaining,
                run.resolved.len()
            );
            if !run.warning.is_empty() {
                eprintln!("{}", run.warning)
            }
            for r in &reports {
                println!("{} {}", r.tool, r.status);
                if !matches!(r.status.as_str(), "passed" | "findings") {
                    eprintln!("{}", r.stderr)
                }
            }
            for f in page {
                println!("{}", f.compact())
            }
        }
        Format::Json => println!(
            "{}",
            serde_json::json!({"id":run.id,"project":run.project,"status":code,"compared_to":run.compared_to,"warning":run.warning,"resolved":run.resolved.len(),"total":total,"remaining":remaining,"returned":page.len(),"findings":page,"steps":reports.iter().map(|r|serde_json::json!({"tool":r.tool,"version":run.plan.iter().find(|s|s.tool==r.tool).map(|s|&s.version),"status":r.status,"error":if matches!(r.status.as_str(),"failed"|"parse failed"){&r.stderr}else{""}})).collect::<Vec<_>>()})
        ),
        Format::Original => {
            for report in reports {
                print!("{}", report.original);
                eprint!("{}", report.stderr)
            }
        }
    }
    Ok(code)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code.into(),
        Err(e) => {
            let cli = Cli::parse();
            let json = match &cli.command {
                Action::Check(input) | Action::Explain(input) | Action::Doctor(input) => {
                    matches!(input.output.format, Format::Json)
                }
                Action::Results { output, .. } => matches!(output.format, Format::Json),
                _ => false,
            };
            if json {
                println!(
                    "{}",
                    serde_json::json!({"status":2,"error":format!("{e:#}")})
                );
            } else {
                eprintln!("burnish: {e:#}");
            }
            2.into()
        }
    }
}
