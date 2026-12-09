//! `--exclude` and the `docsin.toml` `exclude` list.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

fn run(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .arg("check")
        .args(args)
        .output()
        .expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout is not UTF-8"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Asserts the exact human output, and the exit code it implies.
#[track_caller]
fn assert_findings(cwd: &Path, args: &[&str], expected: &[String]) {
    let (code, stdout, stderr) = run(cwd, args);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(code, Some(want_code), "args {args:?}, stderr: {stderr}");
}

/// The finding for a file written by `broken_files`.
fn broken(path: &str) -> String {
    format!("{path}:1:1: missing-target link target `gone` does not exist")
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A temp dir where each named file holds one broken link.
fn broken_files(names: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        write(dir.path(), name, "[x](gone)\n");
    }
    dir
}

// --- the flag ---

#[test]
fn exclude_flag_skips_matching_files_and_directories() {
    let dir = broken_files(&[
        "a.md",
        "b.draft.md",
        "sub/c.draft.md",
        "fixtures/d.md",
        "sub/fixtures/deep/e.md",
    ]);
    assert_findings(
        dir.path(),
        &["--exclude", "fixtures/", "--exclude", "*.draft.md"],
        &[broken("a.md")],
    );
}

#[test]
fn exclude_patterns_are_rooted_at_cwd() {
    let dir = broken_files(&["top.md", "sub/top.md", "sub/skip.md"]);
    assert_findings(
        dir.path(),
        &["--exclude", "/top.md", "--exclude", "sub/skip.md", "sub"],
        &[broken("sub/top.md")],
    );
    assert_findings(
        dir.path(),
        &["--exclude", "/top.md", "--exclude", "sub/skip.md"],
        &[broken("sub/top.md")],
    );
}

// --- the config file ---

#[test]
fn config_exclude_applies_at_cwd_outside_a_repo() {
    let dir = broken_files(&["a.md", "drafts/d.md"]);
    write(dir.path(), "docsin.toml", "exclude = [\"drafts/\"]\n");
    assert_findings(dir.path(), &[], &[broken("a.md")]);
}

#[test]
fn repository_root_config_applies_from_a_subdirectory() {
    let repo = broken_files(&["docs/a.md", "docs/drafts/d.md"]);
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(repo.path())
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "docsin.toml", "exclude = [\"docs/drafts/\"]\n");
    assert_findings(&repo.path().join("docs"), &[], &[broken("a.md")]);
    assert_findings(repo.path(), &[], &[broken("docs/a.md")]);
}

/// Excludes behave like `.gitignore`: they cover a defaulted root, but not an
/// explicitly passed one.
#[test]
fn config_exclude_covers_the_default_root_but_not_an_explicit_one() {
    let repo = broken_files(&["docs/x.md"]);
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(repo.path())
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "docsin.toml", "exclude = [\"docs/\"]\n");
    let docs = repo.path().join("docs");
    assert_findings(&docs, &[], &[]);
    assert_findings(&docs, &["."], &[broken("x.md")]);
}

#[test]
fn config_above_the_boundary_is_not_read() {
    let outer = broken_files(&["proj/a.md"]);
    write(outer.path(), "docsin.toml", "exclude = [\"*.md\"]\n");
    assert_findings(&outer.path().join("proj"), &[], &[broken("a.md")]);
}

// --- what excludes do not affect ---

#[test]
fn excludes_never_remove_explicitly_passed_files() {
    let dir = broken_files(&["a.md"]);
    assert_findings(
        dir.path(),
        &["--exclude", "*.md", "a.md"],
        &[broken("a.md")],
    );
    write(dir.path(), "docsin.toml", "exclude = [\"*.md\"]\n");
    assert_findings(dir.path(), &["a.md"], &[broken("a.md")]);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn excluded_files_are_still_link_and_anchor_targets() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "ex.md", "# Heading\n\n[x](gone)\n");
    write(
        dir.path(),
        "index.md",
        "[a](ex.md)\n[b](ex.md#heading)\n[c](ex.md#nope)\n",
    );
    assert_findings(
        dir.path(),
        &["--exclude", "ex.md"],
        &["index.md:3:1: missing-anchor anchor `#nope` not found in `ex.md`".to_owned()],
    );
}

#[test]
fn exclude_flag_and_config_exclude_combine() {
    let dir = broken_files(&["a.md", "from-config.md", "from-flag.md"]);
    write(
        dir.path(),
        "docsin.toml",
        "exclude = [\"from-config.md\"]\n",
    );
    assert_findings(
        dir.path(),
        &["--exclude", "from-flag.md"],
        &[broken("a.md")],
    );
}

// --- config errors ---

#[track_caller]
fn assert_config_error(config: &str) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "clean\n");
    write(dir.path(), "docsin.toml", config);
    let (code, stdout, stderr) = run(dir.path(), &[]);
    assert_eq!(code, Some(2), "config {config:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

#[test]
fn malformed_config_is_a_tool_error() {
    assert_config_error("exclude = [\n");
}

#[test]
fn unknown_config_key_is_a_tool_error() {
    assert_config_error("exlude = []\n");
}

#[test]
fn non_string_array_exclude_is_a_tool_error() {
    assert_config_error("exclude = \"a.md\"\n");
    assert_config_error("exclude = [1]\n");
}

// --- pattern syntax ---

#[test]
fn invalid_exclude_flag_pattern_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "clean\n");
    let (code, stdout, stderr) = run(dir.path(), &["--exclude", "a/{b"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

#[test]
fn invalid_config_exclude_pattern_is_a_tool_error() {
    assert_config_error("exclude = [\"a/{b\"]\n");
}

/// An unclosed `[` is taken literally, as Git does.
#[test]
fn unclosed_bracket_pattern_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "clean\n");
    assert_findings(dir.path(), &["--exclude", "a["], &[]);
}

// --- layering ---

#[test]
fn exclude_flag_negation_re_includes_what_config_excluded() {
    let dir = broken_files(&["keep.draft.md", "other.draft.md"]);
    write(dir.path(), "docsin.toml", "exclude = [\"*.draft.md\"]\n");
    assert_findings(
        dir.path(),
        &["--exclude", "!keep.draft.md"],
        &[broken("keep.draft.md")],
    );
}

#[test]
fn gitignore_negation_does_not_undo_a_config_exclude() {
    let dir = broken_files(&["x.md", "y.md"]);
    write(dir.path(), ".gitignore", "!y.md\n");
    write(dir.path(), "docsin.toml", "exclude = [\"y.md\"]\n");
    assert_findings(dir.path(), &[], &[broken("x.md")]);
}

// --- this repository ---

/// Needs a root `docsin.toml` that excludes `tests/fixtures/`.
#[test]
fn this_repository_passes_its_own_check() {
    assert_findings(Path::new(env!("CARGO_MANIFEST_DIR")), &[], &[]);
}
