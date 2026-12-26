//! Git is another offline subprocess. Index checkouts live only in a leased workspace.
use crate::{engine::Report, outcome::StepStatus, sandbox, workspace::Workspace};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize, clap::Args)]
#[serde(default)]
pub struct GitOptions {
    #[arg(long,conflicts_with_all=["staged","since","path"])]
    pub changed: bool,
    #[arg(long,conflicts_with_all=["since","path"])]
    pub staged: bool,
    #[arg(long, conflicts_with = "path")]
    pub since: Option<String>,
    #[arg(long)]
    pub lines: bool,
    /// Compare the selected files against their committed versions.
    #[arg(long,conflicts_with_all=["compare","path"])]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub review: bool,
}
impl GitOptions {
    pub fn active(&self) -> bool {
        self.review || self.changed || self.staged || self.since.is_some()
    }
}
type Lines = BTreeMap<String, Vec<(u64, u64)>>;
pub struct Selection {
    pub root: PathBuf,
    pub files: Vec<String>,
    pub base: String,
    previous_lines: Option<Lines>,
    executable: PathBuf,
    pub lines: Option<Lines>,
    _workspace: Option<Workspace>,
}

struct Git<'a> {
    project: &'a Path,
    temp: &'a Path,
    executable: &'a Path,
}
impl Git<'_> {
    fn command(&self, work: &Path, args: &[&str]) -> Result<String> {
        let timeout = if args.first() == Some(&"status") {
            2
        } else {
            60
        };
        let args: Vec<_> = [
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ]
        .into_iter()
        .chain(args.iter().copied())
        .map(OsStr::new)
        .collect();
        let out = sandbox::timed(self.project, work, self.executable, &args, timeout)?;
        ensure!(
            out.status.success(),
            "Git scope failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    }
    fn read(&self, args: &[&str]) -> Result<String> {
        let work = Workspace::create(self.temp)?;
        self.command(work.path(), args)
    }
}
fn hunks(patch: &str) -> Result<Vec<(u64, u64)>> {
    ranges_for(patch, 2, '+')
}
fn ranges_for(patch: &str, index: usize, sign: char) -> Result<Vec<(u64, u64)>> {
    patch
        .lines()
        .filter(|s| s.starts_with("@@ "))
        .map(|line| {
            let span = line
                .split_whitespace()
                .nth(index)
                .and_then(|s| s.strip_prefix(sign))
                .context("invalid Git hunk")?;
            let (first, count) = span.split_once(',').unwrap_or((span, "1"));
            let first = first.parse::<u64>()?;
            Ok((first, first.saturating_add(count.parse::<u64>()?)))
        })
        .collect()
}

fn binary(configured: Option<&str>) -> &Path {
    let tools = Path::new("/Library/Developer/CommandLineTools/usr/bin/git");
    configured
        .filter(|s| !s.is_empty())
        .map(Path::new)
        .unwrap_or_else(|| {
            if tools.is_file() {
                tools
            } else {
                Path::new("/usr/bin/git")
            }
        })
}

// Do not save file names, remote URLs or the contents of the working tree.
pub(crate) fn state(project: &Path, temp: &Path) -> Option<String> {
    if !project.ancestors().any(|p| p.join(".git").exists()) {
        return None;
    }
    let git = Git {
        project,
        temp,
        executable: binary(None),
    };
    let status = git
        .read(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "--no-ahead-behind",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ])
        .ok()?;
    let mut lines = status.lines();
    let oid = lines.next()?.strip_prefix("# branch.oid ")?;
    let branch = lines.next()?.strip_prefix("# branch.head ")?;
    let suffix = if lines.any(|l| !l.starts_with("# ")) {
        " *"
    } else {
        ""
    };
    Some(format!("{branch} · {oid}{suffix}"))
}

pub fn select(
    project: &Path,
    temp: &Path,
    options: &GitOptions,
    configured: Option<&str>,
) -> Result<Selection> {
    let executable = binary(configured);
    ensure!(
        executable.is_absolute() && executable.is_file(),
        "Git executable unavailable"
    );
    ensure!(
        [options.staged, options.changed, options.since.is_some()]
            .into_iter()
            .filter(|v| *v)
            .count()
            <= 1,
        "choose one Git scope"
    );
    let git = Git {
        project,
        temp,
        executable,
    };
    ensure!(
        git.read(&["rev-parse", "--show-prefix"])?.trim().is_empty(),
        "select the repository root"
    );
    ensure!(
        git.read(&["ls-files", "-u", "-z"])?.is_empty(),
        "resolve Git conflicts first"
    );
    let base = if options.review || options.since.is_some() {
        let rev = options.since.as_deref().unwrap_or("HEAD");
        git.read(&[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ])?
        .trim()
        .to_string()
    } else {
        "HEAD".to_owned()
    };
    let mut diff = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--diff-filter=AMT",
    ];
    if options.staged {
        diff.push("--cached");
    }
    if !options.staged || options.review {
        diff.push(&base);
    }
    let mut list = diff.clone();
    list.extend(["--name-only", "-z", "--"]);
    let names = git.read(&list)?;
    let untracked = if options.staged {
        String::new()
    } else {
        git.read(&["ls-files", "--others", "--exclude-standard", "-z"])?
    };
    let added = untracked.split_terminator('\0').collect::<BTreeSet<_>>();
    let paths = names
        .split_terminator('\0')
        .chain(added.iter().copied())
        .collect::<BTreeSet<_>>();
    ensure!(!paths.is_empty(), "no changed files to check");
    let workspace = if options.staged {
        let work = Workspace::create(temp)?;
        let dest = work.path().join("index");
        std::fs::create_dir(&dest)?;
        git.command(
            work.path(),
            &[
                "checkout-index",
                "--ignore-skip-worktree-bits",
                "--all",
                &format!("--prefix={}/", dest.display()),
            ],
        )?;
        Some(work)
    } else {
        None
    };
    let root = workspace
        .as_ref()
        .map(|w| w.path().join("index"))
        .unwrap_or_else(|| project.to_owned())
        .canonicalize()?;
    let mut files = vec![];
    let mut lines = options.lines.then(Lines::new);
    let mut previous_lines = (options.review && options.lines).then(Lines::new);
    if let Some(ranges) = &mut lines {
        // Raw -z names and patches share Git's order. Never parse quoted display names.
        let tracked: Vec<_> = names.split_terminator('\0').collect();
        for batch in tracked.chunks(128) {
            let mut args = diff.clone();
            args.extend([
                "--raw",
                "-z",
                "--patch",
                "--unified=0",
                "--inter-hunk-context=0",
                "--",
            ]);
            args.extend_from_slice(batch);
            let raw = git.read(&args)?;
            let (headers, patch) = raw.split_once("\0\0").context("no Git patch records")?;
            let mut fields = headers.split('\0');
            let mut sections = patch.split("\ndiff --git ");
            while let Some(meta) = fields.next() {
                ensure!(meta.starts_with(':'), "invalid Git diff metadata");
                let name = fields.next().context("missing Git path")?;
                let section = sections.next().context("missing Git patch")?;
                let spans = hunks(section)?;
                ensure!(
                    !spans.is_empty()
                        || (!section.lines().any(|l| l.starts_with("Binary files ")
                            || l.starts_with("+++ ")
                            || l.starts_with("GIT binary patch"))
                            && section
                                .lines()
                                .any(|l| l.starts_with("old mode ")
                                    || l.starts_with("new file mode "))),
                    "cannot determine changed lines for {name}"
                );
                if let Some(prev) = &mut previous_lines {
                    prev.insert(name.into(), ranges_for(section, 1, '-')?);
                }
                ranges.insert(name.into(), spans);
            }
            ensure!(
                sections.next().is_none() && batch.iter().all(|name| ranges.contains_key(*name)),
                "inconsistent Git patch"
            );
        }
    }
    for path in paths {
        let full = root.join(path);
        ensure!(
            full.is_file() && !full.is_symlink() && full.canonicalize()?.starts_with(&root),
            "unsupported changed path {path}"
        );
        files.push(path.to_owned());
        if added.contains(path)
            && let Some(ranges) = &mut lines
        {
            ranges.insert(path.to_owned(), vec![(1, u64::MAX)]);
        }
    }
    Ok(Selection {
        root,
        files,
        lines,
        base,
        previous_lines,
        executable: executable.into(),
        _workspace: workspace,
    })
}

impl Selection {
    /// Both Git operations use a private index. The worktree and live index stay read-only.
    pub fn reference(&self, project: &Path, temp: &Path) -> Result<Self> {
        let work = Workspace::create(temp)?;
        let dest = work.path().join("base");
        let scratch = work.path().join("metadata");
        std::fs::create_dir(&scratch)?;
        std::fs::create_dir(&dest)?;
        let index = format!("GIT_INDEX_FILE={}/index", scratch.display());
        let run = |dir: &Path, args: &[&str]| -> Result<()> {
            let mut argv = vec![OsStr::new(&index), self.executable.as_os_str()];
            argv.extend(
                [
                    "--no-optional-locks",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ]
                .into_iter()
                .chain(args.iter().copied())
                .map(OsStr::new),
            );
            let output = sandbox::timed(project, dir, Path::new("/usr/bin/env"), &argv, 60)?;
            ensure!(
                output.status.success(),
                "Git reference checkout failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            Ok(())
        };
        run(&scratch, &["read-tree", &self.base])?;
        run(
            work.path(),
            &[
                "checkout-index",
                "--ignore-skip-worktree-bits",
                "--all",
                &format!("--prefix={}/", dest.display()),
            ],
        )?;
        let root = dest.canonicalize()?;
        let mut files = Vec::new();
        for path in &self.files {
            let full = root.join(path);
            ensure!(!full.is_symlink(), "unsupported reference path");
            if full.try_exists()? {
                ensure!(
                    full.is_file() && full.canonicalize()?.starts_with(&root),
                    "unsupported reference path"
                );
                files.push(path.clone())
            }
        }
        Ok(Self {
            root,
            files,
            lines: self.previous_lines.clone(),
            previous_lines: None,
            base: self.base.clone(),
            executable: self.executable.clone(),
            _workspace: Some(work),
        })
    }
    pub fn targets(&self, step: &crate::plan::Step, custom: bool) -> Vec<String> {
        self.files
            .iter()
            .filter(|path| {
                let ext = Path::new(path)
                    .extension()
                    .and_then(OsStr::to_str)
                    .unwrap_or_default();
                custom
                    || match step.tool.as_str() {
                        "ruff" | "ty" => matches!(ext, "py" | "pyi" | "ipynb"),
                        "cargo" | "clippy" => ext == "rs" || path.ends_with("Cargo.toml"),
                        "bunfmt" | "bunlint" => {
                            crate::bun::matches_extension(step.web_scope.as_deref(), ext)
                        }
                        _ => true,
                    }
            })
            .map(|p| self.root.join(p).display().to_string())
            .collect()
    }
    pub fn filter(&self, report: &mut Report) {
        if !report.status.complete() {
            return;
        }
        if report.status == StepStatus::Findings && report.findings.is_empty() {
            if self.lines.is_some() {
                report.status = StepStatus::Partial;
            }
            return;
        }
        report.findings.retain(|f| {
            if f.file.is_empty() || (self.lines.is_some() && f.line == 0) {
                report.status = StepStatus::Partial;
                return true;
            }
            self.files.binary_search(&f.file).is_ok()
                && self.lines.as_ref().is_none_or(|lines| {
                    lines.get(&f.file).is_some_and(|ranges| {
                        ranges
                            .iter()
                            .any(|&(start, end)| f.line >= start && f.line < end)
                    })
                })
        });
        if report.status.complete() && report.findings.is_empty() {
            report.status = StepStatus::Passed;
        }
    }
}

#[test]
fn zero_context_hunks_do_not_include_removed_lines() {
    assert_eq!(
        hunks("@@ -1 +1,0 @@\n@@ -3 +2 @@\n@@ -5,2 +4,3 @@").unwrap(),
        [(1, 1), (2, 3), (4, 7)]
    );
}
