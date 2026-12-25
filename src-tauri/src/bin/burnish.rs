use clap::{Args, Parser, Subcommand};
use my_project::{
    engine, history,
    output::{Format, Options},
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
                    &*history::connection()?,
                    project.canonicalize()?.to_string_lossy().as_ref()
                )?
            );
            return Ok(0);
        }
        Action::History => {
            println!("{}", history::list(&*history::connection()?)?);
            return Ok(0);
        }
        Action::Results { id, output } => {
            return render(history::read(&*history::connection()?, id)?, output);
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
                &*history::connection()?,
                id,
                &tool,
                &rule,
                &path,
                directory,
                (my_project::outcome::Author::Agent, &reason),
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
    let data = my_project::output::render(&run, o)?;
    print!("{}", data.stdout);
    eprint!("{}", data.stderr);
    Ok(data.code)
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
