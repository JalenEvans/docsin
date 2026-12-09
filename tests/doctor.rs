//! `docsin doctor`: diagnoses the repository's docsin setup.

use std::fs;
use std::path::Path;
use std::process::Command as Git;

use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;

const IDS: [&str; 8] = [
    "git",
    "repository",
    "history",
    "config",
    "templates",
    "baseline",
    "lock",
    "rumdl",
];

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

/// Runs git with no global config; `None` if git is unavailable or fails.
fn try_git(cwd: &Path, args: &[&str]) -> Option<()> {
    let status = Git::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .ok()?;
    status.status.success().then_some(())
}

#[track_caller]
fn git(cwd: &Path, args: &[&str]) {
    try_git(cwd, args).unwrap_or_else(|| panic!("git {args:?} failed"));
}

/// A git repository with one commit; `None` (with a notice) without git.
fn repo() -> Option<TempDir> {
    let dir = tempfile::tempdir().unwrap();
    if try_git(dir.path(), &["init", "--quiet"]).is_none() {
        eprintln!("skipped: git is not available");
        return None;
    }
    write(dir.path(), "a.md", "# A\n");
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "--quiet", "-m", "one"]);
    Some(dir)
}

#[derive(Debug)]
struct Check {
    id: String,
    status: String,
    message: String,
}

/// Parses human output: `<status> <id>: <message>` per line.
#[track_caller]
fn parse_human(stdout: &str) -> Vec<Check> {
    stdout
        .lines()
        .map(|line| {
            let (status, rest) = line
                .split_once(char::is_whitespace)
                .unwrap_or_else(|| panic!("bad line {line:?}"));
            let (id, message) = rest
                .trim_start()
                .split_once(':')
                .unwrap_or_else(|| panic!("bad line {line:?}"));
            Check {
                id: id.to_owned(),
                status: status.to_owned(),
                message: message.trim().to_owned(),
            }
        })
        .collect()
}

/// Runs `doctor`, asserting the exit code matches the worst status, and the
/// fixed order of ids. Never exit 2.
#[track_caller]
fn doctor(cwd: &Path) -> Vec<Check> {
    let (code, stdout, stderr) = docsin(cwd, &["doctor"]);
    let checks = parse_human(&stdout);
    let ids: Vec<&str> = checks.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, IDS, "stdout:\n{stdout}\nstderr: {stderr}");
    let has_error = checks.iter().any(|c| c.status == "error");
    assert_eq!(
        code,
        Some(i32::from(has_error)),
        "exit must be 1 iff a check errors; stdout:\n{stdout}\nstderr: {stderr}"
    );
    for check in &checks {
        assert!(
            ["ok", "warn", "error"].contains(&check.status.as_str()),
            "{check:?}"
        );
        assert!(!check.message.is_empty(), "{check:?}");
    }
    checks
}

fn get<'a>(checks: &'a [Check], id: &str) -> &'a Check {
    checks.iter().find(|c| c.id == id).unwrap()
}

#[track_caller]
fn assert_status(checks: &[Check], id: &str, status: &str) -> String {
    let check = get(checks, id);
    assert_eq!(check.status, status, "{id}: {check:?}");
    check.message.clone()
}

// --- a healthy repository ---

fn healthy() -> Option<TempDir> {
    let dir = repo()?;
    write(dir.path(), "docsin.toml", "exclude = [\"drafts/\"]\n");
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# Memo\n",
    );
    write(
        dir.path(),
        ".rumdl.toml",
        "[global]\ndisable = [\"MD013\"]\n",
    );
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public void M() {} }\n",
    );
    write(dir.path(), "guide.md", "[m](Svc.cs#Svc.M)\n[x](gone)\n");
    let (code, _, stderr) = docsin(dir.path(), &["accept"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let (code, _, stderr) = docsin(dir.path(), &["baseline"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    Some(dir)
}

#[test]
fn a_healthy_repository_is_all_ok_with_exit_0() {
    let Some(dir) = healthy() else { return };
    let checks = doctor(dir.path());
    for check in &checks {
        assert_eq!(check.status, "ok", "{check:?}");
    }
    assert!(get(&checks, "config").message.contains("docsin.toml"));
    assert!(
        get(&checks, "baseline")
            .message
            .contains("docsin.baseline.json")
    );
    assert!(get(&checks, "lock").message.contains("docsin.lock"));
    assert!(get(&checks, "rumdl").message.contains(".rumdl.toml"));
}

#[test]
fn human_lines_start_with_the_status_and_id() {
    let Some(dir) = healthy() else { return };
    let (code, stdout, _) = docsin(dir.path(), &["doctor"]);
    assert_eq!(code, Some(0));
    assert_eq!(stdout.lines().count(), 8, "{stdout}");
    for (line, id) in stdout.lines().zip(IDS) {
        assert!(line.starts_with("ok "), "{line}");
        assert!(line.contains(&format!(" {id}: ")), "{line}");
    }
}

#[test]
fn a_repository_with_no_optional_files_is_all_ok_and_says_none() {
    let Some(dir) = repo() else { return };
    let checks = doctor(dir.path());
    for check in &checks {
        assert_eq!(check.status, "ok", "{check:?}");
    }
    for id in ["config", "templates", "baseline", "lock", "rumdl"] {
        let message = get(&checks, id).message.to_lowercase();
        assert!(
            message.contains("none") || id == "templates",
            "{id}: {message}"
        );
    }
}

// --- git, repository, history ---

#[test]
fn git_is_ok_when_it_is_on_the_path() {
    let Some(dir) = repo() else { return };
    let checks = doctor(dir.path());
    assert_status(&checks, "git", "ok");
}

#[test]
fn outside_a_repository_warns_and_still_exits_0() {
    if Git::new("git").arg("--version").output().is_err() {
        eprintln!("skipped: git is not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# A\n");
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "repository", "warn");
    assert!(message.contains("--changed"), "{message}");
    assert_status(&checks, "history", "ok");
    assert_status(&checks, "config", "ok");
}

#[test]
fn a_subdirectory_of_a_repository_is_ok() {
    let Some(dir) = repo() else { return };
    write(dir.path(), "docs/b.md", "# B\n");
    let checks = doctor(&dir.path().join("docs"));
    assert_status(&checks, "repository", "ok");
}

#[test]
fn a_shallow_clone_warns_about_history() {
    let Some(origin) = repo() else { return };
    write(origin.path(), "b.md", "# B\n");
    git(origin.path(), &["add", "-A"]);
    git(origin.path(), &["commit", "--quiet", "-m", "two"]);
    let parent = tempfile::tempdir().unwrap();
    let url = format!("file://{}", origin.path().display());
    if try_git(
        parent.path(),
        &["clone", "--quiet", "--depth", "1", &url, "shallow"],
    )
    .is_none()
    {
        eprintln!("skipped: shallow clone failed");
        return;
    }
    let checks = doctor(&parent.path().join("shallow"));
    let message = assert_status(&checks, "history", "warn");
    assert!(message.to_lowercase().contains("shallow"), "{message}");
    assert_status(&checks, "repository", "ok");
    let full = doctor(origin.path());
    assert_status(&full, "history", "ok");
}

// --- config ---

#[test]
fn a_valid_config_is_ok_and_names_the_file() {
    let Some(dir) = repo() else { return };
    write(
        dir.path(),
        "docsin.toml",
        "[types]\n\"docs/*.md\" = \"how-to\"\n",
    );
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "config", "ok");
    assert!(message.contains("docsin.toml"), "{message}");
}

#[test]
fn an_invalid_config_is_an_error_with_exit_1() {
    let bad = [
        "exclude = [\n",
        "exlude = []\n",
        "[types]\n\"a.md\" = 1\n",
        "[types]\n\"docs/[*.md\" = \"how-to\"\n",
    ];
    for config in bad {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", "# A\n");
        write(dir.path(), "docsin.toml", config);
        let checks = doctor(dir.path());
        let message = assert_status(&checks, "config", "error");
        assert!(message.contains("docsin.toml"), "{config:?}: {message}");
        // One broken file does not hide the other diagnoses.
        assert_status(&checks, "baseline", "ok");
        assert_status(&checks, "lock", "ok");
    }
}

#[test]
fn an_invalid_strict_setting_is_a_config_error() {
    for (config, named) in [
        ("strict = \"readme\"\n", "strict"),
        ("strict = [1]\n", "strict"),
        ("strict = [\"nonexistent\"]\n", "nonexistent"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", "# A\n");
        write(dir.path(), "docsin.toml", config);
        let checks = doctor(dir.path());
        let message = assert_status(&checks, "config", "error");
        assert!(message.contains(named), "{config:?}: {message}");
    }
}

#[test]
fn a_valid_strict_setting_is_ok() {
    for config in ["strict = true\n", "strict = [\"readme\", \"adr\"]\n"] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", "# A\n");
        write(dir.path(), "docsin.toml", config);
        let checks = doctor(dir.path());
        assert_status(&checks, "config", "ok");
    }
}

// --- templates ---

#[test]
fn a_valid_project_template_is_ok() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# Memo\n\n## Notes <!-- requires: paragraph -->\n",
    );
    let checks = doctor(dir.path());
    assert_status(&checks, "templates", "ok");
}

#[test]
fn invalid_project_templates_are_errors() {
    let bad = [
        "# No front matter\n",
        "---\ntitle: x\n---\n# No type\n",
        "---\ntype: broken\n---\n# T\n\n## S <!-- requires: diagram -->\n",
    ];
    for template in bad {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".docsin/templates/broken.md", template);
        let checks = doctor(dir.path());
        let message = assert_status(&checks, "templates", "error");
        assert!(message.contains("broken.md"), "{template:?}: {message}");
        assert_status(&checks, "config", "ok");
    }
}

// --- baseline ---

#[test]
fn a_valid_baseline_is_ok_and_a_malformed_one_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "[x](gone)\n");
    let (code, _, stderr) = docsin(dir.path(), &["baseline"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let checks = doctor(dir.path());
    assert_status(&checks, "baseline", "ok");

    for content in ["{not json", r#"{"version":2,"findings":[]}"#, "[]"] {
        write(dir.path(), "docsin.baseline.json", content);
        let checks = doctor(dir.path());
        let message = assert_status(&checks, "baseline", "error");
        assert!(
            message.contains("docsin.baseline.json"),
            "{content:?}: {message}"
        );
    }
}

// --- lock ---

fn locked_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public void M() {} }\n",
    );
    write(dir.path(), "a.md", "[m](Svc.cs#Svc.M)\n");
    write(dir.path(), "b.md", "[m](Svc.cs#Svc.M)\n");
    let (code, _, stderr) = docsin(dir.path(), &["accept"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    dir
}

#[test]
fn a_valid_lock_is_ok() {
    let dir = locked_project();
    let checks = doctor(dir.path());
    assert_status(&checks, "lock", "ok");
}

#[test]
fn a_malformed_lock_is_an_error() {
    for content in ["{not json", r#"{"version":9,"references":[]}"#, "[]"] {
        let dir = locked_project();
        write(dir.path(), "docsin.lock", content);
        let checks = doctor(dir.path());
        let message = assert_status(&checks, "lock", "error");
        assert!(message.contains("docsin.lock"), "{content:?}: {message}");
    }
}

#[test]
fn a_lock_with_entries_for_deleted_docs_warns_and_exits_0() {
    let dir = locked_project();
    fs::remove_file(dir.path().join("b.md")).unwrap();
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "lock", "warn");
    assert!(message.contains("docsin accept"), "{message}");
    assert!(message.contains("b.md"), "{message}");
    assert!(
        checks.iter().all(|c| c.status != "error"),
        "warnings must not fail: {checks:?}"
    );
}

// --- rumdl ---

#[test]
fn a_valid_rumdl_config_is_ok_and_an_invalid_one_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[global]\ndisable = [\"MD018\"]\n",
    );
    let checks = doctor(dir.path());
    assert_status(&checks, "rumdl", "ok");

    write(dir.path(), ".rumdl.toml", "[global\n");
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "rumdl", "error");
    assert!(message.contains(".rumdl.toml"), "{message}");
}

#[test]
fn rumdl_config_warnings_are_surfaced_without_failing() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".rumdl.toml",
        "[global]\nnot_a_real_option = true\n",
    );
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "rumdl", "warn");
    assert!(message.contains("not_a_real_option"), "{message}");
}

// --- exit codes and json ---

#[test]
fn warnings_alone_exit_0_and_any_error_exits_1() {
    let dir = locked_project();
    fs::remove_file(dir.path().join("b.md")).unwrap();
    let (code, stdout, stderr) = docsin(dir.path(), &["doctor"]);
    assert_eq!(code, Some(0), "stdout:\n{stdout}\nstderr: {stderr}");
    assert!(stdout.lines().any(|l| l.starts_with("warn ")), "{stdout}");

    write(dir.path(), "docsin.toml", "exlude = []\n");
    let (code, stdout, _) = docsin(dir.path(), &["doctor"]);
    assert_eq!(code, Some(1), "{stdout}");
    assert!(stdout.lines().any(|l| l.starts_with("error ")), "{stdout}");
    assert!(stdout.lines().any(|l| l.starts_with("warn ")), "{stdout}");
}

#[test]
fn multiple_problems_are_all_reported() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", "exclude = [\n");
    write(dir.path(), "docsin.baseline.json", "{not json");
    write(dir.path(), "docsin.lock", "{not json");
    write(dir.path(), ".rumdl.toml", "[global\n");
    let checks = doctor(dir.path());
    for id in ["config", "baseline", "lock", "rumdl"] {
        assert_status(&checks, id, "error");
    }
}

#[test]
fn json_is_an_ordered_array_of_check_status_message() {
    let dir = locked_project();
    fs::remove_file(dir.path().join("b.md")).unwrap();
    write(dir.path(), "docsin.baseline.json", "{not json");
    let (code, raw, stderr) = docsin(dir.path(), &["doctor", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    let json: Value = serde_json::from_str(&raw).unwrap();
    let array = json.as_array().expect("a JSON array");
    let ids: Vec<&str> = array.iter().map(|c| c["check"].as_str().unwrap()).collect();
    assert_eq!(ids, IDS);
    for entry in array {
        assert_eq!(entry.as_object().unwrap().len(), 3, "{entry}");
        assert!(["ok", "warn", "error"].contains(&entry["status"].as_str().unwrap()));
        assert!(!entry["message"].as_str().unwrap().is_empty());
    }
    let by_id = |id: &str| array.iter().find(|c| c["check"] == id).unwrap();
    assert_eq!(by_id("baseline")["status"], "error");
    assert_eq!(by_id("lock")["status"], "warn");
    assert_eq!(by_id("config")["status"], "ok");
    let first = &raw[raw.find('{').unwrap()..];
    let (check, status, message) = (
        first.find("\"check\"").unwrap(),
        first.find("\"status\"").unwrap(),
        first.find("\"message\"").unwrap(),
    );
    assert!(check < status && status < message, "key order: {raw}");
}

#[test]
fn doctor_is_deterministic_and_writes_nothing() {
    let dir = locked_project();
    let before: Vec<_> = {
        let mut names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let lock = fs::read(dir.path().join("docsin.lock")).unwrap();
    let (_, first, _) = docsin(dir.path(), &["doctor"]);
    let (_, second, _) = docsin(dir.path(), &["doctor"]);
    assert_eq!(first, second);
    let mut after: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    after.sort();
    assert_eq!(before, after);
    assert_eq!(fs::read(dir.path().join("docsin.lock")).unwrap(), lock);
}

// --- output hygiene ---

#[test]
fn diagnostics_never_leak_absolute_paths() {
    let cases: [(&str, &str, &str); 4] = [
        ("docsin.toml", "exclude = [\n", "docsin.toml"),
        ("docsin.baseline.json", "{not json", "docsin.baseline.json"),
        ("docsin.lock", "{not json", "docsin.lock"),
        (
            ".docsin/templates/broken.md",
            "# No front matter\n",
            "broken.md",
        ),
    ];
    for (file, content, named) in cases {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", "# A\n");
        write(dir.path(), file, content);
        let raw = dir.path().to_string_lossy().into_owned();
        let canonical = fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for args in [&["doctor"][..], &["doctor", "--format", "json"][..]] {
            let (code, stdout, stderr) = docsin(dir.path(), args);
            assert_eq!(code, Some(1), "{file} {args:?}, stderr: {stderr}");
            assert!(
                stdout.contains(named),
                "{file} {args:?} must name it:\n{stdout}"
            );
            for path in [&raw, &canonical] {
                assert!(
                    !stdout.contains(path.as_str()),
                    "{file} {args:?} leaks `{path}`:\n{stdout}"
                );
            }
        }
    }
}

#[test]
fn many_problems_at_once_still_leak_no_absolute_paths() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", "exlude = []\n");
    write(dir.path(), "docsin.baseline.json", "[]");
    write(dir.path(), "docsin.lock", "[]");
    write(
        dir.path(),
        ".docsin/templates/broken.md",
        "no front matter\n",
    );
    let canonical = fs::canonicalize(dir.path()).unwrap();
    let (_, stdout, _) = docsin(dir.path(), &["doctor"]);
    for path in [dir.path(), canonical.as_path()] {
        assert!(
            !stdout.contains(&*path.to_string_lossy()),
            "leaks {path:?}:\n{stdout}"
        );
    }
}

// --- message shape ---

#[test]
fn a_lock_with_many_missing_docs_stays_one_short_line() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public void M() {} }\n",
    );
    for i in 1..=12 {
        write(dir.path(), &format!("doc{i:02}.md"), "[m](Svc.cs#Svc.M)\n");
    }
    let (code, _, stderr) = docsin(dir.path(), &["accept"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    for i in 1..=12 {
        fs::remove_file(dir.path().join(format!("doc{i:02}.md"))).unwrap();
    }
    let (code, stdout, stderr) = docsin(dir.path(), &["doctor"]);
    assert_eq!(code, Some(0), "warnings must not fail; stderr: {stderr}");
    let checks = parse_human(&stdout);
    let message = assert_status(&checks, "lock", "warn");
    assert!(message.contains("12"), "{message}");
    assert!(message.contains("docsin accept"), "{message}");
    let named = (1..=12)
        .filter(|i| message.contains(&format!("doc{i:02}.md")))
        .count();
    assert!(named <= 3, "{named} names listed in: {message}");
    assert_eq!(stdout.lines().count(), 8, "one line per check:\n{stdout}");
}

#[test]
fn exactly_one_project_template_is_counted_in_the_singular() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# Memo\n",
    );
    let checks = doctor(dir.path());
    let message = assert_status(&checks, "templates", "ok");
    assert!(message.contains("1 project template"), "{message}");
    assert!(!message.contains("1 project templates"), "{message}");
    assert!(!message.contains("template(s)"), "{message}");
    assert!(!message.contains("templates(s)"), "{message}");
}

#[test]
fn only_whole_boundary_paths_are_rewritten() {
    // A hand-edited lock can name a doc by an absolute path that merely
    // starts with the boundary (`<boundary>-old/...`); doctor lists it as
    // missing and must print it verbatim, not mangled by prefix replacement.
    let dir = tempfile::tempdir().unwrap();
    let boundary = fs::canonicalize(dir.path()).unwrap();
    let sibling = format!("{}-old/a.md", boundary.display());
    let hash = "0".repeat(64);
    write(
        dir.path(),
        "docsin.lock",
        &format!(
            "{{\"version\":1,\"references\":[{{\"doc\":{},\"target\":\"Svc.cs\",\"symbol\":\"Svc.M\",\"mode\":\"signature\",\"fingerprint\":\"{hash}\"}}]}}\n",
            serde_json::to_string(&sibling).unwrap()
        ),
    );
    for args in [&["doctor"][..], &["doctor", "--format", "json"][..]] {
        let (code, stdout, stderr) = docsin(dir.path(), args);
        assert_eq!(code, Some(0), "{args:?}, stderr: {stderr}");
        let escaped = serde_json::to_string(&sibling).unwrap();
        let escaped = escaped.trim_matches('"');
        assert!(
            stdout.contains(&sibling) || stdout.contains(escaped),
            "the sibling path must stay intact in {args:?}:\n{stdout}"
        );
    }
}
