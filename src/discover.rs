//! Finds the Markdown files to check.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use ignore::WalkBuilder;

use crate::paths;

/// Returns the Markdown files under `inputs`, keyed and sorted by their
/// printed path. Explicit files are always included; directories are walked
/// honoring `.gitignore` (even outside a Git repository) and skipping hidden
/// entries.
pub fn markdown_files(cwd: &Path, inputs: &[PathBuf]) -> anyhow::Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    for input in inputs {
        let path = paths::normalize(cwd, input);
        let fs_path = paths::fs_path(&path);
        let meta = std::fs::metadata(fs_path)
            .with_context(|| format!("cannot access `{}`", input.display()))?;
        if meta.is_dir() {
            walk(cwd, fs_path, &mut files)?;
        } else if paths::is_markdown(&path) {
            files.insert(paths::display(&path), path);
        } else {
            bail!("`{}` is not a Markdown file", input.display());
        }
    }
    Ok(files)
}

fn walk(cwd: &Path, dir: &Path, files: &mut BTreeMap<String, PathBuf>) -> anyhow::Result<()> {
    let walker = WalkBuilder::new(dir)
        .hidden(true)
        .parents(true)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .build();
    for entry in walker {
        let entry = entry.with_context(|| format!("cannot walk `{}`", dir.display()))?;
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = paths::normalize(cwd, entry.path());
        if paths::is_markdown(&path) {
            files.insert(paths::display(&path), path);
        }
    }
    Ok(())
}
