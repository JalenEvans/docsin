//! The default root follows ignore rules; explicit inputs are always checked.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

/// Asserts the exact human output, and the exit code it implies.
#[track_caller]
fn assert_findings(cwd: &Path, args: &[&str], expected: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .arg("check")
        .args(args)
        .output()
        .expect("failed to run docsin");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        want,
        "args {args:?}, stderr: {stderr}"
    );
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(out.status.code(), Some(want_code), "stderr: {stderr}");
}

/// A repository holding `files`, or `None` without git.
fn repo_with(files: &[(&str, &str)]) -> Option<TempDir> {
    let repo = tempfile::tempdir().unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(repo.path())
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return None;
    }
    for (rel, content) in files {
        let path = repo.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    Some(repo)
}

/// A repository that ignores `docs/`.
fn ignored_docs_repo() -> Option<TempDir> {
    repo_with(&[(".gitignore", "docs/\n"), ("docs/x.md", "[x](gone)\n")])
}

#[test]
fn default_root_inside_an_ignored_directory_reports_nothing() {
    let Some(repo) = ignored_docs_repo() else {
        return;
    };
    assert_findings(&repo.path().join("docs"), &[], &[]);
}

#[test]
fn default_root_under_an_ignored_grandparent_reports_nothing() {
    let Some(repo) = repo_with(&[(".gitignore", "docs/\n"), ("docs/sub/x.md", "[x](gone)\n")])
    else {
        return;
    };
    assert_findings(&repo.path().join("docs/sub"), &[], &[]);
}

#[test]
fn default_root_re_included_by_a_deeper_negation_is_checked() {
    let Some(repo) = repo_with(&[
        (".gitignore", "sub/\n"),
        ("a/.gitignore", "!sub/\n"),
        ("a/sub/x.md", "[x](gone)\n"),
    ]) else {
        return;
    };
    assert_findings(
        &repo.path().join("a/sub"),
        &[],
        &["x.md:1:1: missing-target link target `gone` does not exist"],
    );
}

#[test]
fn explicitly_passed_ignored_directory_is_still_checked() {
    let Some(repo) = ignored_docs_repo() else {
        return;
    };
    assert_findings(
        &repo.path().join("docs"),
        &["."],
        &["x.md:1:1: missing-target link target `gone` does not exist"],
    );
    assert_findings(
        repo.path(),
        &["docs"],
        &["docs/x.md:1:1: missing-target link target `gone` does not exist"],
    );
}
