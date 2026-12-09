//! `docsin baseline` and baseline suppression in `docsin check`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

const BASELINE: &str = "docsin.baseline.json";

fn docsin(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout is not UTF-8"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read_baseline(root: &Path) -> String {
    fs::read_to_string(root.join(BASELINE)).expect("baseline file was not written")
}

/// Asserts the exact human output of `check`, and the exit code it implies.
#[track_caller]
fn assert_check(cwd: &Path, args: &[&str], expected: &[String]) {
    let mut full = vec!["check"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(code, Some(want_code), "args {args:?}, stderr: {stderr}");
}

#[track_caller]
fn assert_baseline_ok(cwd: &Path, args: &[&str]) {
    let mut full = vec!["baseline"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    assert_eq!(code, Some(0), "baseline {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "baseline must not print findings");
}

fn broken(path: &str, line: u32) -> String {
    format!("{path}:{line}:1: missing-target link target `gone` does not exist")
}

/// Initializes a git repo so the dir is a boundary; `false` if git is missing.
fn git_init(dir: &Path) -> bool {
    std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(dir)
        .status()
        .is_ok_and(|status| status.success())
}

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in files {
        write(dir.path(), name, content);
    }
    dir
}

// --- the happy path ---

#[test]
fn baseline_then_check_is_clean() {
    let dir = project(&[("a.md", "[x](gone)\n"), ("b.md", "[y](gone)\n")]);
    assert_check(dir.path(), &[], &[broken("a.md", 1), broken("b.md", 1)]);
    assert_baseline_ok(dir.path(), &[]);
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn new_finding_is_reported_while_baselined_one_stays_suppressed() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    write(dir.path(), "new.md", "[z](gone)\n");
    assert_check(dir.path(), &[], &[broken("new.md", 1)]);
}

#[test]
fn moving_a_baselined_finding_to_another_line_keeps_it_suppressed() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "intro\n\ntext\n[x](gone)\n");
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn baseline_entries_suppress_at_most_one_finding_each() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "[x](gone)\n[y](gone)\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        1,
        "exactly one duplicate must remain: {stdout}"
    );
    assert!(
        lines[0].starts_with("a.md:") && lines[0].contains("missing-target"),
        "unexpected finding: {}",
        lines[0]
    );
}

#[test]
fn baseline_keeps_duplicates_one_entry_per_finding() {
    let dir = project(&[("a.md", "[x](gone)\n[y](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    let content = read_baseline(dir.path());
    assert_eq!(
        content.matches("\"missing-target\"").count(),
        2,
        "{content}"
    );
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn entries_that_match_nothing_are_ignored() {
    let dir = project(&[("a.md", "[x](gone)\n"), ("b.md", "[y](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "clean\n");
    fs::remove_file(dir.path().join("b.md")).unwrap();
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn different_path_rule_or_message_is_not_suppressed() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    // Same message, different path.
    write(dir.path(), "a.md", "clean\n");
    write(dir.path(), "moved.md", "[x](gone)\n");
    assert_check(dir.path(), &[], &[broken("moved.md", 1)]);
    // Same path, different message.
    write(dir.path(), "moved.md", "clean\n");
    write(dir.path(), "a.md", "[x](other)\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-target link target `other` does not exist".to_owned()],
    );
}

// --- --no-baseline ---

#[test]
fn no_baseline_ignores_the_file() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    assert_baseline_ok(dir.path(), &[]);
    assert_check(dir.path(), &[], &[]);
    assert_check(dir.path(), &["--no-baseline"], &[broken("a.md", 1)]);
}

#[test]
fn no_baseline_does_not_read_a_malformed_file() {
    let dir = project(&[("a.md", "[x](gone)\n"), (BASELINE, "{not json")]);
    assert_check(dir.path(), &["--no-baseline"], &[broken("a.md", 1)]);
}

// --- malformed baseline ---

#[track_caller]
fn assert_baseline_error(content: &str) {
    let dir = project(&[("a.md", "[x](gone)\n"), (BASELINE, content)]);
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(2), "baseline {content:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

#[test]
fn malformed_baseline_json_is_a_tool_error() {
    assert_baseline_error("{not json");
    assert_baseline_error("");
}

#[test]
fn wrong_baseline_version_is_a_tool_error() {
    assert_baseline_error(r#"{"version":2,"findings":[]}"#);
    assert_baseline_error(r#"{"findings":[]}"#);
}

#[test]
fn wrong_baseline_shape_is_a_tool_error() {
    assert_baseline_error("[]");
    assert_baseline_error(r#"{"version":1}"#);
    assert_baseline_error(r#"{"version":1,"findings":{}}"#);
    assert_baseline_error(r#"{"version":1,"findings":[{"path":"a.md","rule":"missing-target"}]}"#);
    assert_baseline_error(r#"{"version":1,"findings":[{"path":1,"rule":"r","message":"m"}]}"#);
}

// --- baseline command: errors, overwrite, paths ---

#[test]
fn baseline_overwrites_an_existing_file() {
    let dir = project(&[("a.md", "[x](gone)\n"), (BASELINE, "garbage")]);
    assert_baseline_ok(dir.path(), &[]);
    assert!(read_baseline(dir.path()).contains("\"missing-target\""));
    write(dir.path(), "a.md", "clean\n");
    assert_baseline_ok(dir.path(), &[]);
    assert!(!read_baseline(dir.path()).contains("missing-target"));
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn baseline_tool_error_exits_2_and_writes_nothing() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    let (code, stdout, stderr) = docsin(dir.path(), &["baseline", "--exclude", "a/{b"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    assert!(!dir.path().join(BASELINE).exists());
}

#[test]
fn baseline_honors_exclude_and_paths() {
    let dir = project(&[("a.md", "[x](gone)\n"), ("skip/b.md", "[y](gone)\n")]);
    assert_baseline_ok(dir.path(), &["--exclude", "skip/"]);
    assert_check(dir.path(), &[], &[broken("skip/b.md", 1)]);
}

#[test]
fn baseline_file_content_is_sorted_and_byte_stable() {
    let dir = project(&[
        ("b.md", "[x](gone)\n"),
        ("a.md", "[x](zzz)\n\n[y](gone)\n[z](gone)\n"),
        ("sub/c.md", "[x](gone)\n"),
    ]);
    assert_baseline_ok(dir.path(), &[]);
    // 2-space indentation, one key per line, sorted by path, rule, message.
    let want = r#"{
  "version": 1,
  "findings": [
    {
      "path": "a.md",
      "rule": "missing-target",
      "message": "link target `gone` does not exist"
    },
    {
      "path": "a.md",
      "rule": "missing-target",
      "message": "link target `gone` does not exist"
    },
    {
      "path": "a.md",
      "rule": "missing-target",
      "message": "link target `zzz` does not exist"
    },
    {
      "path": "b.md",
      "rule": "missing-target",
      "message": "link target `gone` does not exist"
    },
    {
      "path": "sub/c.md",
      "rule": "missing-target",
      "message": "link target `gone` does not exist"
    }
  ]
}
"#;
    assert_eq!(read_baseline(dir.path()), want);
    let first = read_baseline(dir.path());
    assert_baseline_ok(dir.path(), &[]);
    assert_eq!(read_baseline(dir.path()), first, "must be byte-stable");
}

// --- subdirectories ---

#[test]
fn baseline_paths_are_boundary_relative_when_run_from_a_subdirectory() {
    let repo = project(&[("docs/a.md", "[x](gone)\n"), ("top.md", "[x](gone)\n")]);
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    let docs = repo.path().join("docs");
    assert_baseline_ok(&docs, &[]);
    assert!(
        !docs.join(BASELINE).exists(),
        "written at the boundary only"
    );
    let content = read_baseline(repo.path());
    assert!(content.contains(r#""path": "docs/a.md""#), "{content}");
    assert!(!content.contains("top.md"), "only checked files: {content}");
}

#[test]
fn check_from_a_subdirectory_matches_boundary_relative_entries() {
    let repo = project(&[("docs/a.md", "[x](gone)\n")]);
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    assert_baseline_ok(repo.path(), &[]);
    let docs = repo.path().join("docs");
    // Output paths stay cwd-relative, yet the finding is suppressed.
    assert_check(&docs, &[], &[]);
    assert_check(&docs, &["--no-baseline"], &[broken("a.md", 1)]);
    write(repo.path(), "docs/new.md", "[n](gone)\n");
    assert_check(&docs, &[], &[broken("new.md", 1)]);
}

/// A repo whose only finding is an anchor miss in a sibling file: its message
/// embeds the target's path, which must not depend on the cwd.
fn anchor_repo() -> Option<TempDir> {
    let repo = project(&[
        ("docs/a.md", "[x](b.md#nope)\n"),
        ("docs/b.md", "# Other\n"),
    ]);
    git_init(repo.path()).then_some(repo)
}

#[test]
fn anchor_baselined_at_the_root_is_suppressed_from_a_subdirectory() {
    let Some(repo) = anchor_repo() else {
        eprintln!("skipped: git is not available");
        return;
    };
    assert_baseline_ok(repo.path(), &[]);
    let content = read_baseline(repo.path());
    assert!(content.contains("not found in `docs/b.md`"), "{content}");
    assert_check(&repo.path().join("docs"), &[], &[]);
}

#[test]
fn anchor_baselined_in_a_subdirectory_is_suppressed_from_the_root() {
    let Some(repo) = anchor_repo() else {
        eprintln!("skipped: git is not available");
        return;
    };
    assert_baseline_ok(&repo.path().join("docs"), &[]);
    let content = read_baseline(repo.path());
    assert!(content.contains(r#""path": "docs/a.md""#), "{content}");
    assert!(
        content.contains("not found in `docs/b.md`"),
        "message must use the boundary-relative target path: {content}"
    );
    assert_check(repo.path(), &[], &[]);
}

#[test]
fn unsupported_baseline_version_is_named_in_the_error() {
    let dir = project(&[
        ("a.md", "[x](gone)\n"),
        (BASELINE, r#"{"version":2,"findings":[],"extra":1}"#),
    ]);
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert!(
        stderr.contains("unsupported baseline version 2"),
        "stderr: {stderr}"
    );
}
