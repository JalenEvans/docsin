//! Files changed since a git ref's merge base, for `check --changed`.
//!
//! Only read-only git commands run, with explicit arguments and no shell.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Context, anyhow, bail};

use crate::{config, lock, templates};

/// What changed since a ref's merge base.
pub struct Changes {
    /// Paths, relative to the repository root, that differ between the merge
    /// base and the working tree.
    pub files: BTreeSet<String>,
    /// The merge base commit's full object name.
    base: String,
}

/// Paths, relative to the repository root `root`, that differ between the
/// merge base of `reference` and HEAD and the working tree: committed,
/// staged, unstaged and deleted files (renames count as a deletion and an
/// addition), plus untracked files that are not ignored.
pub fn files(root: &Path, reference: &str) -> anyhow::Result<Changes> {
    if !root.join(".git").exists() {
        bail!(
            "--changed needs a git repository, and `{}` is not in one",
            root.display()
        );
    }
    // Problems with the repository itself (such as git refusing a directory
    // with dubious ownership) are reported as git states them, before any
    // failure could be blamed on the ref.
    succeeded(
        git(root, &["rev-parse", "--git-dir"], &[])?,
        "git rev-parse",
    )?;

    let unknown =
        || anyhow!("--changed: `{reference}` is not a git commit or ref in this repository");
    // A leading `-` would be read as an option; no ref starts with one.
    if reference.is_empty() || reference.starts_with('-') {
        return Err(unknown());
    }
    let commit = git(
        root,
        &["rev-parse", "--verify", "--quiet"],
        &[&format!("{reference}^{{commit}}")],
    )?;
    if !commit.status.success() {
        return Err(unknown());
    }
    // Later commands only see full object names, never user input.
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_owned();

    let base = git(root, &["merge-base"], &[&commit, "HEAD"])?;
    if !base.status.success() {
        let stderr = String::from_utf8_lossy(&base.stderr).trim().to_owned();
        let detail = if stderr.is_empty() {
            String::new()
        } else {
            format!(" (git: {stderr})")
        };
        bail!(
            "--changed: `{reference}` and HEAD have no common history (no merge base){detail}; \
             in a shallow clone, fetch more history (for example `git fetch --unshallow`)"
        );
    }
    let base = String::from_utf8_lossy(&base.stdout).trim().to_owned();

    let mut changed = BTreeSet::new();
    let diff = git(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            "--no-color",
            "-z",
        ],
        &[&base, "--"],
    )?;
    changed.extend(paths(succeeded(diff, "git diff")?));
    let untracked = git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        &[],
    )?;
    changed.extend(paths(succeeded(untracked, "git ls-files")?));
    Ok(Changes {
        files: changed,
        base,
    })
}

/// Whether the changes include docsin's configuration (`docsin.toml` or a
/// project template), which can change the findings of any doc, so every
/// doc should be checked. `docsin.lock` is handled by [`lock_docs`].
pub fn affects_every_doc(changes: &Changes) -> bool {
    let templates = format!("{}/", templates::PROJECT_DIR);
    changes
        .files
        .iter()
        .any(|path| path == config::FILE_NAME || path.starts_with(&templates))
}

/// The docs (relative to the repository root `root`) whose `docsin.lock`
/// entries differ between the merge base and the working tree: entries
/// added, removed, or with a different fingerprint. Empty when the lock did
/// not change. `None` when the lock at the merge base cannot be read or
/// parsed, so the caller should check every doc. A malformed working-tree
/// lock is an error.
pub fn lock_docs(root: &Path, changes: &Changes) -> anyhow::Result<Option<BTreeSet<String>>> {
    if !changes.files.contains(lock::FILE_NAME) {
        return Ok(Some(BTreeSet::new()));
    }
    let current = lock::load(root)?.unwrap_or_default();
    let Some(old) = old_lock(root, &changes.base) else {
        return Ok(None);
    };
    let (old, new) = (by_doc(old), by_doc(current));
    let docs = old
        .keys()
        .chain(new.keys())
        .filter(|doc| old.get(*doc) != new.get(*doc))
        .cloned()
        .collect();
    Ok(Some(docs))
}

/// The lock's entries at commit `base`: empty when it had no lock, `None`
/// when git fails or the lock does not parse.
fn old_lock(root: &Path, base: &str) -> Option<Vec<lock::Entry>> {
    let listed = git(
        root,
        &["ls-tree", "-z", "--name-only"],
        &[base, "--", lock::FILE_NAME],
    )
    .ok()?;
    if !listed.status.success() {
        return None;
    }
    if listed.stdout.is_empty() {
        return Some(Vec::new());
    }
    // `cat-file blob` gives the stored bytes, with no textconv or filters.
    let object = format!("{base}:{}", lock::FILE_NAME);
    let blob = git(root, &["cat-file", "blob"], &[&object]).ok()?;
    if !blob.status.success() {
        return None;
    }
    let text = String::from_utf8(blob.stdout).ok()?;
    lock::parse(&text, &object).ok()
}

/// Lock entries grouped by doc.
fn by_doc(entries: Vec<lock::Entry>) -> BTreeMap<String, BTreeSet<lock::Entry>> {
    let mut docs: BTreeMap<String, BTreeSet<lock::Entry>> = BTreeMap::new();
    for entry in entries {
        docs.entry(entry.doc.clone()).or_default().insert(entry);
    }
    docs
}

/// Environment variables that would point git at another repository, work
/// tree or object store than the one at `root`.
const REPOSITORY_OVERRIDES: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_CEILING_DIRECTORIES",
];

/// Runs `git -C root <args> <values>` on the repository at `root` only:
/// repository overrides from the environment are removed, optional locks
/// are off, no filesystem monitor runs, and global excludes do not apply
/// (like discovery, which ignores them too).
pub fn git(root: &Path, args: &[&str], values: &[&str]) -> anyhow::Result<Output> {
    let mut command = Command::new("git");
    for name in REPOSITORY_OVERRIDES {
        command.env_remove(name);
    }
    command
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false", "-c", "core.excludesFile="])
        .args(args)
        .args(values)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|err| match err.kind() {
            ErrorKind::NotFound => anyhow!("--changed needs git, which was not found on PATH"),
            _ => anyhow!(err).context("cannot run git"),
        })
}

fn succeeded(output: Output, what: &str) -> anyhow::Result<Vec<u8>> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(anyhow!(
        String::from_utf8_lossy(&output.stderr).trim().to_owned()
    ))
    .with_context(|| format!("{what} failed"))
}

/// NUL-separated paths.
fn paths(output: Vec<u8>) -> impl Iterator<Item = String> {
    output
        .split(|&b| b == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect::<Vec<_>>()
        .into_iter()
}
