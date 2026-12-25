//! Optional source evidence for matching repeated diagnostics. Never store source text.
use crate::{diagnostics::Finding, engine::Run, outcome::Change};
use std::{collections::HashMap, io::Read, path::Path};

const MAX_SOURCE: u64 = 4 * 1024 * 1024;

fn declaration(line: &str) -> Option<&str> {
    let line = line.strip_prefix("pub ").unwrap_or(line);
    let line = line.strip_prefix("async ").unwrap_or(line);
    ["def ", "class ", "fn ", "function ", "impl "]
        .iter()
        .find_map(|prefix| {
            let name = line
                .strip_prefix(prefix)?
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()?;
            (!name.is_empty()).then_some(name)
        })
}

pub(crate) fn read_source(root: &Path, relative: &str) -> Option<String> {
    let path = Path::new(relative);
    if !path
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let path = root.join(path).canonicalize().ok()?;
    if !path.starts_with(root) || !path.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_SOURCE {
        return None;
    }
    let mut source = String::new();
    file.take(MAX_SOURCE + 1).read_to_string(&mut source).ok()?;
    (source.len() as u64 <= MAX_SOURCE).then_some(source)
}

// Stable FNV-1a, only for disambiguation within a tool/file/rule/message group.
fn digest(names: &[(usize, &str)], line: &str) -> String {
    let mut value = 0xcbf29ce484222325u64;
    for part in names
        .iter()
        .map(|(_, name)| *name)
        .chain(line.split_whitespace())
    {
        for byte in part.bytes().chain([0]) {
            value = (value ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    format!("v1-{value:016x}")
}

pub fn capture(
    root: &Path,
    rows: &mut [Finding],
    hashes: &mut std::collections::BTreeMap<String, String>,
) {
    let mut files = HashMap::<String, Vec<&mut Finding>>::new();
    for row in rows.iter_mut().filter(|f| f.line > 0 && !f.file.is_empty()) {
        files.entry(row.file.clone()).or_default().push(row);
    }
    for (file, mut rows) in files {
        let Some(source) = read_source(root, &file) else {
            continue;
        };
        hashes.insert(file, crate::incremental::digest(source.as_bytes()));
        rows.sort_by_key(|r| std::cmp::Reverse(r.line));
        let mut names = Vec::new();
        for (index, line) in source.lines().enumerate() {
            let text = line.trim_start();
            if !text.is_empty() && !text.starts_with('#') && !text.starts_with("//") {
                let indent = line.len() - text.len();
                while names.last().is_some_and(|(level, _)| *level >= indent) {
                    names.pop();
                }
                if let Some(name) = declaration(text) {
                    names.push((indent, name));
                }
            }
            while rows.last().is_some_and(|f| f.line == index as u64 + 1) {
                if let Some(row) = rows.pop()
                    && !text.is_empty()
                {
                    row.fingerprint = Some(digest(&names, text));
                }
            }
            if rows.is_empty() {
                break;
            }
        }
    }
}

fn key(f: &Finding) -> (String, String, String, String, String) {
    (
        f.tool.clone(),
        f.file.clone(),
        f.code.clone(),
        f.severity.as_str().to_owned(),
        f.message.clone(),
    )
}

pub fn compare(run: &mut Run, previous: Run) {
    run.compared_to = Some(previous.id);
    let mut old = HashMap::new();
    for f in previous.reports.into_iter().flat_map(|r| r.findings) {
        old.entry(key(&f)).or_insert_with(Vec::new).push(f);
    }
    let mut groups = HashMap::new();
    for f in run.reports.iter_mut().flat_map(|r| &mut r.findings) {
        groups.entry(key(f)).or_insert_with(Vec::new).push(f);
    }
    run.resolved.clear();
    for (k, current) in groups {
        let before = old.remove(&k).unwrap_or_default();
        if before.is_empty() {
            for row in current {
                row.change = Change::New;
            }
            continue;
        }
        if current.iter().any(|f| f.fingerprint.is_none())
            || before.iter().any(|f| f.fingerprint.is_none())
        {
            let unique = current.len() == 1 && before.len() == 1;
            for row in current {
                row.change = if unique {
                    Change::Existing
                } else {
                    Change::Ambiguous
                };
            }
            continue;
        }
        let mut prior = HashMap::new();
        for f in before {
            prior
                .entry(f.fingerprint.clone())
                .or_insert_with(Vec::new)
                .push(f);
        }
        let mut counts = HashMap::new();
        for f in &current {
            *counts.entry(f.fingerprint.clone()).or_insert(0usize) += 1;
        }
        for f in current {
            f.change = match prior.get(&f.fingerprint) {
                None => Change::New,
                Some(items) if items.len() == 1 && counts[&f.fingerprint] == 1 => Change::Existing,
                Some(_) => Change::Ambiguous,
            };
        }
        for (id, items) in prior {
            if !counts.contains_key(&id) {
                run.resolved.extend(items);
            }
        }
    }
    run.resolved.extend(old.into_values().flatten());
    for row in &mut run.resolved {
        row.change = Change::Resolved;
    }
    run.resolved.sort_by(|a, b| {
        (&a.tool, &a.file, &a.code, &a.message, a.line, a.column)
            .cmp(&(&b.tool, &b.file, &b.code, &b.message, b.line, b.column))
    });
}
