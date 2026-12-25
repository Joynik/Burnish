use anyhow::{Context, Result, ensure};
use std::{env, fs, path::Path};
#[cfg(unix)]
pub fn update(
    home: &Path,
    project: Option<&Path>,
    target: &Path,
    kind: &str,
    install: bool,
) -> Result<String> {
    use std::os::unix::fs::symlink;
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
#[cfg(unix)]
pub fn manage(project: Option<&Path>, kind: &str, install: bool) -> Result<String> {
    let exe = env::current_exe()?;
    let bin = exe.parent().context("missing application path")?;
    let target = if kind == "cli" {
        bin.join("burnish")
    } else {
        bin.parent()
            .context("missing bundle")?
            .join("Resources/skills/burnish")
    };
    update(
        Path::new(&env::var_os("HOME").context("missing HOME")?),
        project,
        &target,
        kind,
        install,
    )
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
