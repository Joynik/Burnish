use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
use std::{env, fs, path::Path};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LinkState {
    Available,
    Linked,
    Occupied,
    MissingResource,
    Broken,
    Unavailable,
}

fn destination(home: &Path, project: Option<&Path>, kind: &str) -> Result<PathBuf> {
    let name = match kind {
        "cli" => ".local/bin/burnish",
        "agents" => ".agents/skills/burnish",
        "claude" => ".claude/skills/burnish",
        _ => anyhow::bail!("invalid target"),
    };
    let root = if kind == "cli" {
        home
    } else {
        project.unwrap_or(home)
    }
    .canonicalize()?;
    let link = root.join(name);
    let parent = link.parent().context("missing parent")?;
    let existing = parent
        .ancestors()
        .find(|p| p.exists())
        .context("missing root")?;
    ensure!(
        existing.canonicalize()?.starts_with(&root),
        "destination outside selected root"
    );
    Ok(link)
}

fn inspect(link: &Path, target: &Path) -> Result<LinkState> {
    use LinkState::*;
    match link.symlink_metadata() {
        Ok(meta) if meta.is_symlink() && link.read_link()? == target => {
            Ok(if target.try_exists()? { Linked } else { Broken })
        }
        Ok(_) => Ok(Occupied),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(if target.try_exists()? {
            Available
        } else {
            MissingResource
        }),
        Err(err) => Err(err.into()),
    }
}

#[cfg(unix)]
pub fn update(
    home: &Path,
    project: Option<&Path>,
    target: &Path,
    kind: &str,
    install: bool,
) -> Result<String> {
    use std::os::unix::fs::symlink;
    let link = destination(home, project, kind)?;
    let parent = link.parent().context("missing parent")?;
    if install {
        ensure!(target.exists(), "missing bundled resource");
        fs::create_dir_all(parent)?;
        symlink(target, &link)?;
    } else {
        ensure!(
            link.read_link()? == target,
            "link belongs to another installation"
        );
        fs::remove_file(&link)?;
    }
    Ok(link.display().to_string())
}

fn resources(kind: &str) -> Result<(PathBuf, PathBuf)> {
    let exe = env::current_exe()?;
    let bin = exe.parent().context("missing application path")?;
    let target = if kind == "cli" {
        bin.join("burnish")
    } else {
        bin.parent()
            .context("missing bundle")?
            .join("Resources/skills/burnish")
    };
    ensure!(bin.ends_with("Contents/MacOS"), "not a bundled application");
    Ok((env::var_os("HOME").context("missing HOME")?.into(), target))
}

pub fn status(project: Option<&Path>, kind: &str) -> LinkState {
    resources(kind)
        .and_then(|(home, target)| inspect(&destination(&home, project, kind)?, &target))
        .unwrap_or(LinkState::Unavailable)
}

#[cfg(unix)]
pub fn manage(project: Option<&Path>, kind: &str, install: bool) -> Result<String> {
    let (home, target) = resources(kind)?;
    update(&home, project, &target, kind, install)
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn owned_links_only() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("skill");
        fs::create_dir(&target).unwrap();
        let change = |install| update(d.path(), None, &target, "agents", install);
        let path = change(true).unwrap();
        assert!(change(true).is_err());
        change(false).unwrap();
        fs::write(&path, "user").unwrap();
        assert!(change(false).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "user")
    }
}

#[cfg(all(test, unix))]
#[test]
fn skill_scopes_are_independent() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let project = dir.path().join("project");
    let target = dir.path().join("skill");
    for path in [&home, &project, &target] {
        fs::create_dir(path).unwrap();
    }
    fs::write(target.join("SKILL.md"), "fixture").unwrap();
    for (kind, folder) in [("agents", ".agents"), ("claude", ".claude")] {
        for scope in [None, Some(project.as_path())] {
            update(&home, scope, &target, kind, true).unwrap();
            let link = scope.unwrap_or(&home).join(folder).join("skills/burnish");
            assert_eq!(
                fs::read_to_string(link.join("SKILL.md")).unwrap(),
                "fixture"
            );
        }
        update(&home, Some(&project), &target, kind, false).unwrap();
        assert!(home.join(folder).join("skills/burnish").exists());
        update(&home, None, &target, kind, false).unwrap();
    }
}

#[cfg(all(test, unix))]
#[test]
fn status_distinguishes_foreign_and_broken_links_without_writes() {
    use LinkState::*;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let target = home.join("binary");
    let link = destination(home, Some(&home.join("absent")), "cli").unwrap();
    assert_eq!(inspect(&link, &target).unwrap(), MissingResource);
    assert!(!link.parent().unwrap().exists());
    fs::write(&target, "fixture").unwrap();
    assert_eq!(inspect(&link, &target).unwrap(), Available);
    update(home, None, &target, "cli", true).unwrap();
    assert_eq!(inspect(&link, &target).unwrap(), Linked);
    fs::remove_file(&target).unwrap();
    assert_eq!(inspect(&link, &target).unwrap(), Broken);
    update(home, None, &target, "cli", false).unwrap();
    std::os::unix::fs::symlink("elsewhere", &link).unwrap();
    assert_eq!(inspect(&link, &target).unwrap(), Occupied);
    assert!(update(home, None, &target, "cli", false).is_err());
    assert_eq!(link.read_link().unwrap(), Path::new("elsewhere"));
}
