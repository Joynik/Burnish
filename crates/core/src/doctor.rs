//! Probe only first-party integrations, inside the same isolation boundary as a check.
use crate::{engine, packs, plan::Step, settings::Settings};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn inspect(steps: &mut [Step], s: &Settings, project: &Path) -> Result<()> {
    preflight(steps, s, project, None).map(|_| ())
}

mod cache;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Probe {
    matched: Option<std::collections::BTreeSet<String>>,
    version: String,
    catalog: String,
    notes: Vec<String>,
    coverage: Option<crate::coverage::RuleCoverage>,
}

pub(crate) fn preflight(
    steps: &mut [Step],
    s: &Settings,
    project: &Path,
    base: Option<&Path>,
) -> Result<usize> {
    let mut reused = 0;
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
        // Resolve the active slot once. Installed data always goes through signature checks.
        let active = if capabilities.catalog {
            crate::signed::slot(&root, "rules", &step.tool)?.active
        } else {
            None
        };
        let entry = base
            .filter(|_| active.is_none())
            .and_then(|base| cache::Entry::open(project, base, step, capabilities.catalog));
        let probe = if let Some(hit) = entry.as_ref().and_then(cache::Entry::load) {
            reused += 1;
            hit
        } else {
            let work = crate::workspace::Workspace::create(&temp)?;
            let result = probe(
                step,
                work.path(),
                &root,
                capabilities.catalog,
                active.as_deref(),
            )?;
            if let Some(entry) = entry {
                entry.store(step, &result);
            }
            result
        };
        step.version = probe.version;
        step.catalog = probe.catalog;
        step.matched = probe.matched;
        step.coverage = probe.coverage;
        step.notes.extend(probe.notes);
    }
    Ok(reused)
}

fn probe(
    step: &Step,
    work: &Path,
    root: &Path,
    catalog: bool,
    active: Option<&str>,
) -> Result<Probe> {
    let output = step.launch(work, None, &["--version"])?;
    ensure!(
        output.status.success(),
        "{} version check failed: {}",
        step.tool,
        String::from_utf8_lossy(&output.stderr)
    );
    let version = String::from_utf8(output.stdout)?
        .lines()
        .next()
        .context("no tool version")?
        .chars()
        .take(200)
        .collect();
    let mut result = Probe {
        version,
        ..Default::default()
    };
    if catalog {
        let pack = packs::read_active(root, &step.tool, active)?;
        result.catalog = pack["version"].as_str().unwrap_or_default().to_string();
        let upstream = pack["upstream"].as_str().unwrap_or_default();
        if result.version != upstream {
            result.notes.push(format!(
                "Catalog targets {upstream}. Installed version: {}",
                result.version
            ));
        }
        if step.settings.mode() == crate::outcome::ConfigMode::Burnish {
            let rules = pack["rules"].as_array().context("missing rules")?;
            let coverage = crate::coverage::inspect(
                &step.tool,
                &step.settings,
                rules,
                result.version == upstream,
            );
            for code in &coverage.missing {
                result
                    .notes
                    .push(format!("{code} missing from catalog {}", result.catalog));
            }
            for code in &coverage.preview_required {
                result.notes.push(format!("{code} requires Ruff preview"));
            }
            result.matched = Some(crate::coverage::selected(&step.tool, &step.settings, rules));
            result.coverage = Some(coverage);
        }
    }
    Ok(result)
}
