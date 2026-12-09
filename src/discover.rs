//! Finds the Markdown files to check.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use ignore::WalkBuilder;
use ignore::gitignore::Gitignore;

use crate::paths;

/// Returns the Markdown files under `inputs`, keyed and sorted by their
/// printed path. `cwd` must be canonical. Explicit files and directories are
/// always included; walks honor `.gitignore` (even outside a Git repository)
/// and skip hidden entries. With no inputs the working directory is walked,
/// unless the ignore rules above it exclude it.
pub fn markdown_files(cwd: &Path, inputs: &[PathBuf]) -> anyhow::Result<BTreeMap<String, PathBuf>> {
    let boundary = ignore_boundary(cwd);
    let mut files = BTreeMap::new();
    if inputs.is_empty() {
        if !is_ignored(boundary, cwd) {
            walk(cwd, boundary, Path::new(""), &mut files)?;
        }
        return Ok(files);
    }
    for input in inputs {
        let path = paths::normalize(cwd, &resolve(input)?);
        let meta = fs::metadata(paths::fs_path(&path))
            .with_context(|| format!("cannot access `{}`", input.display()))?;
        if meta.is_dir() {
            walk(cwd, boundary, &path, &mut files)?;
        } else if paths::is_markdown(&path) {
            files.insert(paths::display(&path), path);
        } else {
            bail!("`{}` is not a Markdown file", input.display());
        }
    }
    Ok(files)
}

/// Resolves symlinks in the directories leading to an absolute input, so it
/// can be expressed relative to the canonical working directory. Relative
/// inputs are already relative to it and are kept as written.
fn resolve(input: &Path) -> anyhow::Result<PathBuf> {
    if !input.is_absolute() {
        return Ok(input.to_path_buf());
    }
    let resolved = match (input.parent(), input.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent).map(|dir| dir.join(name)),
        _ => fs::canonicalize(input),
    };
    resolved.with_context(|| format!("cannot access `{}`", input.display()))
}

/// The highest directory whose `.gitignore` applies: the enclosing Git
/// repository root, or the working directory outside a repository.
fn ignore_boundary(cwd: &Path) -> &Path {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
}

fn walk(
    cwd: &Path,
    boundary: &Path,
    root: &Path,
    files: &mut BTreeMap<String, PathBuf>,
) -> anyhow::Result<()> {
    // Absolute, so entries can be matched against `.gitignore` files rooted
    // in directories above the walk root.
    let root = paths::lexical(&cwd.join(root));
    let mut builder = WalkBuilder::new(&root);
    builder
        .hidden(true)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false);
    // The walker reads `.gitignore` files from `root` downward. The ones
    // between `boundary` and `root` are added as explicit ignores instead,
    // because the walker's own parent search does not stop at the boundary.
    // Explicit ignores rank below the walker's own files and the last added
    // is consulted first, so adding them shallowest first gives Git's
    // deepest-wins precedence. `add_ignore` roots each file's patterns at the
    // builder's current directory, so point it at the file's directory.
    for dir in ancestors_between(boundary, &root) {
        let file = dir.join(".gitignore");
        if file.is_file() {
            builder.current_dir(dir);
            // Like Git, skip invalid patterns rather than failing the run.
            let _ = builder.add_ignore(file);
        }
    }
    builder.current_dir(cwd);
    for entry in builder.build() {
        let entry = entry.with_context(|| format!("cannot walk `{}`", root.display()))?;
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

/// Whether directory `dir` (absolute) is excluded by the `.gitignore` files
/// between `boundary` and it. As in Git, it is excluded when it or any
/// directory between it and `boundary` is matched, with the deepest
/// `.gitignore` taking precedence, and a negation cannot re-include anything
/// below an excluded directory.
fn is_ignored(boundary: &Path, dir: &Path) -> bool {
    let parents = ancestors_between(boundary, dir);
    // Matchers in effect so far, shallowest first.
    let mut matchers: Vec<Gitignore> = Vec::new();
    for (i, parent) in parents.iter().enumerate() {
        matchers.push(Gitignore::new(parent.join(".gitignore")).0);
        let candidate = parents.get(i + 1).map_or(dir, PathBuf::as_path);
        let verdict = matchers
            .iter()
            .rev()
            .map(|gitignore| gitignore.matched(candidate, true))
            .find(|m| !m.is_none());
        if verdict.is_some_and(|m| m.is_ignore()) {
            return true;
        }
    }
    false
}

/// `boundary` and the directories below it that contain `root` (excluding
/// `root` itself), shallowest first. Empty when `root` is not strictly inside
/// `boundary`.
fn ancestors_between(boundary: &Path, root: &Path) -> Vec<PathBuf> {
    let Ok(below) = root.strip_prefix(boundary) else {
        return Vec::new();
    };
    let mut dir = boundary.to_path_buf();
    let mut dirs = Vec::new();
    for component in below.components() {
        dirs.push(dir.clone());
        dir.push(component);
    }
    dirs
}
