use crate::diagnostics::Finding;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Parser {
    pub format: String,
    pub records: String,
    pub pattern: String,
    pub fields: BTreeMap<String, String>,
    pub severity: BTreeMap<String, String>,
}
fn field<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |row, k| {
        if let Ok(i) = k.parse::<usize>() {
            row.get(i)
        } else {
            row.get(k)
        }
    })
}
impl Parser {
    fn record(&self, row: &Value, tool: &str, root: &Path) -> Result<Finding> {
        let get = |key: &str| field(row, self.fields.get(key).map_or(key, String::as_str));
        let number = |key: &str| {
            get(key)
                .and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok()))
                .unwrap_or(0)
        };
        let text = |key: &str| get(key).and_then(Value::as_str).unwrap_or_default();
        let message = text("message");
        ensure!(!message.is_empty(), "missing message");
        let severity = text("severity");
        let path = Path::new(text("file").strip_prefix("file://").unwrap_or(text("file")));
        Ok(Finding {
            change: String::new(),
            excluded: false,
            tool: tool.into(),
            file: path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned(),
            line: number("line"),
            column: number("column"),
            code: text("rule").into(),
            message: message.into(),
            severity: self.severity.get(severity).cloned().unwrap_or_else(|| {
                match severity {
                    "error" | "critical" | "major" => "error",
                    "warning" | "minor" => "warning",
                    "" | "note" => "info",
                    other => other,
                }
                .into()
            }),
        })
    }
    pub fn parse(&self, raw: &str, tool: &str, root: &Path) -> Result<(Vec<Finding>, usize)> {
        ensure!(raw.len() <= 16 * 1024 * 1024, "sample too large");
        let mut rows = vec![];
        let mut invalid = 0;
        let mut add = |v: &Value| match self.record(v, tool, root) {
            Ok(f) => rows.push(f),
            Err(_) => invalid += 1,
        };
        match self.format.as_str() {
            "text" => return Ok((rows, 0)),
            "json" => {
                let v: Value = serde_json::from_str(raw)?;
                let array = if self.records.is_empty() {
                    &v
                } else {
                    field(&v, &self.records).context("missing records")?
                };
                for x in array.as_array().context("expected array")? {
                    add(x)
                }
            }
            "jsonl" => {
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    add(&serde_json::from_str(line).unwrap_or_default())
                }
            }
            "regex" => {
                let re = regex::RegexBuilder::new(&self.pattern)
                    .size_limit(2_000_000)
                    .build()?;
                ensure!(
                    re.capture_names().flatten().any(|s| s == "message"),
                    "expected named message capture"
                );
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    let mut obj = json!({});
                    if let Some(m) = re.captures(line) {
                        for k in re.capture_names().flatten() {
                            if let Some(v) = m.name(k) {
                                obj[k] = json!(v.as_str())
                            }
                        }
                    }
                    add(&obj)
                }
            }
            "sarif" => {
                let v: Value = serde_json::from_str(raw)?;
                let runs = v["runs"].as_array().context("missing SARIF runs")?;
                for run in runs {
                    for r in run["results"].as_array().context("missing SARIF results")? {
                        let l = &r["locations"][0]["physicalLocation"];
                        add(
                            &json!({"message":r["message"]["text"],"rule":r["ruleId"],"severity":r["level"],"file":l["artifactLocation"]["uri"],"line":l["region"]["startLine"],"column":l["region"]["startColumn"]}),
                        )
                    }
                }
            }
            _ => anyhow::bail!("unsupported format"),
        }
        ensure!(invalid == 0 || !rows.is_empty(), "no usable records");
        Ok((rows, invalid))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        for (fmt, input) in [
            ("json", r#"[{"message":"ok"}]"#),
            ("jsonl", r#"{"message":"ok"}"#),
            ("regex", "ok"),
            (
                "sarif",
                r#"{"runs":[{"results":[{"message":{"text":"ok"}}]}]}"#,
            ),
        ] {
            let p = Parser {
                format: fmt.into(),
                pattern: "(?P<message>.+)".into(),
                ..Default::default()
            };
            assert_eq!(
                p.parse(input, "t", Path::new("/p")).unwrap().0[0].message,
                "ok"
            );
        }
    }
    #[test]
    fn partial() {
        let p = Parser {
            format: "jsonl".into(),
            ..Default::default()
        };
        assert_eq!(
            p.parse("{\"message\":\"hello\"}\nbad", "t", Path::new("/p"))
                .unwrap()
                .1,
            1
        );
        assert!(p.parse("bad", "t", Path::new("/p")).is_err());
    }
}
