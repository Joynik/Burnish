//! Probe only first-party integrations, inside the same isolation boundary as a check.
use crate::{engine, packs, plan::Step, sandbox, settings::Settings};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn inspect(steps: &mut [Step], s: &Settings, project: &Path) -> Result<()> {
    crate::plan::doctor(steps, s)?;
    let root = engine::home()?;
    let temp = s.directory(&root, "temporary")?;
    engine::storage(&project.canonicalize()?, &temp)?;
    for step in steps {
        if s.tools.contains_key(&step.tool) {
            continue;
        }
        ensure!(
            matches!(
                step.tool.as_str(),
                "ruff" | "ty" | "cargo" | "clippy" | "bunlint" | "bunfmt"
            ),
            "no trusted definition for {}",
            step.tool
        );
        let work = tempfile::tempdir_in(&temp)?;
        let output = sandbox::timed(
            &step.directory,
            work.path(),
            &step.executable,
            &["--version".as_ref()],
            step.settings.timeout.min(10),
        )?;
        ensure!(
            output.status.success(),
            "{} version check failed: {}",
            step.tool,
            String::from_utf8_lossy(&output.stderr)
        );
        step.version = String::from_utf8(output.stdout)?
            .lines()
            .next()
            .context("no tool version")?
            .chars()
            .take(200)
            .collect();
        if matches!(step.tool.as_str(), "ruff" | "ty" | "clippy") {
            let pack = packs::read(&root, &step.tool)?;
            step.catalog = pack["version"].as_str().unwrap_or_default().to_string();
            let upstream = pack["upstream"].as_str().unwrap_or_default();
            if step.version != upstream {
                step.notes.push(format!(
                    "Catalog targets {upstream}. Installed version: {}",
                    step.version
                ));
            }
            if !step.settings.project_mode {
                let rules = pack["rules"].as_array().context("missing rules")?;
                for code in step.settings.rules.iter().chain(&step.settings.ignore) {
                    if code.eq_ignore_ascii_case("all") {
                        continue;
                    }
                    if let Some(r) = rules.iter().find(|r| r["code"] == *code) {
                        if step.tool == "ruff" && r["preview"] == true && !step.settings.preview {
                            step.notes.push(format!("{code} requires Ruff preview"));
                        }
                    } else if !rules.iter().any(|r| {
                        r["group"] == *code
                            || (step.tool == "ruff"
                                && r["code"].as_str().is_some_and(|v| v.starts_with(code)))
                    }) {
                        step.notes
                            .push(format!("{code} missing from catalog {}", step.catalog));
                    }
                }
            }
        }
    }
    Ok(())
}
