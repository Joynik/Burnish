//! Typed outcomes with stable wire names for existing SQLite history and CLI consumers.
use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! wire_enum {
    ($(#[$attr:meta])* $name:ident { $($(#[$vattr:meta])* $variant:ident => $wire:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        $(#[$attr])* pub enum $name { $(#[serde(rename=$wire)] $(#[$vattr])* $variant),+ }
        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $wire),+ }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }
    }
}

wire_enum!(StepStatus {
    Passed => "passed", Findings => "findings", Failed => "failed",
    Partial => "partial", ParseFailed => "parse failed", Skipped => "skipped",
    Cancelled => "cancelled", TimedOut => "timed out"
});
wire_enum!(#[derive(Default)] Change { #[default] Unknown => "", New => "new", Existing => "existing", Resolved => "resolved", Ambiguous => "ambiguous" });
wire_enum!(Source { Cli => "CLI", Desktop => "Desktop" });
wire_enum!(Author { Agent => "Agent", User => "User" });
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Severity {
    Error,
    Warning,
    Info,
    Custom(String),
}
impl From<String> for Severity {
    fn from(value: String) -> Self {
        match value.as_str() {
            "error" => Self::Error,
            "warning" => Self::Warning,
            "info" => Self::Info,
            _ => Self::Custom(value),
        }
    }
}
impl From<Severity> for String {
    fn from(value: Severity) -> String {
        value.to_string()
    }
}
impl Severity {
    pub(crate) fn rank(&self) -> usize {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
            Self::Info => 2,
            Self::Custom(_) => 3,
        }
    }
    pub fn as_str(&self) -> &str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Custom(s) => s,
        }
    }
}
impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigMode {
    Burnish,
    Project,
}

impl StepStatus {
    pub const fn complete(self) -> bool {
        matches!(self, Self::Passed | Self::Findings)
    }
    pub fn failure(error: &anyhow::Error) -> Self {
        if error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut)
        {
            Self::TimedOut
        } else if error.to_string() == "cancelled" {
            Self::Cancelled
        } else {
            Self::Failed
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RunStatus {
    Clean = 0,
    Findings = 1,
    Incomplete = 2,
}
impl RunStatus {
    pub fn classify(complete: bool, findings: bool) -> Self {
        if !complete {
            Self::Incomplete
        } else if findings {
            Self::Findings
        } else {
            Self::Clean
        }
    }
    pub fn exit(self, selected: Self) -> u8 {
        if self == Self::Incomplete {
            2
        } else {
            selected as u8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stored_step_names_and_custom_levels_round_trip() {
        for name in [
            "passed",
            "findings",
            "failed",
            "partial",
            "parse failed",
            "cancelled",
            "skipped",
            "timed out",
        ] {
            let status: StepStatus = serde_json::from_value(name.into()).unwrap();
            assert_eq!(serde_json::to_value(status).unwrap(), name);
            assert_eq!(status.complete(), matches!(name, "passed" | "findings"));
        }
        let level: Severity = serde_json::from_value("advisory".into()).unwrap();
        assert_eq!(serde_json::to_value(level).unwrap(), "advisory");
    }
    #[test]
    fn timeout_is_distinct_from_output_overflow() {
        let timeout = std::io::Error::new(std::io::ErrorKind::TimedOut, "deadline");
        assert_eq!(
            StepStatus::failure(&anyhow::Error::new(timeout).context("step")),
            StepStatus::TimedOut
        );
        assert_eq!(
            StepStatus::failure(&anyhow::anyhow!("output limit exceeded")),
            StepStatus::Failed
        );
    }
    #[test]
    fn incomplete_always_dominates_selection() {
        for selected in [RunStatus::Clean, RunStatus::Findings, RunStatus::Incomplete] {
            assert_eq!(RunStatus::Incomplete.exit(selected), 2);
        }
        assert_eq!(RunStatus::Findings.exit(RunStatus::Clean), 0);
        assert_eq!(RunStatus::Clean.exit(RunStatus::Findings), 1);
    }
}
