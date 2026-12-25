use clap::{Parser, Subcommand, ValueEnum};
use my_project::engine;
use std::{path::PathBuf, process::ExitCode};
#[derive(Parser)]
#[command(version, about = "Offline code diagnostics")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    Check {
        #[arg(conflicts_with = "project")]
        root: Option<PathBuf>,
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        path: Vec<PathBuf>,
        #[arg(long, default_value = "standard")]
        level: String,
        #[arg(long, default_value = "compact")]
        format: Format,
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
}
#[derive(Clone, ValueEnum)]
enum Format {
    Compact,
    Json,
    Original,
}
fn run() -> anyhow::Result<u8> {
    let Action::Check {
        root,
        project,
        path,
        level,
        format,
        timeout,
    } = Cli::parse().command;
    let report = engine::check(
        &project.or(root).unwrap_or_else(|| ".".into()),
        &level,
        &path,
        timeout,
    )?;
    match format {
        Format::Compact => {
            println!("{}: {}", report.tool, report.findings.len());
            for f in &report.findings {
                println!("{}", f.compact())
            }
        }
        Format::Json => println!("{}", serde_json::to_string(&report)?),
        Format::Original => {
            print!("{}", report.original);
            eprint!("{}", report.stderr)
        }
    }
    Ok(u8::from(!report.findings.is_empty()))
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
