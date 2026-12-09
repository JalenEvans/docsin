//! Files changed since a git ref's merge base, for `check --changed`.
//!
//! Only read-only git commands run, with explicit arguments and no shell.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Output};

use anyhow::{Context, anyhow, bail};

use crate::{config, lock, templates};

/// Paths, relative to the repository root `root`, that differ between the
/// merge base of `reference` and HEAD and the working tree: committed,
/// staged, unstaged and deleted files (renames count as a deletion and an
/// addition), plus untracked files that are not ignored.
pub fn files(root: &Path, reference: &str) -> anyhow::Result<BTreeSet<String>> {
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
    Ok(changed)
}

/// Whether `changed` includes docsin's own configuration (`docsin.toml`,
/// `docsin.lock` or a project template), which can change the findings of
/// any doc, so every doc should be checked.
pub fn affects_every_doc(changed: &BTreeSet<String>) -> bool {
    let templates = format!("{}/", templates::PROJECT_DIR);
    changed.iter().any(|path| {
        path == config::FILE_NAME || path == lock::FILE_NAME || path.starts_with(&templates)
    })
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
fn git(root: &Path, args: &[&str], values: &[&str]) -> anyhow::Result<Output> {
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
