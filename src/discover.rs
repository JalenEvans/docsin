//! Finds the Markdown files to check.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{Match, WalkBuilder};

use crate::config::{self, Config};
use crate::paths;

/// The repository root containing `cwd` (the nearest ancestor with `.git`),
/// or `cwd` itself outside a repository. Ignore files, `docsin.toml` and the
/// baseline are only read from here down.
pub fn boundary(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

/// Returns the Markdown files under `inputs`, keyed and sorted by their
/// printed path. `cwd` must be canonical and `boundary` its [`boundary`].
/// Explicit files and directories are always included; walks honor
/// `.gitignore` (even outside a Git repository) and excludes, and skip hidden
/// entries. With no inputs the working directory is walked, unless the rules
/// above it ignore it. `config` is the boundary's `docsin.toml`.
pub fn markdown_files(
    cwd: &Path,
    boundary: &Path,
    config: &Config,
    inputs: &[PathBuf],
    excludes: &[String],
) -> anyhow::Result<BTreeMap<String, PathBuf>> {
    let rules = Rules::new(cwd, boundary, config, excludes)?;
    let mut files = BTreeMap::new();
    if inputs.is_empty() {
        if !rules.is_ignored(cwd) {
            walk(cwd, &rules, Path::new(""), &mut files)?;
        }
        return Ok(files);
    }
    for input in inputs {
        let path = paths::normalize(cwd, &resolve(input)?);
        let meta = fs::metadata(paths::fs_path(&path))
            .with_context(|| format!("cannot access `{}`", input.display()))?;
        if meta.is_dir() {
            walk(cwd, &rules, &path, &mut files)?;
        } else if paths::is_markdown(&path) {
            files.insert(paths::display(&path), path);
        } else {
            bail!("`{}` is not a Markdown file", input.display());
        }
    }
    Ok(files)
}

/// Resolves symlinks in the directories leading to an absolute input, so it
/// can be expressed relative to the canonical working directory (simplified
/// the same way on Windows). Relative inputs are already relative to it and
/// are kept as written.
fn resolve(input: &Path) -> anyhow::Result<PathBuf> {
    if !input.is_absolute() {
        return Ok(input.to_path_buf());
    }
    let resolved = match (input.parent(), input.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent).map(|dir| dir.join(name)),
        _ => fs::canonicalize(input),
    };
    resolved
        .map(paths::simplify)
        .with_context(|| format!("cannot access `{}`", input.display()))
}

/// The ignore sources for a run: the `.gitignore` files from the boundary
/// down, plus excludes from `docsin.toml` and `--exclude`.
///
/// A path is skipped when the `.gitignore` files ignore it or the excludes
/// do. Each source follows Git's rules on its own (later or deeper patterns
/// win, and an ignored directory prunes its contents), so a negation can only
/// re-include what its own source excluded.
struct Rules {
    /// The repository root containing the working directory, or the working
    /// directory outside a repository. No ignore file above it applies.
    boundary: PathBuf,
    /// Exclude matchers, highest precedence first: `--exclude` (rooted at the
    /// working directory), then `docsin.toml` (rooted at the boundary).
    excludes: Arc<Vec<Gitignore>>,
}

impl Rules {
    fn new(
        cwd: &Path,
        boundary: &Path,
        config: &Config,
        cli_excludes: &[String],
    ) -> anyhow::Result<Self> {
        let boundary = boundary.to_path_buf();
        let excludes = vec![
            exclude_matcher(cwd, cli_excludes, "--exclude")?,
            exclude_matcher(&boundary, &config.exclude, config::FILE_NAME)?,
        ];
        Ok(Self {
            boundary,
            excludes: Arc::new(excludes),
        })
    }

    /// One `.gitignore` matcher per directory from the boundary down to the
    /// parent of `path`, shallowest first (empty for directories without a
    /// `.gitignore`). Empty when `path` is not strictly inside the boundary.
    fn gitignores_above(&self, path: &Path) -> Vec<Gitignore> {
        let Ok(below) = path.strip_prefix(&self.boundary) else {
            return Vec::new();
        };
        let mut dir = self.boundary.clone();
        let mut gitignores = Vec::new();
        for component in below.components() {
            // Like Git, skip invalid patterns rather than failing the run.
            gitignores.push(Gitignore::new(dir.join(".gitignore")).0);
            dir.push(component);
        }
        gitignores
    }

    /// Whether directory `dir` (absolute) is ignored: it or a directory
    /// between it and the boundary is matched by the `.gitignore` files above
    /// it (deepest first) or by the excludes.
    fn is_ignored(&self, dir: &Path) -> bool {
        let gitignores = self.gitignores_above(dir);
        let mut candidate = self.boundary.clone();
        for (depth, component) in dir
            .strip_prefix(&self.boundary)
            .into_iter()
            .flat_map(Path::components)
            .enumerate()
        {
            candidate.push(component);
            let in_effect = gitignores[..=depth].iter().rev();
            if first_match(in_effect, &candidate, true).is_ignore()
                || is_excluded(&self.excludes, &candidate, true)
            {
                return true;
            }
        }
        false
    }
}

/// Builds a matcher for gitignore-style `patterns` rooted at `root`. Unlike
/// `.gitignore` files, an invalid pattern is an error.
fn exclude_matcher(root: &Path, patterns: &[String], source: &str) -> anyhow::Result<Gitignore> {
    let mut builder = GitignoreBuilder::new(root);
    for pattern in patterns {
        builder
            .add_line(None, pattern)
            .with_context(|| format!("invalid exclude pattern `{pattern}` in {source}"))?;
    }
    builder
        .build()
        .with_context(|| format!("invalid exclude patterns in {source}"))
}

/// The first matcher's verdict that is not `None`.
fn first_match<'a>(
    matchers: impl IntoIterator<Item = &'a Gitignore>,
    path: &Path,
    is_dir: bool,
) -> Match<()> {
    matchers
        .into_iter()
        .map(|matcher| matcher.matched(path, is_dir))
        .find(|m| !m.is_none())
        .map_or(Match::None, |m| m.map(|_| ()))
}

/// Whether the excludes ignore `path` (absolute). Each matcher only applies
/// strictly below its own root.
fn is_excluded(excludes: &[Gitignore], path: &Path, is_dir: bool) -> bool {
    let applicable = excludes.iter().filter(|matcher| {
        path.strip_prefix(matcher.path())
            .is_ok_and(|rel| !rel.as_os_str().is_empty())
    });
    first_match(applicable, path, is_dir).is_ignore()
}

fn walk(
    cwd: &Path,
    rules: &Rules,
    root: &Path,
    files: &mut BTreeMap<String, PathBuf>,
) -> anyhow::Result<()> {
    // Absolute, so entries can be matched against ignore rules rooted in
    // directories above the walk root.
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
    // between the boundary and `root` are added as explicit ignores instead,
    // because the walker's own parent search does not stop at the boundary.
    // Explicit ignores rank below the walker's own files and the last added
    // is consulted first, so adding them shallowest first gives Git's
    // deepest-wins precedence. `add_ignore` roots each file's patterns at the
    // builder's current directory, so point it at the file's directory.
    for gitignore in rules.gitignores_above(&root) {
        if !gitignore.is_empty() {
            let dir = gitignore.path();
            builder.current_dir(dir);
            let _ = builder.add_ignore(dir.join(".gitignore"));
        }
    }
    builder.current_dir(cwd);
    // Runs only on entries the `.gitignore` files kept, and never on `root`.
    let excludes = Arc::clone(&rules.excludes);
    builder.filter_entry(move |entry| {
        let is_dir = entry.file_type().is_some_and(|ft| ft.is_dir());
        !is_excluded(&excludes, entry.path(), is_dir)
    });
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
