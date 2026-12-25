use clap::{Args, Parser, Subcommand, ValueEnum};
use my_project::{
    engine,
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
    tool: Option<String>,
    #[arg(long)]
    profile: Option<String>,
    #[arg(long)]
    no_doctor: bool,
    #[arg(long, default_value = "compact")]
    format: Format,
    #[arg(long)]
    timeout: Option<u64>,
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
    let (Action::Check(a) | Action::Doctor(a) | Action::Explain(a)) = action;
    let req = Request {
        project: a.project.or(a.root).unwrap_or_else(|| ".".into()),
        path: a.path,
        level: a.level,
        timeout: a.timeout,
        lang: a.lang,
        tool: a.tool,
        profile: a.profile,
        no_doctor: a.no_doctor,
    };
    if !check {
        let steps = plan::build(&req, &Settings::load(&engine::home()?)?)?;
        println!("{}", serde_json::to_string_pretty(&steps)?);
        return Ok(if doctor && steps.iter().any(|s| !s.executable.is_file()) {
            2
        } else {
            0
        });
    }
    let run = engine::execute(&req)?;
    render(run, a.format)
}
fn render(run: engine::Run, format: Format) -> anyhow::Result<u8> {
    let mut code = 0;
    if matches!(format, Format::Json) {
        println!("{}", serde_json::to_string(&run)?)
    }
    for report in &run.reports {
        code = code.max(match report.status.as_str() {
            "passed" => 0,
            "findings" => 1,
            _ => 2,
        });
        match format {
            Format::Compact => {
                println!(
                    "#{} {} {} {}",
                    run.id,
                    report.tool,
                    report.status,
                    report.findings.len()
                );
                for f in &report.findings {
                    println!("{}", f.compact())
                }
                eprint!("{}", report.stderr)
            }
            Format::Json => (),
            Format::Original => {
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
            eprintln!("burnish: {e:#}");
            2.into()
        }
    }
}
