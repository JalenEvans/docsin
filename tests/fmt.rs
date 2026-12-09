//! `docsin fmt`: rumdl-backed formatting with `--check`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;

fn docsin(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .arg("fmt")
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

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

/// Content that fmt rewrites (MD018), and its formatted form.
const BAD: &str = "#Title\n";
const GOOD: &str = "# Title\n";

#[track_caller]
fn assert_fmt_ok(cwd: &Path, args: &[&str]) {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(0), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "fmt prints nothing on stdout, args {args:?}");
}

#[track_caller]
fn assert_tool_error(cwd: &Path, args: &[&str]) {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(2), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

fn git_init(dir: &Path) -> bool {
    std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(dir)
        .status()
        .is_ok_and(|status| status.success())
}

// --- rewriting ---

#[test]
fn fmt_fixes_a_missing_space_after_the_heading_hash() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), GOOD);
}

#[test]
fn fmt_inserts_a_blank_line_after_a_heading() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# Title\ntext\n");
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), "# Title\n\ntext\n");
}

#[test]
fn fmt_leaves_clean_files_untouched() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# Title\n\ntext\n");
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), "# Title\n\ntext\n");
}

#[test]
fn fmt_walks_directories_and_formats_every_markdown_file() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    write(dir.path(), "sub/deep/b.md", BAD);
    write(dir.path(), "notes.txt", BAD);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), GOOD);
    assert_eq!(read(dir.path(), "sub/deep/b.md"), GOOD);
    assert_eq!(
        read(dir.path(), "notes.txt"),
        BAD,
        "non-Markdown is ignored"
    );
}

#[test]
fn fmt_only_touches_the_requested_paths() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    write(dir.path(), "sub/b.md", BAD);
    write(dir.path(), "other/c.md", BAD);
    assert_fmt_ok(dir.path(), &["sub", "a.md"]);
    assert_eq!(read(dir.path(), "a.md"), GOOD);
    assert_eq!(read(dir.path(), "sub/b.md"), GOOD);
    assert_eq!(read(dir.path(), "other/c.md"), BAD);
}

#[test]
fn fmt_does_not_report_link_findings() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "#Title\n\n[x](gone)\n");
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), "# Title\n\n[x](gone)\n");
}

#[test]
fn fmt_preserves_front_matter() {
    let dir = tempfile::tempdir().unwrap();
    let front = "---\ntype: how-to\ntags: [a,b]\n---\n\n";
    write(dir.path(), "a.md", &format!("{front}#Title\n\ntext\n"));
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(
        read(dir.path(), "a.md"),
        format!("{front}# Title\n\ntext\n")
    );
}

// --- idempotence ---

#[test]
fn fmt_is_idempotent_and_check_passes_afterwards() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "#Title\ntext\n## Sub\nmore\n");
    assert_fmt_ok(dir.path(), &[]);
    let first = read(dir.path(), "a.md");
    assert_ne!(
        first, "#Title\ntext\n## Sub\nmore\n",
        "the file must change"
    );
    assert!(first.starts_with("# Title\n"), "{first:?}");
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(
        read(dir.path(), "a.md"),
        first,
        "second run must be a no-op"
    );
    assert_fmt_ok(dir.path(), &["--check"]);
}

// --- --check ---

#[test]
fn check_lists_files_that_would_change_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "z.md", BAD);
    write(dir.path(), "b/c.md", BAD);
    write(dir.path(), "a.md", BAD);
    write(dir.path(), "clean.md", "# Clean\n\ntext\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["--check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(stdout, "a.md\nb/c.md\nz.md\n");
    for path in ["z.md", "b/c.md", "a.md"] {
        assert_eq!(read(dir.path(), path), BAD, "{path} must not be written");
    }
}

#[test]
fn check_on_formatted_files_is_silent_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# Title\n\ntext\n");
    assert_fmt_ok(dir.path(), &["--check"]);
}

#[test]
fn check_paths_are_relative_to_the_working_directory() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/a.md", BAD);
    write(dir.path(), "top.md", BAD);
    let (code, stdout, stderr) = docsin(&dir.path().join("docs"), &["--check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(stdout, "a.md\n");
}

// --- discovery parity with `check` ---

#[test]
fn fmt_honors_gitignore_and_config_and_flag_excludes() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".gitignore", "ignored.md\n");
    write(
        dir.path(),
        "docsin.toml",
        "exclude = [\"from-config.md\"]\n",
    );
    for name in ["a.md", "ignored.md", "from-config.md", "from-flag.md"] {
        write(dir.path(), name, BAD);
    }
    assert_fmt_ok(dir.path(), &["--exclude", "from-flag.md"]);
    assert_eq!(read(dir.path(), "a.md"), GOOD);
    for name in ["ignored.md", "from-config.md", "from-flag.md"] {
        assert_eq!(read(dir.path(), name), BAD, "{name} must stay untouched");
    }
}

#[test]
fn fmt_check_honors_excludes_too() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    write(dir.path(), "skip/b.md", BAD);
    let (code, stdout, stderr) = docsin(dir.path(), &["--check", "--exclude", "skip/"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(stdout, "a.md\n");
}

#[test]
fn explicit_files_are_formatted_even_when_excluded() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    assert_fmt_ok(dir.path(), &["--exclude", "*.md", "a.md"]);
    assert_eq!(read(dir.path(), "a.md"), GOOD);
}

#[test]
fn explicit_non_markdown_file_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "notes.txt", BAD);
    assert_tool_error(dir.path(), &["notes.txt"]);
    assert_tool_error(dir.path(), &["--check", "notes.txt"]);
    assert_eq!(read(dir.path(), "notes.txt"), BAD);
}

#[test]
fn nonexistent_path_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", BAD);
    assert_tool_error(dir.path(), &["missing.md"]);
    assert_tool_error(dir.path(), &["--check", "missing.md"]);
    assert_eq!(
        read(dir.path(), "a.md"),
        BAD,
        "nothing is written on exit 2"
    );
}

// --- rumdl config ---

#[test]
fn rumdl_toml_at_the_working_directory_is_used() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[global]\ndisable = [\"MD018\"]\n",
    );
    write(dir.path(), "a.md", BAD);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), BAD);
    assert_fmt_ok(dir.path(), &["--check"]);
}

#[test]
fn rumdl_toml_at_the_repository_root_applies_from_a_subdirectory() {
    let repo = tempfile::tempdir().unwrap();
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(
        repo.path(),
        ".rumdl.toml",
        "[global]\ndisable = [\"MD018\"]\n",
    );
    write(repo.path(), "docs/a.md", BAD);
    assert_fmt_ok(&repo.path().join("docs"), &[]);
    assert_eq!(read(repo.path(), "docs/a.md"), BAD);
}

#[test]
fn rumdl_toml_above_the_boundary_is_not_read() {
    let outer = tempfile::tempdir().unwrap();
    write(
        outer.path(),
        ".rumdl.toml",
        "[global]\ndisable = [\"MD018\"]\n",
    );
    write(outer.path(), "proj/a.md", BAD);
    if !git_init(&outer.path().join("proj")) {
        eprintln!("skipped: git is not available");
        return;
    }
    assert_fmt_ok(&outer.path().join("proj"), &[]);
    assert_eq!(read(outer.path(), "proj/a.md"), GOOD);
}

#[test]
fn invalid_rumdl_toml_is_a_tool_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".rumdl.toml", "[global\n");
    write(dir.path(), "a.md", BAD);
    assert_tool_error(dir.path(), &[]);
    assert_tool_error(dir.path(), &["--check"]);
    assert_eq!(read(dir.path(), "a.md"), BAD);
}

#[test]
fn per_file_ignores_disable_rules_only_for_matching_files() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[per-file-ignores]\n\"CHANGELOG.md\" = [\"MD018\"]\n",
    );
    write(dir.path(), "CHANGELOG.md", BAD);
    write(dir.path(), "other.md", BAD);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "CHANGELOG.md"), BAD);
    assert_eq!(read(dir.path(), "other.md"), GOOD);
}

/// mkdocs keeps four-space list indentation; the standard flavor rewrites it
/// to two spaces.
#[test]
fn per_file_flavor_changes_formatting_only_for_matching_files() {
    const NESTED: &str = "# T\n\n- a\n    - b\n";
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[per-file-flavor]\n\"a.md\" = \"mkdocs\"\n",
    );
    write(dir.path(), "a.md", NESTED);
    write(dir.path(), "b.md", NESTED);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "a.md"), NESTED);
    assert_eq!(read(dir.path(), "b.md"), "# T\n\n- a\n  - b\n");
}

/// Patterns are matched against `/`-separated paths relative to the root, on
/// every OS.
#[test]
fn per_file_ignores_match_nested_globs() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[per-file-ignores]\n\"docs/*.md\" = [\"MD018\"]\n",
    );
    write(dir.path(), "docs/a.md", BAD);
    write(dir.path(), "other.md", BAD);
    assert_fmt_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), "docs/a.md"), BAD);
    assert_eq!(read(dir.path(), "other.md"), GOOD);
}

#[test]
fn unknown_config_keys_warn_on_stderr_without_failing() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".rumdl.toml", "[global]\nbogus = 1\n");
    write(dir.path(), "a.md", GOOD);
    let (code, stdout, stderr) = docsin(dir.path(), &[]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.contains("warning:"), "stderr: {stderr}");
    assert_eq!(read(dir.path(), "a.md"), GOOD);
}
