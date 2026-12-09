//! `docsin doctor`: diagnoses the repository's docsin setup. Each check runs
//! on its own, so one problem never hides another.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;

use crate::templates::{self, Templates};
use crate::types::TypeMap;
use crate::{baseline, changed, config, discover, format, lock, paths};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warn,
    Error,
}

#[derive(Serialize)]
pub struct Check {
    check: &'static str,
    status: Status,
    message: String,
}

/// A check result. The message is kept on one line (parse errors from TOML
/// and JSON span several), so each check is one line of human output.
fn check(id: &'static str, status: Status, message: impl Into<String>) -> Check {
    let message: String = message.into();
    let message = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Check {
        check: id,
        status,
        message,
    }
}

/// Runs every check, in a fixed order, from the working directory `cwd`.
pub fn run(cwd: &Path) -> Vec<Check> {
    let boundary = discover::boundary(cwd);
    let in_repo = boundary.join(".git").exists();
    let git = git_version(&boundary);
    let templates = Templates::load(&boundary);
    let mut checks = vec![
        match &git {
            Some(version) => check("git", Status::Ok, version.clone()),
            None => check(
                "git",
                Status::Warn,
                "git was not found on PATH, so `check --changed` is unavailable; install git",
            ),
        },
        repository(cwd, &boundary, in_repo),
        history(&boundary, in_repo, git.is_some()),
        config_check(&boundary, templates.as_ref().ok()),
        match &templates {
            Ok(_) => templates_ok(&boundary),
            Err(err) => check("templates", Status::Error, format!("{err:#}")),
        },
        baseline_check(&boundary),
        lock_check(&boundary),
        rumdl(&boundary),
    ];
    // Loader errors name files by absolute path; show them relative to cwd.
    let prefixes = absolute_prefixes(cwd, &boundary);
    let relative = paths::display(&paths::normalize(cwd, &boundary));
    for check in &mut checks {
        check.message = relativize(&check.message, &prefixes, &relative);
    }
    checks
}

/// The absolute spellings of `boundary` that messages may contain: as
/// derived from the canonical `cwd`, and as derived from the working
/// directory as the OS reports it (which can differ through symlinks, such
/// as macOS `/var` and `/private/var`). Longest first.
fn absolute_prefixes(cwd: &Path, boundary: &Path) -> Vec<String> {
    let mut prefixes = vec![boundary.display().to_string()];
    if let (Ok(raw), Ok(up)) = (std::env::current_dir(), cwd.strip_prefix(boundary)) {
        // `raw` names `cwd`; remove as many components as `cwd` is below
        // the boundary to name the boundary.
        let mut raw_boundary = raw.as_path();
        for _ in up.components() {
            raw_boundary = raw_boundary.parent().unwrap_or(raw_boundary);
        }
        prefixes.push(raw_boundary.display().to_string());
    }
    prefixes.sort_by_key(|p| std::cmp::Reverse(p.len()));
    prefixes.dedup();
    prefixes
}

/// `message` with each absolute boundary path (one of `prefixes`, longest
/// first) replaced by `relative`, the boundary relative to the working
/// directory; a file directly in the working directory loses the prefix
/// entirely. Only whole paths are replaced: an occurrence must start the
/// message or follow a delimiter (`` ` ``, `'`, `"`, space, `(`, `:`), and
/// end the message, end at a delimiter, or continue with a separator, so
/// `/w/repo-old` or `/x/w/repo/a.md` are left alone for the prefix `/w/repo`.
fn relativize(message: &str, prefixes: &[String], relative: &str) -> String {
    const DELIMITERS: [char; 6] = ['`', '\'', '"', ' ', '(', ':'];
    let is_separator = |c: char| c == '/' || c == '\\' || c == std::path::MAIN_SEPARATOR;
    let mut out = String::with_capacity(message.len());
    let mut previous: Option<char> = None;
    let mut rest = message;
    'scan: while let Some(c) = rest.chars().next() {
        if previous.is_none_or(|p| DELIMITERS.contains(&p)) {
            for prefix in prefixes.iter().filter(|p| !p.is_empty()) {
                let Some(after) = rest.strip_prefix(prefix.as_str()) else {
                    continue;
                };
                match after.chars().next() {
                    Some(next) if is_separator(next) => {
                        if relative != "." {
                            out.push_str(relative);
                            out.push('/');
                        }
                        rest = &after[next.len_utf8()..];
                        previous = Some(next);
                    }
                    None => {
                        out.push_str(relative);
                        rest = after;
                    }
                    Some(next) if DELIMITERS.contains(&next) => {
                        out.push_str(relative);
                        rest = after;
                        previous = prefix.chars().next_back();
                    }
                    Some(_) => continue,
                }
                continue 'scan;
            }
        }
        out.push(c);
        previous = Some(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Whether any check failed.
pub fn failed(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.status == Status::Error)
}

/// `<status> <id>: <message>` lines, statuses padded to one width.
pub fn human(checks: &[Check]) -> String {
    let mut out = String::new();
    for c in checks {
        let status = match c.status {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Error => "error",
        };
        let _ = writeln!(out, "{status:<5} {}: {}", c.check, c.message);
    }
    out
}

pub fn json(checks: &[Check]) -> String {
    let mut out = serde_json::to_string_pretty(checks).expect("checks serialize");
    out.push('\n');
    out
}

fn git_version(boundary: &Path) -> Option<String> {
    let output = changed::git(boundary, &["--version"], &[]).ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn repository(cwd: &Path, boundary: &Path, in_repo: bool) -> Check {
    if in_repo {
        let root = paths::display(&paths::normalize(cwd, boundary));
        return check(
            "repository",
            Status::Ok,
            format!("in a git repository; docsin reads its files from the root `{root}`"),
        );
    }
    check(
        "repository",
        Status::Warn,
        "not in a git repository: `check --changed` is unavailable, and docsin.toml, \
         templates, baseline and lock are read from the current directory; run docsin \
         from the repository, or `git init`",
    )
}

fn history(boundary: &Path, in_repo: bool, has_git: bool) -> Check {
    if !in_repo {
        return check(
            "history",
            Status::Ok,
            "not applicable outside a git repository",
        );
    }
    if !has_git {
        return check("history", Status::Ok, "not checked: git is not available");
    }
    // A shallow repository has a `shallow` file in its git directory. Asking
    // git where that file would be works on every git version, unlike
    // `--is-shallow-repository`, which older versions echo back literally.
    match changed::git(boundary, &["rev-parse", "--git-path", "shallow"], &[]) {
        Ok(out) if out.status.success() => {
            // Relative to the directory git ran in (`-C boundary`).
            let shallow = boundary.join(String::from_utf8_lossy(&out.stdout).trim());
            if shallow.is_file() {
                check(
                    "history",
                    Status::Warn,
                    "shallow clone: `check --changed` may find no merge base; fetch full \
                     history (`git fetch --unshallow`, or `fetch-depth: 0` with \
                     actions/checkout)",
                )
            } else {
                check("history", Status::Ok, "full history")
            }
        }
        Ok(out) => check(
            "history",
            Status::Warn,
            format!(
                "git could not inspect the repository: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ),
        Err(err) => check("history", Status::Warn, format!("{err:#}")),
    }
}

fn config_check(boundary: &Path, templates: Option<&Templates>) -> Check {
    if !boundary.join(config::FILE_NAME).is_file() {
        return check(
            "config",
            Status::Ok,
            format!("none ({} not present; defaults apply)", config::FILE_NAME),
        );
    }
    let loaded = match config::load(boundary) {
        Ok(loaded) => loaded,
        Err(err) => return check("config", Status::Error, format!("{err:#}")),
    };
    let Some(templates) = templates else {
        return check(
            "config",
            Status::Ok,
            format!(
                "{} parses; [types] not checked because the templates have errors",
                config::FILE_NAME
            ),
        );
    };
    match TypeMap::new(&loaded, templates) {
        Ok(_) => check(
            "config",
            Status::Ok,
            format!("{} is valid", config::FILE_NAME),
        ),
        Err(err) => check("config", Status::Error, format!("{err:#}")),
    }
}

fn templates_ok(boundary: &Path) -> Check {
    let count = std::fs::read_dir(boundary.join(templates::PROJECT_DIR))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "md") && e.path().is_file())
                .count()
        })
        .unwrap_or(0);
    let message = match count {
        0 => format!("built-in templates only (no {})", templates::PROJECT_DIR),
        1 => format!("1 project template in {} is valid", templates::PROJECT_DIR),
        n => format!(
            "{n} project templates in {} are valid",
            templates::PROJECT_DIR
        ),
    };
    check("templates", Status::Ok, message)
}

fn baseline_check(boundary: &Path) -> Check {
    match baseline::entry_count(boundary) {
        Ok(None) => check(
            "baseline",
            Status::Ok,
            format!("none ({} not present)", baseline::FILE_NAME),
        ),
        Ok(Some(n)) => check(
            "baseline",
            Status::Ok,
            format!(
                "{} has {n} entr{}",
                baseline::FILE_NAME,
                if n == 1 { "y" } else { "ies" }
            ),
        ),
        Err(err) => check(
            "baseline",
            Status::Error,
            format!("{err:#}; fix it, or regenerate it with `docsin baseline`"),
        ),
    }
}

fn lock_check(boundary: &Path) -> Check {
    match lock::load(boundary) {
        Ok(None) => check(
            "lock",
            Status::Ok,
            format!("none ({} not present)", lock::FILE_NAME),
        ),
        Ok(Some(entries)) => {
            let missing: BTreeSet<&str> = entries
                .iter()
                .map(|e| e.doc.as_str())
                .filter(|doc| !boundary.join(doc).is_file())
                .collect();
            if missing.is_empty() {
                let n = entries.len();
                check(
                    "lock",
                    Status::Ok,
                    format!(
                        "{} has {n} entr{}",
                        lock::FILE_NAME,
                        if n == 1 { "y" } else { "ies" }
                    ),
                )
            } else {
                let docs: Vec<&str> = missing.into_iter().collect();
                let listed = if docs.len() > 3 {
                    format!("{} docs (first: {})", docs.len(), docs[..3].join(", "))
                } else {
                    docs.join(", ")
                };
                check(
                    "lock",
                    Status::Warn,
                    format!(
                        "{} has entries for docs that no longer exist: {listed}; run `docsin \
                         accept` to drop them",
                        lock::FILE_NAME
                    ),
                )
            }
        }
        Err(err) => check(
            "lock",
            Status::Error,
            format!("{err:#}; fix it, or regenerate it with `docsin accept`"),
        ),
    }
}

fn rumdl(boundary: &Path) -> Check {
    match format::check_config(boundary) {
        Ok(None) => check(
            "rumdl",
            Status::Ok,
            "none (.rumdl.toml not present; rumdl defaults apply)",
        ),
        Ok(Some(warnings)) if warnings.is_empty() => {
            check("rumdl", Status::Ok, ".rumdl.toml is valid")
        }
        Ok(Some(warnings)) => check(
            "rumdl",
            Status::Warn,
            format!(".rumdl.toml: {}", warnings.join("; ")),
        ),
        Err(err) => check("rumdl", Status::Error, format!("{err:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::relativize;

    fn rel(message: &str, boundary: &str, relative: &str) -> String {
        relativize(message, &[boundary.to_owned()], relative)
    }

    #[test]
    fn a_file_in_the_boundary_loses_the_prefix_when_cwd_is_the_boundary() {
        assert_eq!(rel("/w/repo/a.md", "/w/repo", "."), "a.md");
        assert_eq!(
            rel("invalid `/w/repo/docsin.toml`: bad", "/w/repo", "."),
            "invalid `docsin.toml`: bad"
        );
    }

    #[test]
    fn from_a_subdirectory_the_boundary_becomes_the_relative_path() {
        assert_eq!(rel("/w/repo/a.md", "/w/repo", ".."), "../a.md");
        assert_eq!(rel("/w/repo/a/b.md", "/w/repo", "../.."), "../../a/b.md");
    }

    #[test]
    fn the_boundary_itself_becomes_the_relative_path() {
        assert_eq!(rel("root `/w/repo`", "/w/repo", "."), "root `.`");
        assert_eq!(rel("root `/w/repo`: x", "/w/repo", ".."), "root `..`: x");
        assert_eq!(rel("/w/repo", "/w/repo", "."), ".");
    }

    #[test]
    fn a_sibling_sharing_the_boundary_as_a_prefix_is_unchanged() {
        assert_eq!(rel("/w/repo-old/a.md", "/w/repo", "."), "/w/repo-old/a.md");
        assert_eq!(rel("/w/repo2", "/w/repo", ".."), "/w/repo2");
        assert_eq!(
            rel("see `/w/repo-old/a.md` and /w/repo/b.md", "/w/repo", "."),
            "see `/w/repo-old/a.md` and b.md"
        );
    }

    #[test]
    fn a_longer_path_that_merely_contains_the_boundary_is_unchanged() {
        assert_eq!(rel("/x/w/repo/a.md", "/w/repo", "."), "/x/w/repo/a.md");
        assert_eq!(rel("`/x/w/repo`", "/w/repo", "."), "`/x/w/repo`");
        assert_eq!(rel("a/w/repo/b", "/w/repo", ".."), "a/w/repo/b");
    }

    #[test]
    fn either_separator_may_follow_the_boundary() {
        assert_eq!(rel("/w/repo\\a.md", "/w/repo", "."), "a.md");
        assert_eq!(rel("/w/repo\\a.md", "/w/repo", ".."), "../a.md");
        assert_eq!(
            rel("/w/repo-old\\a.md", "/w/repo", "."),
            "/w/repo-old\\a.md"
        );
    }

    #[test]
    fn every_occurrence_is_replaced() {
        assert_eq!(
            rel("`/w/repo/a.md` vs `/w/repo/b.md`", "/w/repo", "."),
            "`a.md` vs `b.md`"
        );
    }

    #[test]
    fn the_longest_matching_spelling_wins() {
        let prefixes = ["/private/w/repo".to_owned(), "/w/repo".to_owned()];
        assert_eq!(
            relativize("/private/w/repo/a.md and /w/repo/b.md", &prefixes, "."),
            "a.md and b.md"
        );
    }
}
