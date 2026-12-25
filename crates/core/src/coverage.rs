//! A selector can expand to many rules. Catalog matches do not prove execution.
use crate::settings::Preset;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct RuleCoverage {
    pub requested: usize,
    pub catalog_matches: usize,
    pub missing: Vec<String>,
    pub preview_required: Vec<String>,
    pub version_matches: bool,
    pub verified_active: Option<usize>,
}

pub(crate) fn score(tool: &str, id: &str, code: &str, group: &str) -> Option<usize> {
    if id == code {
        Some(usize::MAX)
    } else if id.eq_ignore_ascii_case("all") {
        Some(0)
    } else if (tool == "ruff" && !id.is_empty() && code.starts_with(id))
        || (tool == "clippy" && id == group)
    {
        Some(id.len())
    } else {
        None
    }
}

pub fn inspect(
    tool: &str,
    preset: &Preset,
    rules: &[Value],
    version_matches: bool,
) -> RuleCoverage {
    evaluate(tool, preset, rules, version_matches, |_| {})
}
pub fn selected(tool: &str, preset: &Preset, rules: &[Value]) -> BTreeSet<String> {
    let mut codes = BTreeSet::new();
    if !preset.disabled && !preset.project_mode {
        evaluate(tool, preset, rules, true, |code| {
            codes.insert(code.to_owned());
        });
    }
    codes
}
fn evaluate(
    tool: &str,
    preset: &Preset,
    rules: &[Value],
    version_matches: bool,
    mut record: impl FnMut(&str),
) -> RuleCoverage {
    let mut missing = preset
        .rules
        .iter()
        .chain(&preset.ignore)
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut result = RuleCoverage {
        requested: preset.rules.iter().collect::<BTreeSet<_>>().len(),
        version_matches,
        ..Default::default()
    };
    for rule in rules {
        let Some(code) = rule["code"].as_str() else {
            continue;
        };
        let group = rule["group"].as_str().unwrap_or_default();
        let mut best = |list: &[String]| {
            list.iter()
                .filter_map(|id| {
                    let weight = score(tool, id, code, group)?;
                    missing.remove(id);
                    Some(weight)
                })
                .max()
        };
        let selected = best(&preset.rules);
        let ignored = best(&preset.ignore);
        if selected <= ignored {
            continue;
        }
        if tool == "ruff" && rule["preview"] == true {
            if selected != Some(usize::MAX) {
                continue;
            }
            if !preset.preview {
                result.preview_required.push(code.to_owned());
                continue;
            }
        }
        record(code);
        result.catalog_matches += 1;
    }
    result.missing = missing.into_iter().collect();
    result
}
#[test]
fn selectors_deduplicate_ignore_and_do_not_claim_runtime_evidence() {
    let rules = serde_json::json!([{"code":"F401"},{"code":"F402"},{"code":"E1","preview":true}]);
    let p = Preset {
        rules: vec!["F".into(), "F401".into(), "E1".into(), "OLD".into()],
        ignore: vec!["F4".into()],
        ..Default::default()
    };
    let result = inspect("ruff", &p, rules.as_array().unwrap(), false);
    assert_eq!(result.catalog_matches, 1);
    assert_eq!(result.missing, ["OLD"]);
    assert_eq!(result.preview_required, ["E1"]);
    assert_eq!(result.verified_active, None);
    assert!(!result.version_matches);
}
