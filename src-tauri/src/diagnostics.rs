use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Finding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default)]
    pub change: crate::outcome::Change,
    #[serde(default)]
    pub excluded: bool,
    pub tool: String,
    pub file: String,
    pub line: u64,
    pub column: u64,
    pub code: String,
    pub message: String,
    pub severity: crate::outcome::Severity,
}
impl Finding {
    pub fn compact(&self) -> String {
        format!(
            "{}:{}:{} {} {} {} {}",
            self.file,
            self.line,
            self.column,
            self.severity,
            self.tool,
            self.code,
            self.message.replace(['\n', '\r'], " ")
        )
    }
}
pub fn ruff(raw: &str, project: &Path) -> Result<Vec<Finding>> {
    let rows: Vec<Value> = serde_json::from_str(raw).context("invalid Ruff JSON")?;
    rows.iter()
        .map(|r| {
            let file = Path::new(r["filename"].as_str().context("missing filename")?);
            let code = r["code"].as_str().context("missing rule")?.to_owned();
            Ok(Finding {
                fingerprint: None,
                change: Default::default(),
                excluded: false,
                tool: "ruff".into(),
                file: file
                    .strip_prefix(project)
                    .unwrap_or(file)
                    .to_string_lossy()
                    .into_owned(),
                line: r["location"]["row"].as_u64().context("missing row")?,
                column: r["location"]["column"].as_u64().context("missing column")?,
                message: r["message"].as_str().context("missing message")?.into(),
                severity: if code.starts_with("F8") || code == "invalid-syntax" {
                    crate::outcome::Severity::Error
                } else {
                    crate::outcome::Severity::Warning
                },
                code,
            })
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_is_not_clean() {
        for input in ["", "{}", "[{}]"] {
            assert!(ruff(input, Path::new(".")).is_err())
        }
    }
    #[test]
    fn empty_is_clean() {
        assert!(ruff("[]", Path::new(".")).unwrap().is_empty())
    }
}
