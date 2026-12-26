use super::{Run, Snapshot, Step};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Rules,
    Selectors,
    Tool,
    Catalog,
    Profile,
    Options,
    Executable,
    Runner,
    Revision,
    Order,
    Targets,
    Git,
    Runtime,
    Platform,
    Isolation,
    Cache,
    Temporary,
    Burnish,
}

#[derive(Serialize)]
pub struct Difference {
    pub field: Field,
    pub name: String,
    pub before: String,
    pub after: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}
impl Difference {
    pub fn changed(&self) -> bool {
        self.before != self.after || !self.added.is_empty() || !self.removed.is_empty()
    }
}
fn selectors(step: &Step) -> BTreeSet<String> {
    step.settings
        .rules
        .iter()
        .cloned()
        .chain(step.settings.ignore.iter().map(|v| format!("!{v}")))
        .collect()
}

fn options(s: &Step) -> String {
    let p = &s.settings;
    let mut flags = vec![format!("{}s", p.timeout), p.directory.clone()];
    for (enabled, key) in [
        (p.project_mode, "project"),
        (p.preview, "preview"),
        (p.errors_only, "errors_only"),
        (p.stop_on_error, "stop_on_error"),
        (p.stop_on_findings, "stop_on_findings"),
    ] {
        if enabled {
            flags.push(key.into());
        }
    }
    if let Some(scope) = &s.web_scope {
        flags.push(scope.clone());
    }
    flags.join(" · ")
}

#[derive(Default)]
struct Rows(Vec<Difference>);
impl Rows {
    fn pair(&mut self, field: Field, name: &str, a: impl ToString, b: impl ToString) {
        let (before, after) = (a.to_string(), b.to_string());
        if before.is_empty() && after.is_empty() {
            return;
        }
        self.0.push(Difference {
            field,
            name: name.into(),
            before,
            after,
            added: vec![],
            removed: vec![],
        })
    }
    fn rules(&mut self, field: Field, name: &str, a: &BTreeSet<String>, b: &BTreeSet<String>) {
        self.0.push(Difference {
            field,
            name: name.into(),
            before: a.len().to_string(),
            after: b.len().to_string(),
            added: b.difference(a).cloned().collect(),
            removed: a.difference(b).cloned().collect(),
        });
    }
    fn tool(&mut self, old: &Run, new: &Snapshot, step: &Step) {
        let name = &step.tool;
        let Some(prior) = old.plan.iter().find(|s| s.tool == *name) else {
            self.pair(Field::Tool, name, "", &step.preset);
            return;
        };
        let a = selectors(prior);
        let b = selectors(step);
        if let (Some(previous), Some(current)) = (
            old.snapshot.as_ref().and_then(|s| s.rules.get(name)),
            new.rules.get(name),
        ) {
            self.rules(Field::Rules, name, previous, current);
            if a != b
                && (previous == current
                    || [prior, step]
                        .iter()
                        .any(|s| s.coverage.as_ref().is_some_and(|c| !c.missing.is_empty())))
            {
                self.rules(Field::Selectors, name, &a, &b);
            }
        } else if !a.is_empty() || !b.is_empty() {
            self.rules(Field::Selectors, name, &a, &b);
        }
        self.pair(Field::Tool, name, &prior.version, &step.version);
        self.pair(Field::Catalog, name, &prior.catalog, &step.catalog);
        self.pair(
            Field::Profile,
            name,
            format!("{} / {}", prior.profile, prior.preset),
            format!("{} / {}", step.profile, step.preset),
        );
        self.pair(Field::Options, name, options(prior), options(step));
        self.pair(
            Field::Executable,
            name,
            prior.executable.display(),
            step.executable.display(),
        );
        let runner = |s: &Step| {
            s.launcher
                .as_ref()
                .map_or_else(String::new, |v| format!("{} · {}", s.runner, v.display()))
        };
        self.pair(Field::Runner, name, runner(prior), runner(step));
        if prior.version == step.version
            && prior.executable == step.executable
            && prior.revision != step.revision
        {
            self.pair(Field::Revision, name, &prior.revision, &step.revision);
        }
    }
}

pub(super) fn compare(
    old: &Run,
    new: &Snapshot,
    plan: &[Step],
    targets: &[String],
) -> Vec<Difference> {
    let mut rows = Rows::default();
    for step in plan {
        rows.tool(old, new, step);
    }
    for step in &old.plan {
        if !plan.iter().any(|s| s.tool == step.tool) {
            rows.pair(Field::Tool, &step.tool, &step.preset, "");
        }
    }
    let order = |steps: &[Step]| {
        steps
            .iter()
            .map(|s| s.tool.as_str())
            .collect::<Vec<_>>()
            .join(" → ")
    };
    if old.plan.len() > 1 && plan.len() == old.plan.len() {
        rows.pair(Field::Order, "", order(&old.plan), order(plan));
    }
    if old.targets != targets {
        let names = |list: &[String]| {
            list.iter()
                .map(|p| p.strip_prefix(&old.project).unwrap_or(p))
                .collect::<Vec<_>>()
                .join(", ")
        };
        rows.pair(Field::Targets, "", names(&old.targets), names(targets));
    }
    if let Some(prior) = &old.snapshot {
        rows.pair(
            Field::Git,
            "",
            prior.git.as_deref().unwrap_or_default(),
            new.git.as_deref().unwrap_or_default(),
        );
        for key in prior
            .runtimes
            .keys()
            .chain(new.runtimes.keys())
            .collect::<BTreeSet<_>>()
        {
            rows.pair(
                Field::Runtime,
                key,
                prior.runtimes.get(key).cloned().unwrap_or_default(),
                new.runtimes.get(key).cloned().unwrap_or_default(),
            );
        }
        rows.pair(Field::Platform, "", &prior.platform, &new.platform);
        rows.pair(Field::Isolation, "", &prior.isolation, &new.isolation);
        rows.pair(Field::Burnish, "", &prior.burnish, &new.burnish);
        rows.pair(Field::Cache, "", prior.cache.display(), new.cache.display());
        rows.pair(
            Field::Temporary,
            "",
            prior.temporary.display(),
            new.temporary.display(),
        );
    }
    rows.0.sort_by_key(|r| !r.changed());
    rows.0
}
