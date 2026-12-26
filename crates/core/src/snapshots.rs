//! Session-local names are short-lived references to immutable saved runs, independent of pins.
use crate::{engine::Run, history};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};

#[derive(Default, Clone, Debug, serde::Deserialize, serde::Serialize, clap::Args)]
#[serde(default)]
pub struct Comparison {
    #[arg(long)]
    pub save_as: Option<String>,
    #[arg(long)]
    pub compare: Option<String>,
    #[arg(long)]
    pub session: Option<String>,
}
fn numeric(name: &str) -> bool {
    name.bytes().all(|c| c.is_ascii_digit())
}
impl Comparison {
    fn namespace(&self) -> &str {
        self.session.as_deref().unwrap_or("default")
    }
    pub fn validate(&self) -> Result<()> {
        for id in [
            self.save_as.as_deref(),
            self.compare.as_deref(),
            self.session.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            ensure!(
                (1..=80).contains(&id.len())
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
                "invalid snapshot name or session"
            );
        }
        ensure!(
            !self.save_as.as_ref().is_some_and(|s| numeric(s)),
            "numeric snapshot names are reserved for run IDs"
        );
        Ok(())
    }
    pub fn previous(&self, db: &Connection, run: &Run) -> Result<Option<Run>> {
        let Some(name) = &self.compare else {
            return Ok(None);
        };
        let id = if numeric(name) {
            name.parse::<i64>().context("invalid run ID")?
        } else {
            db.query_row("SELECT run FROM snapshots WHERE project=?1 AND session=?2 AND name=?3 AND expires>unixepoch()",params![run.project,self.namespace(),name],|r|r.get(0)).context("snapshot missing or expired")?
        };
        let previous = crate::run_store::baseline(db, id)?;
        ensure!(
            previous.project == run.project
                && history::pin_blocker(&previous).is_none()
                && history::coverage(&previous)? == history::coverage(run)?,
            "incompatible comparison scope or configuration"
        );
        Ok(Some(previous))
    }
    pub fn save(&self, db: &Connection, run: &Run) -> Result<()> {
        db.execute("DELETE FROM snapshots WHERE expires<=unixepoch()", [])?;
        if let Some(name) = &self.save_as {
            ensure!(
                history::pin_blocker(run).is_none(),
                "cannot save an incomplete or externally configured baseline"
            );
            db.execute("INSERT INTO snapshots(project,session,name,run,expires) VALUES(?,?,?,?,unixepoch()+604800)
              ON CONFLICT(project,session,name) DO UPDATE SET run=excluded.run,expires=excluded.expires",params![run.project,self.namespace(),name,run.id])?;
        }
        Ok(())
    }
}
