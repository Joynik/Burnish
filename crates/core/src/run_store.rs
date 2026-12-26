//! Store bounded diagnostic pages separately from raw output. All writes share the run transaction.
use crate::diagnostics::Finding;
use crate::{engine::Run, history};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde_json::json;

const PAGE: usize = 100;

pub(crate) fn ensure_ranks(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS run_ranks(run INTEGER PRIMARY KEY, body TEXT NOT NULL);
 CREATE TRIGGER IF NOT EXISTS clear_ranks AFTER DELETE ON runs BEGIN DELETE FROM run_ranks WHERE run=OLD.id; END;")?;
    Ok(())
}
pub fn migrate(db: &Connection) -> Result<()> {
    ensure_ranks(db)?;
    db.execute_batch("ALTER TABLE runs ADD COLUMN coverage TEXT;
        ALTER TABLE runs ADD COLUMN bytes INTEGER NOT NULL DEFAULT 0;
        CREATE INDEX compatible_run ON runs(project,coverage,pinned DESC,id DESC);
        CREATE TABLE run_pages(run INTEGER NOT NULL,step INTEGER NOT NULL,page INTEGER NOT NULL,body TEXT NOT NULL,PRIMARY KEY(run,step,page));
        CREATE TABLE run_streams(run INTEGER NOT NULL,step INTEGER NOT NULL,original TEXT NOT NULL,stderr TEXT NOT NULL,PRIMARY KEY(run,step));
        CREATE TABLE run_plans(run INTEGER PRIMARY KEY,body TEXT NOT NULL);
        CREATE TRIGGER clear_parts AFTER DELETE ON runs BEGIN
            DELETE FROM run_pages WHERE run=OLD.id;
            DELETE FROM run_streams WHERE run=OLD.id;
            DELETE FROM run_plans WHERE run=OLD.id;
        END;")?;
    let mut last = 0;
    loop {
        let mut stmt = db.prepare("SELECT id,body FROM runs WHERE id>? ORDER BY id LIMIT 1")?;
        let mut rows = stmt.query([last])?;
        let Some(row) = rows.next()? else { break };
        last = row.get(0)?;
        let mut run: Run = serde_json::from_str(&row.get::<_, String>(1)?)?;
        run.id = last;
        drop(rows);
        write(db, &run)?;
    }
    db.execute_batch("PRAGMA user_version=4;")?;
    Ok(())
}

pub(crate) fn split_stderr(db: &Connection) -> Result<()> {
    db.execute_batch("ALTER TABLE run_streams ADD COLUMN stderr TEXT NOT NULL DEFAULT ''")?;
    let mut last = 0i64;
    loop {
        let mut stmt = db.prepare("SELECT id,body FROM runs WHERE id>? ORDER BY id LIMIT 1")?;
        let mut rows = stmt.query([last])?;
        let Some(row) = rows.next()? else { break };
        last = row.get(0)?;
        let mut summary: serde_json::Value = serde_json::from_str(&row.get::<_, String>(1)?)?;
        drop(rows);
        let reports = summary["reports"]
            .as_array_mut()
            .ok_or_else(|| anyhow::anyhow!("invalid history summary"))?;
        for (index, r) in reports.iter_mut().enumerate() {
            let raw = r["stderr"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("missing stderr"))?;
            ensure!(
                db.execute(
                    "UPDATE run_streams SET stderr=? WHERE run=? AND step=?",
                    params![raw, last, index as i64]
                )? == 1,
                "missing tool stream"
            );
            r["stderr"] = excerpt(raw).into();
        }
        db.execute(
            "UPDATE runs SET body=? WHERE id=?",
            params![summary.to_string(), last],
        )?;
    }
    db.execute_batch("PRAGMA user_version=4;")?;
    Ok(())
}
fn excerpt(text: &str) -> &str {
    &text[..text.floor_char_boundary(2048.min(text.len()))]
}
pub fn write(db: &Connection, run: &Run) -> Result<()> {
    let plan = serde_json::to_string(&run.plan)?;
    let mut bytes = plan.len();
    db.execute("INSERT INTO run_plans VALUES(?,?)", params![run.id, plan])?;
    let mut pages = db.prepare("INSERT INTO run_pages VALUES(?,?,?,?)")?;
    let mut save = |step: i64, rows: &[crate::diagnostics::Finding]| -> Result<()> {
        for (page, chunk) in rows.chunks(PAGE).enumerate() {
            let content = serde_json::to_string(chunk)?;
            bytes += content.len();
            pages.execute(params![run.id, step, page as i64, content])?;
        }
        Ok(())
    };
    save(-1, &run.resolved)?;
    let mut reports = vec![];
    let mut rank_index = Vec::new();
    for (index, r) in run.reports.iter().enumerate() {
        save(index as i64, &r.findings)?;
        db.execute(
            "INSERT INTO run_streams(run,step,original,stderr) VALUES(?,?,?,?)",
            params![run.id, index as i64, r.original, r.stderr],
        )?;
        let ranks: Vec<_> = r
            .findings
            .chunks(PAGE)
            .map(|rows| {
                let mut counts = [0usize; 4];
                for f in rows {
                    counts[f.severity.rank()] += 1;
                }
                counts
            })
            .collect();
        rank_index.push(ranks);
        reports.push(json!({"tool":r.tool,"status":r.status,"stderr":excerpt(&r.stderr),"original":"","findings":[],"count":r.findings.len()}));
    }
    let index = serde_json::to_string(&rank_index)?;
    bytes += index.len();
    db.execute("INSERT INTO run_ranks VALUES(?,?)", params![run.id, index])?;
    bytes += run
        .reports
        .iter()
        .map(|r| r.original.len() + r.stderr.len())
        .sum::<usize>();
    let body=json!({"id":run.id,"project":run.project,"targets":run.targets,"timings":run.timings,"snapshot":run.snapshot,
        "git_scope":run.git_scope,"warning":run.warning,"compared_to":run.compared_to,"resolved_count":run.resolved.len(),
        "incomplete":!history::complete(run),"plan":[],"reports":reports}).to_string();
    let coverage = if history::pin_blocker(run).is_none() {
        Some(history::coverage(run)?.to_string())
    } else {
        None
    };
    db.execute(
        "UPDATE runs SET body=?,coverage=?,bytes=? WHERE id=?",
        params![body, coverage, (bytes + body.len()) as i64, run.id],
    )?;
    Ok(())
}

pub(crate) fn metadata(db: &Connection, id: i64) -> Result<(Run, serde_json::Value)> {
    let (body, plan): (String, String) = db.query_row(
        "SELECT r.body,p.body FROM runs r JOIN run_plans p ON p.run=r.id WHERE r.id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut run: Run = serde_json::from_str(&body)?;
    run.plan = serde_json::from_str(&plan)?;
    Ok((run, serde_json::from_str(&body)?))
}
pub fn read(db: &Connection, id: i64, original: bool) -> Result<Run> {
    load_pages(
        db,
        id,
        if original {
            Contents::Full
        } else {
            Contents::Findings
        },
    )
}

// A baseline needs only findings that were active in that run.
pub(crate) fn baseline(db: &Connection, id: i64) -> Result<Run> {
    load_pages(db, id, Contents::Baseline)
}

#[derive(PartialEq)]
enum Contents {
    Baseline,
    Findings,
    Full,
}

fn load_pages(db: &Connection, id: i64, contents: Contents) -> Result<Run> {
    let (mut run, summary) = metadata(db, id)?;
    let include_resolved = contents != Contents::Baseline;
    let mut stmt =
        db.prepare("SELECT step,body FROM run_pages WHERE run=? AND step>=? ORDER BY step,page")?;
    let mut pages = stmt.query(params![id, if include_resolved { -1 } else { 0 }])?;
    while let Some(page) = pages.next()? {
        let step: i64 = page.get(0)?;
        let findings: Vec<crate::diagnostics::Finding> =
            serde_json::from_str(&page.get::<_, String>(1)?)?;
        if step == -1 {
            run.resolved.extend(findings);
        } else {
            ensure!(
                (step as usize) < run.reports.len(),
                "invalid diagnostic page"
            );
            run.reports[step as usize].findings.extend(findings);
        }
    }
    ensure!(
        !include_resolved || summary["resolved_count"] == run.resolved.len(),
        "missing resolved diagnostics"
    );
    for (step, report) in run.reports.iter_mut().enumerate() {
        ensure!(
            summary["reports"][step]["count"] == report.findings.len(),
            "missing diagnostic page"
        );
        if contents == Contents::Full {
            (report.original, report.stderr) = db.query_row(
                "SELECT original,stderr FROM run_streams WHERE run=? AND step=?",
                params![id, step as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
        }
    }
    Ok(run)
}

pub struct Window {
    pub run: Run,
    pub total: usize,
    pub resolved: usize,
}

/// Fast path for execution-order pages. User exclusions require the normal live projection.
pub fn window(
    db: &Connection,
    id: i64,
    offset: usize,
    limit: usize,
    tool: Option<&str>,
    by_severity: bool,
) -> Result<Option<Window>> {
    let (mut run, summary) = metadata(db, id)?;
    let excluded: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM exclusions WHERE project=?)",
        [&run.project],
        |r| r.get(0),
    )?;
    if excluded&&db.query_row("SELECT EXISTS(SELECT 1 FROM exclusions WHERE project=? AND disabled=0 AND (expires IS NULL OR expires>unixepoch()))",[&run.project],|r|r.get::<_,bool>(0))? {
        return Ok(None);
    }
    if by_severity {
        return severity_window(db, run, &summary, tool, offset, limit);
    }
    let mut total = 0usize;
    let mut stmt = db.prepare("SELECT body FROM run_pages WHERE run=? AND step=? AND page=?")?;
    for (step, report) in run.reports.iter_mut().enumerate() {
        if tool.is_some_and(|t| t != report.tool) {
            continue;
        }
        let count = summary["reports"][step]["count"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing count"))? as usize;
        let from = offset.saturating_sub(total).min(count);
        let to = offset
            .saturating_add(limit)
            .saturating_sub(total)
            .min(count);
        for page in from / PAGE..to.div_ceil(PAGE) {
            if from == to {
                break;
            }
            let body: String =
                stmt.query_row(params![id, step as i64, page as i64], |row| row.get(0))?;
            let chunk: Vec<crate::diagnostics::Finding> = serde_json::from_str(&body)?;
            let start = from.saturating_sub(page * PAGE);
            let end = (to - page * PAGE).min(PAGE);
            ensure!(end <= chunk.len(), "incomplete diagnostic page");
            report
                .findings
                .extend(chunk.into_iter().take(end).skip(start));
        }
        total += count;
    }
    Ok(Some(Window {
        run,
        total,
        resolved: summary["resolved_count"].as_u64().unwrap_or_default() as usize,
    }))
}

/// Count rank buckets before loading any page. Older summaries use the full reader.
fn severity_window(
    db: &Connection,
    mut run: Run,
    summary: &serde_json::Value,
    tool: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<Option<Window>> {
    use rusqlite::OptionalExtension;
    let Some(index) = db
        .query_row("SELECT body FROM run_ranks WHERE run=?", [run.id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
    else {
        return Ok(None);
    };
    let index: Vec<Vec<[usize; 4]>> = serde_json::from_str(&index)?;
    ensure!(index.len() == run.reports.len(), "missing severity index");
    let mut buckets = Vec::new();
    let mut total = 0usize;
    for (step, report) in run.reports.iter().enumerate() {
        if tool.is_some_and(|t| t != report.tool) {
            continue;
        }
        let meta = &summary["reports"][step];
        let pages = &index[step];
        let count = pages.iter().flatten().sum::<usize>();
        ensure!(meta["count"] == count, "inconsistent severity counts");
        total += count;
        buckets.push((step, pages));
    }
    let mut read = db.prepare("SELECT body FROM run_pages WHERE run=? AND step=? AND page=?")?;
    let mut skip = offset;
    let mut needed = limit;
    'ranks: for rank in 0..4 {
        for (step, pages) in &buckets {
            for (page, counts) in pages.iter().enumerate() {
                if needed == 0 {
                    break 'ranks;
                }
                let n = counts[rank];
                if skip >= n {
                    skip -= n;
                    continue;
                }
                let body: String =
                    read.query_row(params![run.id, *step as i64, page as i64], |row| row.get(0))?;
                let mut chunk: Vec<Finding> = serde_json::from_str(&body)?;
                chunk.retain(|f| f.severity.rank() == rank);
                ensure!(chunk.len() == n, "inconsistent diagnostic page");
                let take = (n - skip).min(needed);
                run.reports[*step]
                    .findings
                    .extend(chunk.into_iter().skip(skip).take(take));
                skip = 0;
                needed -= take;
            }
        }
    }
    Ok(Some(Window {
        run,
        total,
        resolved: summary["resolved_count"].as_u64().unwrap_or_default() as usize,
    }))
}

/// Read only the chunk containing a stable one-based agent or desktop number.
pub fn finding(db: &Connection, id: i64, number: usize) -> Result<(Run, Finding)> {
    let tx = db.unchecked_transaction()?;
    let (run, meta) = metadata(&tx, id)?;
    let mut offset = number
        .checked_sub(1)
        .context("finding numbers start at 1")?;
    let mut step = -1i64;
    for (i, report) in meta["reports"]
        .as_array()
        .context("missing reports")?
        .iter()
        .enumerate()
    {
        let count = report["count"].as_u64().context("missing count")? as usize;
        if offset < count {
            step = i as i64;
            break;
        }
        offset -= count;
    }
    ensure!(
        step >= 0 || offset < meta["resolved_count"].as_u64().unwrap_or_default() as usize,
        "unknown finding"
    );
    let raw: String = tx.query_row(
        "SELECT body FROM run_pages WHERE run=? AND step=? AND page=?",
        params![id, step, (offset / PAGE) as i64],
        |r| r.get(0),
    )?;
    let mut row = serde_json::from_str::<Vec<Finding>>(&raw)?
        .into_iter()
        .nth(offset % PAGE)
        .context("missing finding")?;
    row.excluded =
        step >= 0 && crate::exclusions::Index::load(&tx, &run.project)?.matches(&row, |_| {});
    Ok((run, row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn old_database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE runs(id INTEGER PRIMARY KEY,project TEXT,body TEXT,pinned INTEGER DEFAULT 0);PRAGMA user_version=2;").unwrap();
        db
    }
    fn legacy(n: usize) -> String {
        let row = json!({"tool":"ruff","file":"lib.py","code":"F401","line":1,"column":2,"severity":"warning","message":"unused"});
        json!({"id":0,"project":"/project","plan":[{"tool":"ruff","executable":"ruff","source":"global","profile":"a","profile_source":"global","preset":"a","settings":{},"directory":"/project"}],
            "reports":[{"tool":"ruff","status":"findings","original":"original\n".repeat(n),"stderr":"","findings":vec![row;n]}]}).to_string()
    }

    #[test]
    fn migration_is_atomic_if_a_later_record_is_unreadable() {
        let db = old_database();
        let old = legacy(1);
        db.execute("INSERT INTO runs(body) VALUES(?),('corrupt')", [&old])
            .unwrap();
        {
            let tx = db.unchecked_transaction().unwrap();
            assert!(migrate(&tx).is_err());
        }
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            db.query_row("SELECT body FROM runs WHERE id=1", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            old
        );
        assert!(db.prepare("SELECT * FROM run_pages").is_err());
    }

    #[test]
    fn large_legacy_run_preserves_pages_pin_and_original() {
        let db = old_database();
        let body = legacy(20_000);
        db.execute(
            "INSERT INTO runs(project,body,pinned) VALUES('/project',?,1)",
            [&body],
        )
        .unwrap();
        let start = Instant::now();
        let tx = db.unchecked_transaction().unwrap();
        migrate(&tx).unwrap();
        tx.commit().unwrap();
        let migrated = start.elapsed();
        let start = Instant::now();
        let light = read(&db, 1, false).unwrap();
        let loaded = start.elapsed();
        assert_eq!(light.reports[0].findings.len(), 20_000);
        assert!(light.reports[0].original.is_empty());
        assert_eq!(
            read(&db, 1, true).unwrap().reports[0].original,
            "original\n".repeat(20_000)
        );
        let count: i64 = db
            .query_row("SELECT count(*) FROM run_pages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 200);
        db.execute_batch("CREATE TABLE exclusions(project TEXT)")
            .unwrap();
        for offset in [0, 95, 19997, 20001] {
            let opts = || {
                serde_json::from_value(json!({"format":"json","offset":offset,"limit":12})).unwrap()
            };
            let expected = crate::output::render(&light, opts()).unwrap();
            let actual = crate::output::saved(&db, 1, opts()).unwrap();
            assert_eq!(actual.stdout, expected.stdout);
        }

        let summary: i64 = db
            .query_row("SELECT length(body) FROM runs WHERE pinned=1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(summary < 1024);
        eprintln!(
            "20000 findings: legacy {} bytes, summary {summary} bytes, migration {migrated:?}, structured read {loaded:?}",
            body.len()
        );
        db.execute("DELETE FROM runs", []).unwrap();
        for table in ["run_pages", "run_plans", "run_streams"] {
            assert_eq!(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}
