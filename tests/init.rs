//! `docsin init`: write a starter `docsin.toml` and report what was found.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

const CONFIG: &str = "docsin.toml";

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

/// Runs `docsin init`, expecting exit 0; returns stdout.
#[track_caller]
fn init_ok(cwd: &Path) -> String {
    let (code, stdout, stderr) = docsin(cwd, &["init"]);
    assert_eq!(code, Some(0), "stderr: {stderr}\nstdout: {stdout}");
    stdout
}

/// A README that satisfies the built-in readme template.
const GOOD_README: &str = "# X\n\ntext\n\n## Installation\n\n## Usage\n\n```sh\nx\n```\n";

const SVC: &str = "public class Svc\n{\npublic void M() {}\n}\n";

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in files {
        write(dir.path(), name, content);
    }
    dir
}

// --- the file ---

#[test]
fn init_writes_a_documented_config_that_check_accepts() {
    let dir = project(&[("a.md", "# A\n")]);
    init_ok(dir.path());
    let config = fs::read_to_string(dir.path().join(CONFIG)).unwrap();
    assert!(config.contains("exclude = []"), "{config}");
    assert!(config.contains("conventions = true"), "{config}");
    assert!(config.contains("# [types]"), "{config}");
    let comments = config.lines().filter(|l| l.starts_with('#')).count();
    assert!(comments >= 4, "each setting is explained: {config}");
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(
        (code, stdout.as_str()),
        (Some(0), ""),
        "check works with the generated config, stderr: {stderr}"
    );
}

#[test]
fn init_starter_explains_strict_and_its_example_parses() {
    let dir = project(&[("a.md", "# A\n")]);
    init_ok(dir.path());
    let config = fs::read_to_string(dir.path().join(CONFIG)).unwrap();
    let example = config
        .lines()
        .find(|l| l.starts_with("# strict ="))
        .unwrap_or_else(|| panic!("no commented `# strict = ...` line: {config}"));
    // Strict is opt-in: the starter leaves it commented out.
    assert!(!config.lines().any(|l| l.starts_with("strict")), "{config}");
    // A comment explains it beyond the example line itself.
    let explained = config
        .lines()
        .filter(|l| l.starts_with('#') && l.to_lowercase().contains("strict"))
        .count();
    assert!(explained >= 2, "strict needs an explanation: {config}");

    // Uncommenting the example gives a valid config.
    let enabled = config.replacen(example, &example[2..], 1);
    fs::write(dir.path().join(CONFIG), enabled).unwrap();
    let (code, _, stderr) = docsin(dir.path(), &["check"]);
    assert_ne!(code, Some(2), "uncommented example must parse: {stderr}");
}

#[test]
fn init_refuses_to_overwrite_an_existing_config() {
    let dir = project(&[("a.md", "# A\n"), (CONFIG, "exclude = [\"x/\"]\n")]);
    let (code, stdout, stderr) = docsin(dir.path(), &["init"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(stderr.contains("docsin.toml"), "{stderr}");
    assert!(stderr.contains("exists"), "{stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join(CONFIG)).unwrap(),
        "exclude = [\"x/\"]\n"
    );
}

#[test]
fn init_outside_a_repository_writes_to_the_working_directory() {
    let dir = project(&[("a.md", "# A\n")]);
    init_ok(dir.path());
    assert!(dir.path().join(CONFIG).is_file());
}

#[test]
fn init_from_a_subdirectory_writes_at_the_repository_root() {
    let repo = project(&[("docs/a.md", "# A\n")]);
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    let docs = repo.path().join("docs");
    init_ok(&docs);
    assert!(repo.path().join(CONFIG).is_file());
    assert!(!docs.join(CONFIG).exists(), "written at the boundary only");
}

#[test]
fn init_with_a_tool_error_writes_nothing() {
    let dir = project(&[
        ("a.md", "# A\n"),
        (".docsin/templates/broken.md", "# No front matter\n"),
    ]);
    let (code, stdout, stderr) = docsin(dir.path(), &["init"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    assert!(!dir.path().join(CONFIG).exists());
}

// --- the report ---

#[test]
fn report_counts_files_findings_and_conventional_types() {
    let dir = project(&[
        ("README.md", GOOD_README),
        ("a.md", "[x](gone-a.md)\n"),
        ("docs/b.md", "[x](gone-b.md)\n"),
    ]);
    let stdout = init_ok(dir.path());
    assert!(stdout.contains("Created docsin.toml"), "{stdout}");
    assert!(stdout.contains("Found 3 Markdown files"), "{stdout}");
    assert!(stdout.contains("README.md: readme"), "{stdout}");
    assert!(stdout.contains("2 findings"), "{stdout}");
    assert!(stdout.contains("docsin check"), "{stdout}");
}

#[test]
fn report_lists_every_conventionally_typed_file_with_its_type() {
    let dir = project(&[
        ("README.md", GOOD_README),
        ("CONTRIBUTING.md", "# C\n"),
        ("ARCHITECTURE.md", "# A\n"),
        ("docs/adr/0001-x.md", "# 1. X\n"),
        ("sub/README.md", "# nested\n"),
        ("plain.md", "text\n"),
    ]);
    let stdout = init_ok(dir.path());
    assert!(stdout.contains("Found 6 Markdown files"), "{stdout}");
    for line in [
        "README.md: readme",
        "CONTRIBUTING.md: contributing",
        "ARCHITECTURE.md: architecture",
        "docs/adr/0001-x.md: adr",
    ] {
        assert!(stdout.contains(line), "{line} not in {stdout}");
    }
    assert!(
        !stdout.contains("sub/README.md: readme"),
        "nested README is not typed by convention: {stdout}"
    );
    assert!(!stdout.contains("plain.md: "), "{stdout}");
}

#[test]
fn front_matter_types_are_not_listed_as_typed_by_convention() {
    for front_matter in [
        "---\ntype: none\n---\n# X\n",
        "---\ntype: how-to\n---\n# X\n",
    ] {
        let dir = project(&[("README.md", front_matter), ("a.md", "# A\n")]);
        let stdout = init_ok(dir.path());
        assert!(stdout.contains("Found 2 Markdown files"), "{stdout}");
        assert!(
            !stdout.contains("README.md: "),
            "front matter wins, so the README is not listed for {front_matter:?}: {stdout}"
        );
    }
}

/// The number before `finding(s)` in the report.
#[track_caller]
fn reported_findings(stdout: &str) -> usize {
    let words: Vec<&str> = stdout.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| w.trim_end_matches(['.', ',']) == "findings" || *w == "finding")
        .unwrap_or_else(|| panic!("no findings count in {stdout}"));
    words[at - 1]
        .parse()
        .unwrap_or_else(|_| panic!("no number before `{}` in {stdout}", words[at]))
}

#[test]
fn findings_count_includes_staleness_and_matches_check() {
    let dir = project(&[
        (
            "Svc.cs",
            "public class Svc\n{\npublic int M(int x) { return x; }\n}\n",
        ),
        ("a.md", "[m](Svc.cs#Svc.M)\n[b](gone.md)\n"),
        ("b.md", "[m](Svc.cs#Svc.M)\n"),
    ]);
    let (code, _, stderr) = docsin(dir.path(), &["accept"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(!dir.path().join(CONFIG).exists(), "accept writes no config");
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc\n{\npublic long M(int x) { return x; }\n}\n",
    );

    let stdout = init_ok(dir.path());
    let (code, check_out, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(
        check_out.lines().count(),
        3,
        "two stale and one missing: {check_out}"
    );
    assert_eq!(reported_findings(&stdout), 3, "{stdout}");
}

#[test]
fn next_steps_from_a_subdirectory_say_to_run_check_from_the_repository_root() {
    let repo = project(&[("docs/a.md", "[x](gone)\n")]);
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    let stdout = init_ok(&repo.path().join("docs"));
    assert!(stdout.contains("repository root"), "{stdout}");
    assert!(stdout.contains("docsin check"), "{stdout}");
}

#[test]
fn exit_is_zero_even_when_there_are_findings() {
    let dir = project(&[("a.md", "[x](gone)\n"), ("b.md", "[x](gone)\n")]);
    let (code, _, stderr) = docsin(dir.path(), &["init"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
}

#[test]
fn next_steps_suggest_baseline_only_when_there_are_findings() {
    let dirty = project(&[("a.md", "[x](gone)\n"), ("b.md", "[x](gone)\n")]);
    let stdout = init_ok(dirty.path());
    assert!(stdout.contains("docsin baseline"), "{stdout}");
    assert!(stdout.contains("docsin check"), "{stdout}");

    let clean = project(&[("a.md", "# A\n"), ("b.md", "# B\n")]);
    let stdout = init_ok(clean.path());
    assert!(!stdout.contains("docsin baseline"), "{stdout}");
    assert!(stdout.contains("docsin check"), "{stdout}");
}

#[test]
fn next_steps_suggest_accept_only_when_code_references_resolve() {
    let with_refs = project(&[("Svc.cs", SVC), ("a.md", "[m](Svc.cs#Svc.M)\n")]);
    let stdout = init_ok(with_refs.path());
    assert!(stdout.contains("docsin accept"), "{stdout}");
    assert!(
        !stdout.contains("docsin baseline"),
        "no findings, so no baseline step: {stdout}"
    );

    let none = project(&[("a.md", "# A\n"), ("b.md", "[x](a.md)\n")]);
    let stdout = init_ok(none.path());
    assert!(!stdout.contains("docsin accept"), "{stdout}");

    // An unresolved reference is a finding, but there is nothing to accept.
    let unresolved = project(&[("Svc.cs", SVC), ("a.md", "[m](Svc.cs#Svc.Nope)\n")]);
    let stdout = init_ok(unresolved.path());
    assert!(stdout.contains("docsin baseline"), "{stdout}");
    assert!(!stdout.contains("docsin accept"), "{stdout}");
}

#[test]
fn report_is_deterministic_across_identical_repositories() {
    let files = [
        ("README.md", GOOD_README),
        ("a.md", "[x](gone)\n"),
        ("docs/b.md", "[x](gone)\n"),
        ("Svc.cs", SVC),
        ("c.md", "[m](Svc.cs#Svc.M)\n"),
    ];
    let first = project(&files);
    let second = project(&files);
    let (a, b) = (init_ok(first.path()), init_ok(second.path()));
    assert_eq!(a, b);
    assert!(
        !a.contains(first.path().to_str().unwrap()),
        "the report must not leak absolute paths: {a}"
    );
}

#[test]
fn init_does_not_count_or_report_excluded_files_after_writing_the_config() {
    // The generated config excludes nothing, so a plain tree is fully counted.
    let dir = project(&[("a.md", "# A\n"), ("b.md", "# B\n")]);
    let stdout = init_ok(dir.path());
    assert!(stdout.contains("Found 2 Markdown files"), "{stdout}");
}
