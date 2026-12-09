//! `docsin status`: a read-only summary of the repository's documentation.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;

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

/// Every file under `root` with its content, for "nothing was written".
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[track_caller]
fn setup_ok(cwd: &Path, args: &[&str]) {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(0), "{args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "{args:?} prints nothing");
}

/// Runs `status` expecting exit 0 and returns stdout.
#[track_caller]
fn status(cwd: &Path, args: &[&str]) -> String {
    let mut full = vec!["status"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    assert_eq!(code, Some(0), "{full:?}, stderr: {stderr}");
    assert!(stderr.trim().is_empty(), "unexpected stderr: {stderr}");
    stdout
}

#[track_caller]
fn status_json(cwd: &Path, args: &[&str]) -> Value {
    let mut full = vec!["--format", "json"];
    full.extend_from_slice(args);
    let stdout = status(cwd, &full);
    serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON ({e}): {stdout}"))
}

/// The one output line that starts with `prefix`.
#[track_caller]
fn line<'a>(stdout: &'a str, prefix: &str) -> &'a str {
    let matches: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(prefix))
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "expected one `{prefix}` line in:\n{stdout}"
    );
    matches[0]
}

const SVC: &str = "public class Svc { public void M() {} public void N() {} public void Z() {} }\n";

fn broken_doc() -> &'static str {
    "[x](gone)\n"
}

// --- counts ---

#[test]
fn an_empty_directory_reports_zeros() {
    let dir = tempfile::tempdir().unwrap();
    let out = status(dir.path(), &[]);
    assert_eq!(line(&out, "Markdown files:"), "Markdown files: 0");
    assert_eq!(
        line(&out, "Typed docs:"),
        "Typed docs: 0 (front matter 0, [types] 0, convention 0)"
    );
    assert_eq!(line(&out, "Findings:"), "Findings: 0");
    assert_eq!(line(&out, "Baseline:"), "Baseline: none");
    assert_eq!(line(&out, "Code references:"), "Code references: 0");
}

#[test]
fn a_baseline_with_one_entry_is_singular() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", broken_doc());
    setup_ok(dir.path(), &["baseline"]);
    let out = status(dir.path(), &[]);
    assert_eq!(line(&out, "Baseline:"), "Baseline: 1 entry");
}

/// One typed doc of each origin, and one untyped file.
fn typed_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "docsin.toml",
        "[types]\n\"mapped.md\" = \"reference\"\n",
    );
    write(
        dir.path(),
        "fm.md",
        "---\ntype: how-to\n---\n# How to x\n\n## Steps\n\n1. a\n",
    );
    write(dir.path(), "mapped.md", "# R\n\ntext\n");
    write(
        dir.path(),
        "README.md",
        "# X\n\ntext\n\n## Installation\n\n## Usage\n\n```sh\nx\n```\n",
    );
    write(dir.path(), "plain.md", "# Plain\n");
    dir
}

#[test]
fn typed_docs_are_counted_by_how_they_got_their_type() {
    let dir = typed_project();
    let out = status(dir.path(), &[]);
    assert_eq!(line(&out, "Markdown files:"), "Markdown files: 4");
    assert_eq!(
        line(&out, "Typed docs:"),
        "Typed docs: 3 (front matter 1, [types] 1, convention 1)"
    );
    assert_eq!(line(&out, "Findings:"), "Findings: 0");
}

#[test]
fn conventions_false_removes_the_convention_count() {
    let dir = typed_project();
    write(
        dir.path(),
        "docsin.toml",
        "conventions = false\n\n[types]\n\"mapped.md\" = \"reference\"\n",
    );
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Typed docs:"),
        "Typed docs: 2 (front matter 1, [types] 1, convention 0)"
    );
}

#[test]
fn paths_and_excludes_scope_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", broken_doc());
    write(dir.path(), "docs/b.md", broken_doc());
    write(dir.path(), "docs/skip.md", broken_doc());
    let out = status(dir.path(), &["docs", "--exclude", "skip.md"]);
    assert_eq!(line(&out, "Markdown files:"), "Markdown files: 1");
    assert_eq!(line(&out, "Findings:"), "Findings: 1 (missing-target 1)");
    let out = status(dir.path(), &[]);
    assert_eq!(line(&out, "Markdown files:"), "Markdown files: 3");
}

// --- findings and baseline ---

fn findings_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# Top\n\n[x](gone)\n[y](#nope)\n");
    write(dir.path(), "b.md", broken_doc());
    dir
}

#[test]
fn findings_are_grouped_by_rule_sorted_by_name() {
    let dir = findings_project();
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Findings:"),
        "Findings: 3 (missing-anchor 1, missing-target 2)"
    );
    assert_eq!(line(&out, "Baseline:"), "Baseline: none");
}

#[test]
fn baseline_matches_are_reported_as_suppressed_not_as_findings() {
    let dir = findings_project();
    setup_ok(dir.path(), &["baseline"]);
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Findings:"),
        "Findings: 0; 3 suppressed by baseline"
    );
    assert_eq!(line(&out, "Baseline:"), "Baseline: 3 entries");

    write(dir.path(), "c.md", "[z](gone)\n");
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Findings:"),
        "Findings: 1 (missing-target 1); 3 suppressed by baseline"
    );
}

#[test]
fn baseline_entries_that_match_nothing_still_count_as_entries() {
    let dir = findings_project();
    setup_ok(dir.path(), &["baseline"]);
    write(dir.path(), "a.md", "# Top\n");
    fs::remove_file(dir.path().join("b.md")).unwrap();
    let out = status(dir.path(), &[]);
    assert_eq!(line(&out, "Findings:"), "Findings: 0");
    assert_eq!(line(&out, "Baseline:"), "Baseline: 3 entries");
}

// --- code references ---

fn code_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", SVC);
    write(
        dir.path(),
        "a.md",
        "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n[nope](Svc.cs#Svc.Nope)\n",
    );
    dir
}

#[test]
fn without_a_lock_references_are_counted_but_not_tracked() {
    let dir = code_project();
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Code references:"),
        "Code references: 2 (not tracked; run docsin accept to start)",
        "the unresolved reference is a finding, not a reference"
    );
    assert_eq!(line(&out, "Findings:"), "Findings: 1 (missing-symbol 1)");
}

#[test]
fn with_a_lock_references_are_locked_stale_or_unlocked() {
    let dir = code_project();
    write(dir.path(), "a.md", "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n");
    setup_ok(dir.path(), &["accept"]);
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Code references:"),
        "Code references: 2 locked, 0 stale, 0 unlocked"
    );
    assert_eq!(line(&out, "Findings:"), "Findings: 0");

    // M's signature changes (stale); Z is linked but never accepted.
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public long M() {} public void N() {} public void Z() {} }\n",
    );
    write(
        dir.path(),
        "a.md",
        "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n[z](Svc.cs#Svc.Z)\n",
    );
    let out = status(dir.path(), &[]);
    assert_eq!(
        line(&out, "Code references:"),
        "Code references: 1 locked, 1 stale, 1 unlocked"
    );
    assert_eq!(
        line(&out, "Findings:"),
        "Findings: 2 (stale-reference 1, unlocked-reference 1)"
    );
}

// --- json ---

#[test]
fn json_has_the_documented_structure_and_key_order() {
    let dir = code_project();
    write(dir.path(), "b.md", broken_doc());
    let (code, raw, stderr) = docsin(dir.path(), &["status", "--format", "json"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let json: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["files"], 2);
    assert_eq!(json["typed"]["front_matter"], 0);
    assert_eq!(json["typed"]["mapped"], 0);
    assert_eq!(json["typed"]["convention"], 0);
    assert_eq!(json["findings"]["total"], 2);
    assert_eq!(json["findings"]["by_rule"]["missing-symbol"], 1);
    assert_eq!(json["findings"]["by_rule"]["missing-target"], 1);
    assert_eq!(json["findings"]["suppressed"], 0);
    assert_eq!(json["baseline"]["present"], false);
    assert_eq!(json["baseline"]["entries"], 0);
    assert_eq!(json["references"]["tracked"], false);
    assert_eq!(json["references"]["total"], 2);
    assert_eq!(json["references"]["locked"], 0);
    assert_eq!(json["references"]["stale"], 0);
    assert_eq!(json["references"]["unlocked"], 0);
    assert_eq!(json.as_object().unwrap().len(), 5);

    let positions: Vec<usize> = [
        "\"files\"",
        "\"typed\"",
        "\"findings\"",
        "\"baseline\"",
        "\"references\"",
    ]
    .iter()
    .map(|key| {
        raw.find(key)
            .unwrap_or_else(|| panic!("{key} missing: {raw}"))
    })
    .collect();
    assert!(
        positions.windows(2).all(|w| w[0] < w[1]),
        "key order: {raw}"
    );
    let sub = |outer: &str, keys: &[&str]| {
        let start = raw.find(outer).unwrap();
        let found: Vec<usize> = keys
            .iter()
            .map(|k| start + raw[start..].find(k).unwrap_or_else(|| panic!("{k}: {raw}")))
            .collect();
        assert!(
            found.windows(2).all(|w| w[0] < w[1]),
            "{outer} key order: {raw}"
        );
    };
    sub(
        "\"typed\"",
        &["\"front_matter\"", "\"mapped\"", "\"convention\""],
    );
    sub(
        "\"findings\"",
        &["\"total\"", "\"by_rule\"", "\"suppressed\""],
    );
    sub("\"by_rule\"", &["\"missing-symbol\"", "\"missing-target\""]);
    sub("\"baseline\"", &["\"present\"", "\"entries\""]);
    sub(
        "\"references\"",
        &[
            "\"tracked\"",
            "\"total\"",
            "\"locked\"",
            "\"stale\"",
            "\"unlocked\"",
        ],
    );
}

#[test]
fn json_reflects_baseline_and_lock() {
    let dir = code_project();
    write(
        dir.path(),
        "a.md",
        "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n[x](gone)\n",
    );
    setup_ok(dir.path(), &["accept"]);
    setup_ok(dir.path(), &["baseline"]);
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public long M() {} public void N() {} public void Z() {} }\n",
    );
    let json = status_json(dir.path(), &[]);
    assert_eq!(json["baseline"]["present"], true);
    assert_eq!(json["baseline"]["entries"], 1);
    assert_eq!(json["findings"]["total"], 1);
    assert_eq!(json["findings"]["by_rule"]["stale-reference"], 1);
    assert_eq!(json["findings"]["suppressed"], 1);
    assert_eq!(json["references"]["tracked"], true);
    assert_eq!(json["references"]["total"], 2);
    assert_eq!(json["references"]["locked"], 1);
    assert_eq!(json["references"]["stale"], 1);
    assert_eq!(json["references"]["unlocked"], 0);
}

#[test]
fn json_for_an_empty_directory_has_empty_by_rule() {
    let dir = tempfile::tempdir().unwrap();
    let json = status_json(dir.path(), &[]);
    assert_eq!(json["files"], 0);
    assert_eq!(json["findings"]["total"], 0);
    assert_eq!(json["findings"]["by_rule"], serde_json::json!({}));
    assert_eq!(json["references"]["total"], 0);
}

// --- exit codes, purity ---

#[test]
fn findings_do_not_change_the_exit_code() {
    let dir = findings_project();
    let (code, _, stderr) = docsin(dir.path(), &["status"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let (code, _, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "check still fails: {stderr}");
}

#[test]
fn tool_errors_exit_2_with_empty_stdout() {
    let cases = [
        ("docsin.toml", "exclude = [\n"),
        ("docsin.toml", "exlude = []\n"),
        ("docsin.baseline.json", "{not json"),
        ("docsin.lock", "{not json"),
    ];
    for (file, content) in cases {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", broken_doc());
        write(dir.path(), file, content);
        let (code, stdout, stderr) = docsin(dir.path(), &["status"]);
        assert_eq!(code, Some(2), "{file}: {content:?}, stderr: {stderr}");
        assert_eq!(stdout, "", "stdout must be empty on exit 2");
        assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    }
    let dir = tempfile::tempdir().unwrap();
    let (code, stdout, _) = docsin(dir.path(), &["status", "missing.md"]);
    assert_eq!((code, stdout.as_str()), (Some(2), ""));
}

#[test]
fn status_is_deterministic_and_writes_nothing() {
    let dir = code_project();
    write(dir.path(), "b.md", "# T\n\n[x](gone)\n");
    setup_ok(dir.path(), &["accept"]);
    setup_ok(dir.path(), &["baseline"]);
    let before = snapshot(dir.path());
    let first = status(dir.path(), &[]);
    let second = status(dir.path(), &[]);
    assert_eq!(first, second);
    let json_a = status(dir.path(), &["--format", "json"]);
    let json_b = status(dir.path(), &["--format", "json"]);
    assert_eq!(json_a, json_b);
    assert_eq!(snapshot(dir.path()), before, "status must not write files");
}

#[test]
fn status_never_creates_a_lock_or_baseline() {
    let dir = code_project();
    let before = snapshot(dir.path());
    status(dir.path(), &[]);
    status(dir.path(), &["--format", "json"]);
    assert_eq!(snapshot(dir.path()), before);
}
