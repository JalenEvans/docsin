//! `--dry-run` on `baseline`, `accept`, `new` and `init`: print what would
//! change as a unified diff (or report), and write nothing.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

const BASELINE: &str = "docsin.baseline.json";
const LOCK: &str = "docsin.lock";
const SVC: &str = "public class Svc\n{\npublic int M(int x) { return x; }\n}\n";
const SVC_CHANGED: &str = "public class Svc\n{\npublic long M(int x) { return x; }\n}\n";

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

#[track_caller]
fn ok(cwd: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(0), "args {args:?}, stderr: {stderr}");
    stdout
}

#[track_caller]
fn tool_error(cwd: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(2), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    stderr
}

/// Asserts `diff` is a unified diff of `old` to `new` and returns its body
/// lines (everything after the two header lines).
#[track_caller]
fn body<'a>(diff: &'a str, old: &str, new: &str) -> Vec<&'a str> {
    let mut lines = diff.lines();
    assert_eq!(lines.next(), Some(format!("--- {old}").as_str()), "{diff}");
    assert_eq!(lines.next(), Some(format!("+++ {new}").as_str()), "{diff}");
    let rest: Vec<&str> = lines.collect();
    assert!(
        rest.first().is_some_and(|l| l.starts_with("@@ ")),
        "hunk header expected: {diff}"
    );
    for line in &rest {
        assert!(
            line.starts_with("@@ ")
                || line.starts_with('+')
                || line.starts_with('-')
                || line.starts_with(' '),
            "not a diff line: {line:?} in {diff}"
        );
    }
    rest
}

fn added<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    lines
        .iter()
        .filter(|l| l.starts_with('+'))
        .copied()
        .collect()
}

fn removed<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    lines
        .iter()
        .filter(|l| l.starts_with('-'))
        .copied()
        .collect()
}

fn any_contains(lines: &[&str], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

// --- baseline ---

#[test]
fn baseline_dry_run_for_a_new_file_diffs_against_dev_null_and_writes_nothing() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    let diff = ok(dir.path(), &["baseline", "--dry-run"]);
    let lines = body(&diff, "/dev/null", BASELINE);
    assert!(removed(&lines).is_empty(), "{diff}");
    assert!(any_contains(&added(&lines), "\"path\": \"a.md\""), "{diff}");
    assert!(!dir.path().join(BASELINE).exists());
}

#[test]
fn baseline_dry_run_shows_additions_and_removals_against_the_existing_file() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    ok(dir.path(), &["baseline"]);
    let before = fs::read(dir.path().join(BASELINE)).unwrap();

    write(dir.path(), "b.md", "[y](gone-too)\n");
    let diff = ok(dir.path(), &["baseline", "--dry-run"]);
    let lines = body(&diff, BASELINE, BASELINE);
    assert!(any_contains(&added(&lines), "\"path\": \"b.md\""), "{diff}");
    assert!(any_contains(&added(&lines), "gone-too"), "{diff}");
    assert_eq!(fs::read(dir.path().join(BASELINE)).unwrap(), before);

    write(dir.path(), "b.md", "fine\n");
    write(dir.path(), "a.md", "fine\n");
    let diff = ok(dir.path(), &["baseline", "--dry-run"]);
    let lines = body(&diff, BASELINE, BASELINE);
    assert!(
        any_contains(&removed(&lines), "\"path\": \"a.md\""),
        "{diff}"
    );
    assert_eq!(fs::read(dir.path().join(BASELINE)).unwrap(), before);
}

#[test]
fn baseline_dry_run_prints_nothing_when_nothing_would_change() {
    let dir = project(&[("a.md", "[x](gone)\n")]);
    ok(dir.path(), &["baseline"]);
    assert_eq!(ok(dir.path(), &["baseline", "--dry-run"]), "");
}

#[test]
fn baseline_dry_run_paths_are_cwd_relative_from_a_subdirectory() {
    let repo = project(&[("docs/a.md", "[x](gone)\n")]);
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    let diff = ok(&repo.path().join("docs"), &["baseline", "--dry-run"]);
    body(&diff, "/dev/null", &format!("../{BASELINE}"));
    assert!(!repo.path().join(BASELINE).exists());
}

#[test]
fn baseline_dry_run_is_deterministic_and_matches_the_real_run() {
    let dir = project(&[("a.md", "[x](gone)\n"), ("b.md", "[y](gone)\n")]);
    let first = ok(dir.path(), &["baseline", "--dry-run"]);
    assert_eq!(first, ok(dir.path(), &["baseline", "--dry-run"]));
    ok(dir.path(), &["baseline"]);
    let written = fs::read_to_string(dir.path().join(BASELINE)).unwrap();
    let lines = body(&first, "/dev/null", BASELINE);
    // Every line of the written file appears as an added line.
    let added_text: Vec<&str> = added(&lines).iter().map(|l| &l[1..]).collect();
    assert_eq!(added_text, written.lines().collect::<Vec<_>>());
}

#[test]
fn baseline_dry_run_tool_error_exits_2_and_writes_nothing() {
    let dir = project(&[
        ("a.md", "[x](gone)\n"),
        (".docsin/templates/broken.md", "# No front matter\n"),
    ]);
    tool_error(dir.path(), &["baseline", "--dry-run"]);
    assert!(!dir.path().join(BASELINE).exists());
}

// --- accept ---

fn staleness_project() -> TempDir {
    project(&[("Svc.cs", SVC), ("a.md", "[m](Svc.cs#Svc.M)\n")])
}

#[test]
fn accept_dry_run_for_a_new_lock_diffs_against_dev_null_and_writes_nothing() {
    let dir = staleness_project();
    let diff = ok(dir.path(), &["accept", "--dry-run"]);
    let lines = body(&diff, "/dev/null", LOCK);
    assert!(removed(&lines).is_empty(), "{diff}");
    assert!(
        any_contains(&added(&lines), "\"symbol\": \"Svc.M\""),
        "{diff}"
    );
    assert!(any_contains(&added(&lines), "\"doc\": \"a.md\""), "{diff}");
    assert!(!dir.path().join(LOCK).exists());
}

#[test]
fn accept_dry_run_shows_the_changed_fingerprint_and_leaves_the_lock_alone() {
    let dir = staleness_project();
    ok(dir.path(), &["accept"]);
    let before = fs::read(dir.path().join(LOCK)).unwrap();
    write(dir.path(), "Svc.cs", SVC_CHANGED);
    let diff = ok(dir.path(), &["accept", "--dry-run"]);
    let lines = body(&diff, LOCK, LOCK);
    assert!(any_contains(&removed(&lines), "\"fingerprint\""), "{diff}");
    assert!(any_contains(&added(&lines), "\"fingerprint\""), "{diff}");
    assert_eq!(fs::read(dir.path().join(LOCK)).unwrap(), before);
}

#[test]
fn accept_dry_run_prints_nothing_after_a_real_accept() {
    let dir = staleness_project();
    ok(dir.path(), &["accept"]);
    assert_eq!(ok(dir.path(), &["accept", "--dry-run"]), "");
    write(dir.path(), "Svc.cs", SVC_CHANGED);
    ok(dir.path(), &["accept"]);
    assert_eq!(ok(dir.path(), &["accept", "--dry-run"]), "");
}

#[test]
fn accept_dry_run_honors_paths() {
    let dir = project(&[
        ("Svc.cs", SVC),
        ("a.md", "[m](Svc.cs#Svc.M)\n"),
        ("b.md", "[m](Svc.cs#Svc.M)\n"),
    ]);
    let diff = ok(dir.path(), &["accept", "--dry-run", "a.md"]);
    let lines = body(&diff, "/dev/null", LOCK);
    assert!(any_contains(&added(&lines), "\"doc\": \"a.md\""), "{diff}");
    assert!(!any_contains(&lines, "b.md"), "{diff}");
}

#[test]
fn accept_dry_run_is_deterministic() {
    let dir = staleness_project();
    let first = ok(dir.path(), &["accept", "--dry-run"]);
    assert_eq!(first, ok(dir.path(), &["accept", "--dry-run"]));
}

#[test]
fn accept_dry_run_tool_error_exits_2() {
    let dir = staleness_project();
    write(dir.path(), LOCK, "{not json");
    tool_error(dir.path(), &["accept", "--dry-run"]);
    assert_eq!(
        fs::read_to_string(dir.path().join(LOCK)).unwrap(),
        "{not json"
    );
}

// --- new ---

#[test]
fn new_dry_run_prints_the_file_as_an_addition_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let diff = ok(
        dir.path(),
        &["new", "how-to", "x.md", "--set", "goal=deploy", "--dry-run"],
    );
    let lines = body(&diff, "/dev/null", "x.md");
    assert!(removed(&lines).is_empty(), "{diff}");
    let text: Vec<&str> = added(&lines).iter().map(|l| &l[1..]).collect();
    assert!(text.contains(&"# How to deploy"), "{diff}");
    assert!(text.contains(&"## Steps"), "{diff}");
    assert!(!dir.path().join("x.md").exists());
}

#[test]
fn new_dry_run_matches_what_the_real_run_writes() {
    let dir = tempfile::tempdir().unwrap();
    let diff = ok(dir.path(), &["new", "how-to", "x.md", "--dry-run"]);
    let lines = body(&diff, "/dev/null", "x.md");
    let text: Vec<&str> = added(&lines).iter().map(|l| &l[1..]).collect();
    ok(dir.path(), &["new", "how-to", "x.md"]);
    let written = fs::read_to_string(dir.path().join("x.md")).unwrap();
    assert_eq!(text, written.lines().collect::<Vec<_>>());
}

#[test]
fn new_dry_run_paths_are_cwd_relative() {
    let dir = tempfile::tempdir().unwrap();
    let diff = ok(dir.path(), &["new", "how-to", "out/deep/x.md", "--dry-run"]);
    body(&diff, "/dev/null", "out/deep/x.md");
    assert!(!dir.path().join("out").exists(), "no directories created");
}

#[test]
fn new_dry_run_onto_an_existing_file_is_refused_like_a_real_run() {
    let dir = project(&[("x.md", "precious\n")]);
    let stderr = tool_error(dir.path(), &["new", "how-to", "x.md", "--dry-run"]);
    assert!(stderr.contains("already exists"), "{stderr}");
    assert!(stderr.contains("x.md"), "{stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join("x.md")).unwrap(),
        "precious\n"
    );
}

#[test]
fn new_dry_run_with_an_unknown_type_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    tool_error(dir.path(), &["new", "nope", "x.md", "--dry-run"]);
    assert!(!dir.path().join("x.md").exists());
}

#[test]
fn new_dry_run_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let args = ["new", "how-to", "x.md", "--dry-run"];
    assert_eq!(ok(dir.path(), &args), ok(dir.path(), &args));
}

// --- init ---

#[test]
fn init_dry_run_reports_what_it_would_do_and_writes_nothing() {
    let dir = project(&[("README.md", "# X\n\ntext\n"), ("a.md", "[x](gone)\n")]);
    let stdout = ok(dir.path(), &["init", "--dry-run"]);
    assert!(stdout.contains("Would create docsin.toml"), "{stdout}");
    assert!(!stdout.contains("Created"), "{stdout}");
    assert!(stdout.contains("Found 2 Markdown files"), "{stdout}");
    assert!(stdout.contains("README.md: readme"), "{stdout}");
    assert!(stdout.contains("docsin check"), "{stdout}");
    assert!(!dir.path().join("docsin.toml").exists());
}

#[test]
fn init_dry_run_with_an_existing_config_is_refused_like_a_real_run() {
    let dir = project(&[("docsin.toml", "exclude = []\n")]);
    let (code, stdout, stderr) = docsin(dir.path(), &["init", "--dry-run"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.contains("exists"), "{stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join("docsin.toml")).unwrap(),
        "exclude = []\n"
    );
}

#[test]
fn init_dry_run_with_a_tool_error_exits_2() {
    let dir = project(&[
        ("a.md", "# A\n"),
        (".docsin/templates/broken.md", "# No front matter\n"),
    ]);
    tool_error(dir.path(), &["init", "--dry-run"]);
    assert!(!dir.path().join("docsin.toml").exists());
}

#[test]
fn init_dry_run_is_deterministic_and_matches_the_real_report_otherwise() {
    let files = [("README.md", "# X\n\ntext\n"), ("a.md", "[x](gone)\n")];
    let first = project(&files);
    let second = project(&files);
    let dry = ok(first.path(), &["init", "--dry-run"]);
    assert_eq!(dry, ok(first.path(), &["init", "--dry-run"]));
    let real = ok(second.path(), &["init"]);
    assert_eq!(
        dry.replace("Would create", "Created"),
        real,
        "only the first line differs"
    );
}
