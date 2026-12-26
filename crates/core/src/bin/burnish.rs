use burnish::{
    engine, history,
    output::{Format, Options},
    plan::{self, Request},
    settings::Settings,
};
use clap::{Args, Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};
#[derive(Parser)]
#[command(name = "burnish", version, about = "Offline code diagnostics")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Inspect configured integrations and probe built-in versions offline.
    Capabilities {
        #[arg(long, default_value = ".")]
        project: PathBuf,
        #[arg(long,default_value="json",value_parser=["json"])]
        format: String,
    },
    /// Explain a rule using the installed offline catalog.
    Rule {
        tool: String,
        code: String,
        #[arg(long,default_value="en",value_parser=["en","ru"])]
        lang: String,
        #[arg(long,default_value="compact",value_parser=["compact","json"])]
        format: String,
    },
    /// Inspect a one-based finding number from agent output.
    Finding {
        id: i64,
        number: usize,
        #[arg(long,default_value="en",value_parser=["en","ru"])]
        lang: String,
        #[arg(long,default_value="compact",value_parser=["compact","json"])]
        format: String,
    },
    History,
    /// Preview drift as JSON. Execute only with --run.
    Replay {
        id: i64,
        /// Use the saved profile and presets once.
        #[arg(long)]
        saved: bool,
        #[arg(long)]
        run: bool,
        #[arg(long, requires = "run")]
        accept_changes: bool,
        #[arg(long, requires = "run")]
        accept_commands: bool,
        #[command(flatten)]
        output: Options,
    },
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
        #[arg(long)]
        expires_days: Option<u32>,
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
    /// Reuse clean files for isolated Ruff checks.
    #[arg(long)]
    incremental: bool,
    #[command(flatten)]
    output: Options,
    #[arg(long)]
    timeout: Option<u64>,
    #[command(flatten)]
    comparison: burnish::snapshots::Comparison,
    #[command(flatten)]
    git: burnish::git_scope::GitOptions,
}
fn print_preview(value: &impl serde::Serialize, budget: Option<usize>) -> anyhow::Result<()> {
    let body = serde_json::to_string_pretty(value)?;
    anyhow::ensure!(
        budget.is_none_or(|b| body.len() < b),
        "increase --max-bytes"
    );
    println!("{body}");
    Ok(())
}
fn run() -> anyhow::Result<u8> {
    let action = Cli::parse().command;
    let check = matches!(action, Action::Check(_));
    let doctor = matches!(action, Action::Doctor(_));
    let a = match action {
        Action::Check(a) | Action::Doctor(a) | Action::Explain(a) => a,
        Action::Capabilities { project, .. } => {
            println!("{}", burnish::inventory::capabilities(&project)?);
            return Ok(0);
        }
        Action::Rule {
            tool,
            code,
            lang,
            format,
        } => {
            let row = burnish::inventory::rule(&tool, &code, &lang)?;
            if format == "json" {
                println!("{row}");
            } else {
                let text = |key: &str| row[key].as_str().unwrap_or_default();
                println!(
                    "{} {} · {}{}\n{}\n{}",
                    tool,
                    text("code"),
                    text("group"),
                    if row["preview"] == true {
                        " · preview"
                    } else {
                        ""
                    },
                    text("description"),
                    text("url")
                );
            }
            return Ok(0);
        }
        Action::Finding {
            id,
            number,
            lang,
            format,
        } => {
            let item = burnish::inspection::inspect(&*history::connection()?, id, number, &lang)?;
            if format == "json" {
                println!("{item}");
            } else {
                for key in [
                    &item["summary"],
                    &item["rule"]["description"],
                    &item["example"],
                ] {
                    if let Some(text) = key.as_str() {
                        println!("{text}");
                    }
                }
                println!("{} · {}", item["profile"], item["preset"]);
                if let Some(lines) = item["context"].as_array() {
                    for line in lines {
                        println!("{}  {}", line[0], line[1].as_str().unwrap_or_default());
                    }
                } else {
                    println!(
                        "{}",
                        if lang == "ru" {
                            "Исходный файл изменился или недоступен"
                        } else {
                            "Source changed or unavailable"
                        }
                    );
                }
            }
            return Ok(0);
        }
        Action::Jobs => {
            println!("{}", burnish::jobs::list()?);
            return Ok(0);
        }
        Action::Cancel { id } => {
            burnish::jobs::cancel(id)?;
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
        Action::Replay {
            id,
            saved,
            run,
            accept_changes,
            accept_commands,
            mut output,
        } => {
            let preview = burnish::replay::preview_with_policy(id, saved, &output.policy)?;
            if !run {
                print_preview(&preview, output.max_bytes)?;
                return Ok(0);
            }
            anyhow::ensure!(
                accept_changes || (!preview.legacy && preview.changes() == 0),
                "review replay differences first, then pass --accept-changes"
            );
            if !output.policy.enabled() {
                output.policy = preview.request().policy.clone();
            }
            let result = preview.execute(
                accept_commands,
                burnish::outcome::Source::Cli,
                |_| {},
                &|_| {},
            )?;
            return render(result, output);
        }
        Action::History => {
            println!("{}", history::list(&*history::connection()?)?);
            return Ok(0);
        }
        Action::Results { id, output } => {
            return emit(burnish::output::saved(
                &*history::connection()?,
                id,
                output,
            )?);
        }
        Action::Exclude {
            id,
            tool,
            rule,
            path,
            directory,
            reason,
            expires_days,
        } => {
            let db = history::connection()?;
            let tx = history::writer(&db)?;
            history::exclude(
                &tx,
                id,
                &tool,
                &rule,
                &path,
                directory,
                (burnish::outcome::Author::Agent, &reason, expires_days),
            )?;
            tx.commit()?;
            return Ok(0);
        }
    };
    let mut req = Request {
        policy: Default::default(),
        project: a.project.or(a.root).unwrap_or_else(|| ".".into()),
        path: a.path,
        level: a.level,
        timeout: a.timeout,
        lang: a.lang,
        tool: a.output.tool.clone(),
        profile: a.profile,
        no_doctor: a.no_doctor,
        incremental: a.incremental,
        comparison: a.comparison,
        git: a.git,
    };
    if !check {
        anyhow::ensure!(
            !req.git.active() && !req.git.lines,
            "Git scopes require check"
        );
        anyhow::ensure!(
            req.comparison.save_as.is_none() && req.comparison.compare.is_none(),
            "snapshots require check"
        );
        req.project = req.project.canonicalize()?;
        let root = engine::home()?;
        engine::validate_storage(&req.project, &root)?;
        let settings = Settings::load(&root)?;
        let mut steps = plan::build(&req, &settings)?;
        if doctor {
            burnish::doctor::inspect(&mut steps, &settings, &req.project)?;
        }
        print_preview(&steps, a.output.max_bytes)?;
        return Ok(if doctor && steps.iter().any(|s| !s.executable.is_file()) {
            2
        } else {
            0
        });
    }
    a.output.policy.prepare(&mut req)?;
    let run = engine::execute(&req)?;
    render(run, a.output)
}
fn render(run: engine::Run, o: Options) -> anyhow::Result<u8> {
    let data = burnish::output::render(&run, o)?;
    emit(data)
}
fn emit(data: burnish::output::Rendered) -> anyhow::Result<u8> {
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
                    matches!(input.output.format, Format::Json | Format::Agent)
                }
                Action::Replay { output, .. } | Action::Results { output, .. } => {
                    matches!(output.format, Format::Json | Format::Agent)
                }
                Action::Capabilities { .. } => true,
                Action::Rule { format, .. } | Action::Finding { format, .. } => format == "json",
                _ => false,
            };
            let budget = match &cli.command {
                Action::Check(a) | Action::Explain(a) | Action::Doctor(a) => a.output.max_bytes,
                Action::Replay { output, .. } | Action::Results { output, .. } => output.max_bytes,
                _ => None,
            }
            .unwrap_or(usize::MAX);
            if json {
                let body=serde_json::json!({"schema_version":1,"burnish_version":env!("CARGO_PKG_VERSION"),"status":2,"error":format!("{e:#}")}).to_string();
                let fallback = r#"{"status":2}"#;
                if body.len() < budget {
                    println!("{body}");
                } else if fallback.len() <= budget {
                    print!("{fallback}");
                } else if budget > 0 {
                    print!("2");
                }
            } else {
                let body = format!("burnish: {e:#}\n");
                eprint!(
                    "{}",
                    &body[..body.floor_char_boundary(budget.min(body.len()))]
                );
            }
            2.into()
        }
    }
}
