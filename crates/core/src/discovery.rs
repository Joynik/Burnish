//! Candidate enumeration never executes files found in a project.
use crate::{engine, native};
use std::path::{Path, PathBuf};

pub fn candidates(root: &Path, tool: &str, program: &str) -> Vec<PathBuf> {
    let mut paths = vec![];
    let name = Path::new(program);
    if name.file_name() == Some(name.as_os_str()) {
        for dir in [".venv/bin", "venv/bin", "node_modules/.bin"] {
            let candidate = root.join(dir).join(program);
            if candidate.is_file() {
                paths.push(candidate)
            }
        }
    }
    if matches!(tool, "cargo" | "clippy")
        && let Some(bin) = native::rust_bin(tool)
    {
        paths.push(bin);
    }
    if let Ok(bin) = engine::resolve(program)
        && !paths.contains(&bin)
    {
        paths.push(bin)
    }
    paths
}
#[test]
fn local_program_is_only_a_suggestion() {
    let temp = tempfile::tempdir().unwrap();
    let bin = temp.path().join(".venv/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("ruff"), "not an executable").unwrap();
    let request = crate::plan::Request {
        project: temp.path().into(),
        level: "light".into(),
        ..Default::default()
    };
    let mut s = crate::settings::Settings::default();
    let steps = crate::plan::build(&request, &s).unwrap();
    let candidate = &steps[0].candidates[0];
    assert!(candidate.ends_with(".venv/bin/ruff"));
    assert_ne!(steps[0].executable, *candidate);
    s.projects
        .entry(temp.path().canonicalize().unwrap().display().to_string())
        .or_default()
        .paths
        .insert("ruff".into(), candidate.display().to_string());
    assert_eq!(
        crate::plan::build(&request, &s).unwrap()[0].executable,
        *candidate
    );
}
