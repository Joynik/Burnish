//! Probe only first-party integrations, inside the same isolation boundary as a check.
use crate::{engine, packs, plan::Step, settings::Settings};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn inspect(steps: &mut [Step], s: &Settings, project: &Path) -> Result<()> {
    crate::plan::doctor(steps, s)?;
    let root = engine::home()?;
    let temp = s.directory(&root, "temporary")?;
    engine::storage(&project.canonicalize()?, &temp)?;
    for step in steps {
        let capabilities = crate::adapters::resolve(&step.tool, s)?.capabilities()?;
        if let Some(value) = s.tools.get(&step.tool) {
            serde_json::from_value::<crate::custom::Tool>(value.clone())?
                .validate_variables(s, &project.canonicalize()?)?;
        }
        if !capabilities.probe_version {
            continue;
        }
        let work = crate::workspace::Workspace::create(&temp)?;
        let output = step.launch(work.path(), None, &["--version"])?;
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
        if capabilities.catalog {
            let pack = packs::read(&root, &step.tool)?;
            step.catalog = pack["version"].as_str().unwrap_or_default().to_string();
            let upstream = pack["upstream"].as_str().unwrap_or_default();
            if step.version != upstream {
                step.notes.push(format!(
                    "Catalog targets {upstream}. Installed version: {}",
                    step.version
                ));
            }
            if step.settings.mode() == crate::outcome::ConfigMode::Burnish {
                let rules = pack["rules"].as_array().context("missing rules")?;
                let coverage = crate::coverage::inspect(
                    &step.tool,
                    &step.settings,
                    rules,
                    step.version == upstream,
                );
                for code in &coverage.missing {
                    step.notes
                        .push(format!("{code} missing from catalog {}", step.catalog));
                }
                for code in &coverage.preview_required {
                    step.notes.push(format!("{code} requires Ruff preview"));
                }
                step.coverage = Some(coverage);
            }
        }
    }
    Ok(())
}
