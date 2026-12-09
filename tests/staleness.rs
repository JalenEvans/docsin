//! Staleness checking of C# code references via `docsin.lock`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;
use tempfile::TempDir;

const LOCK: &str = "docsin.lock";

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

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

#[track_caller]
fn accept_ok(cwd: &Path, args: &[&str]) {
    let mut full = vec!["accept"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    assert_eq!(code, Some(0), "accept {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "accept prints nothing");
}

#[track_caller]
fn assert_check(cwd: &Path, expected: &[String]) {
    let (code, stdout, stderr) = docsin(cwd, &["check"]);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "stderr: {stderr}");
    assert_eq!(
        code,
        Some(i32::from(!expected.is_empty())),
        "stderr: {stderr}"
    );
}

#[track_caller]
fn assert_tool_error(cwd: &Path, args: &[&str]) {
    let (code, stdout, stderr) = docsin(cwd, args);
    assert_eq!(code, Some(2), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

fn stale(path: &str, line: usize, symbol: &str, target: &str) -> String {
    format!(
        "{path}:{line}:1: stale-reference `{symbol}` in `{target}` changed since it was accepted; review `{path}` against it, then run `docsin accept {path}`"
    )
}

fn unlocked(path: &str, line: usize, symbol: &str, target: &str) -> String {
    format!(
        "{path}:{line}:1: unlocked-reference `{symbol}` in `{target}` is not in docsin.lock; review `{path}`, then run `docsin accept {path}`"
    )
}

/// A dir with `Svc.cs` and an `a.md` holding one link per line.
fn project(cs: &str, links: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", cs);
    let doc: String = links.iter().map(|l| format!("[l](Svc.cs#{l})\n")).collect();
    write(dir.path(), "a.md", &doc);
    dir
}

fn class_with(members: &str) -> String {
    format!("public class Svc\n{{\n{members}\n}}\n")
}

const METHOD: &str = "public int M(int x, string y) { return x; }";

/// Accepts `old`, swaps in `new`, and checks whether `fragment` goes stale.
#[track_caller]
fn assert_staleness(label: &str, fragment: &str, old: &str, new: &str, is_stale: bool) {
    let dir = project(old, &[fragment]);
    accept_ok(dir.path(), &[]);
    assert_check(dir.path(), &[]);
    write(dir.path(), "Svc.cs", new);
    let symbol = fragment.trim_end_matches("?body");
    let expected = if is_stale {
        vec![stale("a.md", 1, symbol, "Svc.cs")]
    } else {
        vec![]
    };
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(
        stdout, want,
        "case {label:?} (stale: {is_stale}), stderr: {stderr}"
    );
    assert_eq!(code, Some(i32::from(is_stale)), "case {label:?}");
}

// --- opt-in ---

#[test]
fn without_a_lock_file_there_are_no_staleness_checks() {
    let dir = project(&class_with(METHOD), &["Svc.M", "Svc.M?body", "Svc"]);
    assert_check(dir.path(), &[]);
    assert!(
        !dir.path().join(LOCK).exists(),
        "check never writes the lock"
    );
}

// --- accept ---

#[test]
fn accept_then_check_is_clean() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &[]);
    assert_check(dir.path(), &[]);
}

#[test]
fn lock_file_has_the_documented_structure() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(
        dir.path(),
        "a.md",
        "[1](Svc.cs#Svc.M)\n[2](Svc.cs#Svc.M?body)\n[3](Svc.cs#Svc.M)\n[4](Svc.cs#Svc.Nope)\n[5](other.txt#x)\n[6](https://example.com)\n",
    );
    write(dir.path(), "docs/b.md", "[t](../Svc.cs#Svc)\n");
    accept_ok(dir.path(), &[]);
    let raw = read(dir.path(), LOCK);
    assert!(
        raw.starts_with("{\n  \"version\": 1,\n  \"references\": [\n"),
        "2-space indentation, version first: {raw}"
    );
    assert!(raw.ends_with("}\n"), "trailing newline: {raw:?}");
    let json: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["version"], 1);
    let entries = json["references"].as_array().unwrap();
    let keys: Vec<(&str, &str, &str, &str)> = entries
        .iter()
        .map(|e| {
            (
                e["doc"].as_str().unwrap(),
                e["target"].as_str().unwrap(),
                e["symbol"].as_str().unwrap(),
                e["mode"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        vec![
            ("a.md", "Svc.cs", "Svc.M", "body"),
            ("a.md", "Svc.cs", "Svc.M", "signature"),
            ("docs/b.md", "Svc.cs", "Svc", "signature"),
        ],
        "sorted, deduplicated, resolved only, `?body` stripped from symbol"
    );
    for entry in entries {
        let fingerprint = entry["fingerprint"].as_str().unwrap();
        assert_eq!(fingerprint.len(), 64, "{fingerprint}");
        assert!(
            fingerprint
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "lowercase hex: {fingerprint}"
        );
    }
    assert_ne!(
        entries[0]["fingerprint"], entries[1]["fingerprint"],
        "body and signature fingerprints cover different text"
    );
}

#[test]
fn accept_is_deterministic() {
    let dir = project(&class_with(METHOD), &["Svc.M", "Svc.M?body", "Svc"]);
    write(dir.path(), "docs/b.md", "[t](../Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    let first = read(dir.path(), LOCK);
    accept_ok(dir.path(), &[]);
    assert_eq!(read(dir.path(), LOCK), first);
}

#[test]
fn accept_with_tool_errors_exits_2_and_writes_nothing() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    assert_tool_error(dir.path(), &["accept", "missing.md"]);
    assert_tool_error(dir.path(), &["accept", "--exclude", "a/{b"]);
    assert!(!dir.path().join(LOCK).exists());
    accept_ok(dir.path(), &[]);
    let before = read(dir.path(), LOCK);
    write(
        dir.path(),
        "Svc.cs",
        &class_with("public int M(long q) { return 1; }"),
    );
    assert_tool_error(dir.path(), &["accept", "missing.md"]);
    assert_eq!(read(dir.path(), LOCK), before, "existing lock is untouched");
}

#[test]
fn accept_honors_excludes() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &["--exclude", "a.md"]);
    let json: Value = serde_json::from_str(&read(dir.path(), LOCK)).unwrap();
    assert_eq!(json["references"].as_array().unwrap().len(), 0);
}

// --- unlocked and ignored entries ---

#[test]
fn a_reference_added_after_accept_is_unlocked() {
    let dir = project(
        &class_with("public void A() {}\npublic void B() {}"),
        &["Svc.A"],
    );
    accept_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.A)\n[n](Svc.cs#Svc.B)\n");
    assert_check(dir.path(), &[unlocked("a.md", 2, "Svc.B", "Svc.cs")]);
    accept_ok(dir.path(), &[]);
    assert_check(dir.path(), &[]);
}

#[test]
fn the_same_symbol_in_another_mode_is_unlocked() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M?body)\n");
    assert_check(dir.path(), &[unlocked("a.md", 1, "Svc.M", "Svc.cs")]);
}

#[test]
fn the_same_symbol_in_another_doc_is_unlocked() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &[]);
    write(dir.path(), "b.md", "[l](Svc.cs#Svc.M)\n");
    assert_check(dir.path(), &[unlocked("b.md", 1, "Svc.M", "Svc.cs")]);
}

#[test]
fn lock_entries_without_a_reference_are_ignored_and_removed_by_accept() {
    let dir = project(
        &class_with("public void A() {}\npublic void B() {}"),
        &["Svc.A", "Svc.B"],
    );
    accept_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.A)\n");
    assert_check(dir.path(), &[]);
    accept_ok(dir.path(), &[]);
    let json: Value = serde_json::from_str(&read(dir.path(), LOCK)).unwrap();
    let symbols: Vec<&str> = json["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["symbol"].as_str().unwrap())
        .collect();
    assert_eq!(symbols, vec!["Svc.A"]);
}

#[test]
fn unresolved_references_are_not_locked_and_report_only_missing_symbol() {
    let dir = project(&class_with(METHOD), &["Svc.M", "Svc.Nope"]);
    accept_ok(dir.path(), &[]);
    let json: Value = serde_json::from_str(&read(dir.path(), LOCK)).unwrap();
    assert_eq!(json["references"].as_array().unwrap().len(), 1);
    assert_check(
        dir.path(),
        &["a.md:2:1: missing-symbol symbol `Svc.Nope` not found in `Svc.cs`".to_owned()],
    );
}

#[test]
fn moving_the_link_to_another_line_is_not_a_change() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "intro\n\ntext\n[l](Svc.cs#Svc.M)\n");
    assert_check(dir.path(), &[]);
}

// --- PATHS-scoped accept ---

#[test]
fn scoped_accept_replaces_only_the_selected_docs_entries() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n");
    write(dir.path(), "b.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(
        dir.path(),
        "Svc.cs",
        &class_with("public int M(long x, string y) { return 1; }"),
    );
    assert_check(
        dir.path(),
        &[
            stale("a.md", 1, "Svc.M", "Svc.cs"),
            stale("b.md", 1, "Svc.M", "Svc.cs"),
        ],
    );
    accept_ok(dir.path(), &["a.md"]);
    assert_check(dir.path(), &[stale("b.md", 1, "Svc.M", "Svc.cs")]);
}

#[test]
fn scoped_accept_drops_removed_references_but_keeps_other_docs() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Svc.cs",
        &class_with("public void A() {}\npublic void B() {}"),
    );
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.A)\n[l](Svc.cs#Svc.B)\n");
    write(dir.path(), "b.md", "[l](Svc.cs#Svc.A)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.A)\n");
    accept_ok(dir.path(), &["a.md"]);
    let json: Value = serde_json::from_str(&read(dir.path(), LOCK)).unwrap();
    let keys: Vec<(&str, &str)> = json["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["doc"].as_str().unwrap(), e["symbol"].as_str().unwrap()))
        .collect();
    assert_eq!(keys, vec![("a.md", "Svc.A"), ("b.md", "Svc.A")]);
}

#[test]
fn scoped_accept_without_a_lock_leaves_other_docs_unlocked() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n");
    write(dir.path(), "b.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &["a.md"]);
    assert_check(dir.path(), &[unlocked("b.md", 1, "Svc.M", "Svc.cs")]);
}

// --- fingerprint semantics: method signatures ---

#[test]
fn signature_changes_make_a_method_reference_stale() {
    let cases = [
        (
            "parameter type",
            "public int M(long x, string y) { return x; }",
        ),
        (
            "parameter name",
            "public int M(int z, string y) { return x; }",
        ),
        (
            "extra parameter",
            "public int M(int x, string y, bool z) { return x; }",
        ),
        (
            "return type",
            "public long M(int x, string y) { return x; }",
        ),
        (
            "accessibility",
            "internal int M(int x, string y) { return x; }",
        ),
        (
            "static modifier",
            "public static int M(int x, string y) { return x; }",
        ),
        (
            "attribute",
            "[Obsolete] public int M(int x, string y) { return x; }",
        ),
        (
            "new overload",
            "public int M(int x, string y) { return x; }\npublic int M(long q) { return 1; }",
        ),
    ];
    for (label, member) in cases {
        assert_staleness(
            label,
            "Svc.M",
            &class_with(METHOD),
            &class_with(member),
            true,
        );
    }
}

#[test]
fn body_comment_and_formatting_changes_do_not_make_a_signature_stale() {
    let cases = [
        ("body", "public int M(int x, string y) { return x + 1; }"),
        ("expression body", "public int M(int x, string y) => x;"),
        (
            "line comment",
            "// note\npublic int M(int x, string y) { return x; }",
        ),
        (
            "inline comment",
            "public int M(int x /* the x */, string y) { return x; }",
        ),
        (
            "doc comment",
            "/// <summary>Does it.</summary>\npublic int M(int x, string y) { return x; }",
        ),
        (
            "formatting",
            "   public   int\n    M ( int x ,\n   string y )\n{\n        return x;\n    }",
        ),
        (
            "unrelated member",
            "public int M(int x, string y) { return x; }\npublic void Other() {}",
        ),
    ];
    for (label, member) in cases {
        assert_staleness(
            label,
            "Svc.M",
            &class_with(METHOD),
            &class_with(member),
            false,
        );
    }
}

// --- fingerprint semantics: body mode ---

#[test]
fn body_mode_goes_stale_on_body_and_signature_changes() {
    let cases = [
        ("body", "public int M(int x, string y) { return x + 1; }"),
        (
            "extra statement",
            "public int M(int x, string y) { x++; return x; }",
        ),
        ("signature", "public long M(int x, string y) { return x; }"),
    ];
    for (label, member) in cases {
        assert_staleness(
            label,
            "Svc.M?body",
            &class_with(METHOD),
            &class_with(member),
            true,
        );
    }
}

#[test]
fn body_mode_ignores_comments_and_formatting() {
    let cases = [
        (
            "comments in body",
            "public int M(int x, string y) { /* c */ return x; // t\n}",
        ),
        (
            "formatting",
            "public int M(int x, string y)\n{\n    return   x ;\n}",
        ),
        (
            "comment outside",
            "// hi\npublic int M(int x, string y) { return x; }",
        ),
        (
            "unrelated member",
            "public int M(int x, string y) { return x; }\npublic void Other() {}",
        ),
    ];
    for (label, member) in cases {
        assert_staleness(
            label,
            "Svc.M?body",
            &class_with(METHOD),
            &class_with(member),
            false,
        );
    }
}

// --- fingerprint semantics: overloads ---

#[test]
fn overload_fingerprints_cover_every_overload() {
    let old = class_with("public void M(int a) { }\npublic void M(string b) { }");
    let stale_cases = [
        (
            "change one",
            "public void M(long a) { }\npublic void M(string b) { }",
        ),
        ("remove one", "public void M(int a) { }"),
        (
            "add one",
            "public void M(int a) { }\npublic void M(string b) { }\npublic void M(bool c) { }",
        ),
    ];
    for (label, members) in stale_cases {
        assert_staleness(label, "Svc.M", &old, &class_with(members), true);
    }
    assert_staleness(
        "body of one overload",
        "Svc.M",
        &old,
        &class_with("public void M(int a) { var z = 1; }\npublic void M(string b) { }"),
        false,
    );
    assert_staleness(
        "body mode, body of one overload",
        "Svc.M?body",
        &old,
        &class_with("public void M(int a) { }\npublic void M(string b) { var z = 1; }"),
        true,
    );
}

// --- fingerprint semantics: types ---

#[test]
fn type_header_changes_make_a_type_reference_stale() {
    let old = "public class Svc { public void A() {} }\n";
    let cases = [
        (
            "base list",
            "public class Svc : Base { public void A() {} }\n",
        ),
        (
            "modifier",
            "public sealed class Svc { public void A() {} }\n",
        ),
        (
            "accessibility",
            "internal class Svc { public void A() {} }\n",
        ),
        (
            "type parameter",
            "public class Svc<T> { public void A() {} }\n",
        ),
        (
            "attribute",
            "[Serializable]\npublic class Svc { public void A() {} }\n",
        ),
        ("kind", "public struct Svc { public void A() {} }\n"),
    ];
    for (label, new) in cases {
        assert_staleness(label, "Svc", old, new, true);
    }
}

#[test]
fn type_members_comments_and_formatting_do_not_make_a_type_stale() {
    let old = "public class Svc { public void A() {} }\n";
    let cases = [
        (
            "added member",
            "public class Svc { public void A() {} public void B() {} }\n",
        ),
        ("removed member", "public class Svc { }\n"),
        (
            "changed member",
            "public class Svc { public long A(int q) { return 1; } }\n",
        ),
        (
            "comment",
            "// about\npublic class Svc { public void A() {} }\n",
        ),
        (
            "formatting",
            "public   class\n   Svc\n{\n    public void A() {}\n}\n",
        ),
    ];
    for (label, new) in cases {
        assert_staleness(label, "Svc", old, new, false);
    }
}

#[test]
fn type_body_mode_covers_the_members() {
    let old = "public class Svc { public void A() {} }\n";
    assert_staleness(
        "added member",
        "Svc?body",
        old,
        "public class Svc { public void A() {} public void B() {} }\n",
        true,
    );
    assert_staleness(
        "member body",
        "Svc?body",
        old,
        "public class Svc { public void A() { var x = 1; } }\n",
        true,
    );
    assert_staleness(
        "comment",
        "Svc?body",
        old,
        "public class Svc { /* hi */ public void A() {} }\n",
        false,
    );
}

// --- malformed lock ---

#[test]
fn malformed_lock_is_a_tool_error_for_check_and_accept() {
    let bad = [
        "{not json",
        "",
        "[]",
        r#"{"version":2,"references":[]}"#,
        r#"{"references":[]}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"references":{}}"#,
        r#"{"version":1,"references":[{"doc":"a.md","target":"Svc.cs","symbol":"Svc.M","mode":"signature"}]}"#,
        r#"{"version":1,"references":[{"doc":"a.md","target":"Svc.cs","symbol":"Svc.M","mode":"weird","fingerprint":"00"}]}"#,
        r#"{"version":1,"references":[{"doc":1,"target":"Svc.cs","symbol":"Svc.M","mode":"body","fingerprint":"00"}]}"#,
    ];
    for content in bad {
        let dir = project(&class_with(METHOD), &["Svc.M"]);
        write(dir.path(), LOCK, content);
        assert_tool_error(dir.path(), &["check"]);
        assert_tool_error(dir.path(), &["accept"]);
        assert_eq!(read(dir.path(), LOCK), content, "lock must stay untouched");
    }
}

// --- baseline, boundary, formats ---

#[test]
fn baseline_suppresses_staleness_findings() {
    let dir = project(&class_with(METHOD), &["Svc.M", "Svc.M?body"]);
    accept_ok(dir.path(), &[]);
    write(
        dir.path(),
        "Svc.cs",
        &class_with("public long M(int x, string y) { return x; }"),
    );
    assert_check(
        dir.path(),
        &[
            stale("a.md", 1, "Svc.M", "Svc.cs"),
            stale("a.md", 2, "Svc.M", "Svc.cs"),
        ],
    );
    write(
        dir.path(),
        "docsin.baseline.json",
        &format!(
            "{{\"version\":1,\"findings\":[{{\"path\":\"a.md\",\"rule\":\"stale-reference\",\"message\":{}}}]}}\n",
            serde_json::to_string(
                "`Svc.M` in `Svc.cs` changed since it was accepted; review `a.md` against it, then run `docsin accept a.md`"
            )
            .unwrap()
        ),
    );
    assert_check(dir.path(), &[stale("a.md", 2, "Svc.M", "Svc.cs")]);
}

#[test]
fn lock_paths_are_boundary_relative_when_run_from_a_subdirectory() {
    let repo = tempfile::tempdir().unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(repo.path())
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "docs/Svc.cs", &class_with(METHOD));
    write(repo.path(), "docs/a.md", "[l](Svc.cs#Svc.M)\n");
    let docs = repo.path().join("docs");
    accept_ok(&docs, &[]);
    assert!(!docs.join(LOCK).exists(), "written at the boundary only");
    let json: Value = serde_json::from_str(&read(repo.path(), LOCK)).unwrap();
    let entry = &json["references"][0];
    assert_eq!(entry["doc"], "docs/a.md");
    assert_eq!(entry["target"], "docs/Svc.cs");
    assert_check(&docs, &[]);
    assert_check(repo.path(), &[]);
    write(
        repo.path(),
        "docs/Svc.cs",
        &class_with("public long M(int x, string y) { return x; }"),
    );
    // Output paths and message targets are cwd-relative.
    assert_check(&docs, &[stale("a.md", 1, "Svc.M", "Svc.cs")]);
    assert_check(
        repo.path(),
        &[stale("docs/a.md", 1, "Svc.M", "docs/Svc.cs")],
    );
}

fn git_repo() -> Option<TempDir> {
    let repo = tempfile::tempdir().unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(repo.path())
        .status();
    if init.is_ok_and(|status| status.success()) {
        Some(repo)
    } else {
        eprintln!("skipped: git is not available");
        None
    }
}

/// The baseline stores boundary-relative messages, so a baselined stale
/// reference stays suppressed from any directory, although the printed
/// message names cwd-relative paths.
#[test]
fn baselined_staleness_is_suppressed_from_a_different_directory() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), "docs/Svc.cs", &class_with(METHOD));
    write(repo.path(), "docs/a.md", "[l](Svc.cs#Svc.M)\n");
    let docs = repo.path().join("docs");
    accept_ok(&docs, &[]);
    write(
        repo.path(),
        "docs/Svc.cs",
        &class_with("public long M(int x, string y) { return x; }"),
    );
    assert_check(&docs, &[stale("a.md", 1, "Svc.M", "Svc.cs")]);
    let (code, stdout, stderr) = docsin(&docs, &["baseline"]);
    assert_eq!((code, stdout.as_str()), (Some(0), ""), "stderr: {stderr}");
    assert_check(&docs, &[]);
    assert_check(repo.path(), &[]);
    write(repo.path(), "other/x.md", "text\n");
    assert_check(&repo.path().join("other"), &[]);
}

#[test]
fn staleness_messages_name_the_doc_relative_to_the_working_directory() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), "docs/Svc.cs", &class_with(METHOD));
    write(repo.path(), "docs/a.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(repo.path(), &[]);
    write(
        repo.path(),
        "docs/Svc.cs",
        &class_with("public long M(int x, string y) { return x; }"),
    );
    write(repo.path(), "docs/b.md", "[m](Svc.cs#Svc)\n");
    let sub = repo.path().join("sub");
    fs::create_dir_all(&sub).unwrap();
    let (code, stdout, stderr) = docsin(&sub, &["check", "../docs/a.md"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!("{}\n", stale("../docs/a.md", 1, "Svc.M", "../docs/Svc.cs"))
    );
    let (code, stdout, stderr) = docsin(&sub, &["check", "../docs/b.md"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!("{}\n", unlocked("../docs/b.md", 1, "Svc", "../docs/Svc.cs"))
    );
}

/// A stale reference from `doc` (relative to the checked directory), whose
/// accept command shows `quoted` for the path.
fn stale_quoted(doc: &str, quoted: &str, target: &str) -> String {
    format!(
        "{doc}:1:1: stale-reference `Svc.M` in `{target}` changed since it was accepted; review `{doc}` against it, then run `docsin accept {quoted}`"
    )
}

const CHANGED_METHOD: &str = "public long M(int x, string y) { return x; }";

#[test]
fn accept_command_quotes_a_doc_path_that_needs_it() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "my docs/a b.md", "[l](../Svc.cs#Svc.M)\n");
    write(dir.path(), "it's.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    assert_check(
        dir.path(),
        &[
            stale_quoted("it's.md", r"'it'\''s.md'", "Svc.cs"),
            stale_quoted("my docs/a b.md", "'my docs/a b.md'", "Svc.cs"),
        ],
    );
}

#[test]
fn accept_command_leaves_safe_paths_unquoted() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "docs/a-b_c.1.md", "[l](../Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    assert_check(
        dir.path(),
        &[stale_quoted("docs/a-b_c.1.md", "docs/a-b_c.1.md", "Svc.cs")],
    );
}

#[test]
fn unlocked_accept_command_quotes_a_doc_path_that_needs_it() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    // The same symbol in a doc added after accept is unlocked.
    write(dir.path(), "my docs/a b.md", "[l](../Svc.cs#Svc.M)\n");
    let (code, stdout, _) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1));
    assert_eq!(
        stdout,
        "my docs/a b.md:1:1: unlocked-reference `Svc.M` in `Svc.cs` is not in docsin.lock; review `my docs/a b.md`, then run `docsin accept 'my docs/a b.md'`\n"
    );
}

#[test]
fn baselined_staleness_with_a_quoted_path_is_suppressed_from_another_directory() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), "Svc.cs", &class_with(METHOD));
    write(repo.path(), "my docs/a b.md", "[l](../Svc.cs#Svc.M)\n");
    accept_ok(repo.path(), &[]);
    write(repo.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    let docs = repo.path().join("my docs");
    assert_check(&docs, &[stale_quoted("a b.md", "'a b.md'", "../Svc.cs")]);
    let (code, stdout, stderr) = docsin(repo.path(), &["baseline"]);
    assert_eq!((code, stdout.as_str()), (Some(0), ""), "stderr: {stderr}");
    assert_check(repo.path(), &[]);
    assert_check(&docs, &[]);
}

#[test]
fn accept_command_prefixes_a_dash_leading_doc_path_with_dot_slash() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "-draft.md", "[l](Svc.cs#Svc.M)\n");
    write(dir.path(), "-my draft.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    // The review mention is unchanged; only the command is adjusted.
    assert_check(
        dir.path(),
        &[
            stale_quoted("-draft.md", "./-draft.md", "Svc.cs"),
            stale_quoted("-my draft.md", "'./-my draft.md'", "Svc.cs"),
        ],
    );
}

#[test]
fn the_suggested_dash_command_actually_works() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "-draft.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    assert_check(
        dir.path(),
        &[stale_quoted("-draft.md", "./-draft.md", "Svc.cs")],
    );
    accept_ok(dir.path(), &["./-draft.md"]);
    assert_check(dir.path(), &[]);
}

#[test]
fn unlocked_accept_command_prefixes_a_dash_leading_doc_path() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    write(dir.path(), "-new.md", "[l](Svc.cs#Svc.M)\n");
    assert_check(
        dir.path(),
        &[
            "-new.md:1:1: unlocked-reference `Svc.M` in `Svc.cs` is not in docsin.lock; review `-new.md`, then run `docsin accept ./-new.md`"
                .to_owned(),
        ],
    );
}

#[test]
fn baselined_staleness_with_a_dash_leading_path_is_suppressed_from_another_directory() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), "Svc.cs", &class_with(METHOD));
    write(repo.path(), "sub/-d.md", "[l](../Svc.cs#Svc.M)\n");
    accept_ok(repo.path(), &[]);
    write(repo.path(), "Svc.cs", &class_with(CHANGED_METHOD));
    let sub = repo.path().join("sub");
    // From `sub` the doc starts with a dash; from the root it does not.
    assert_check(&sub, &[stale_quoted("-d.md", "./-d.md", "../Svc.cs")]);
    assert_check(
        repo.path(),
        &[stale_quoted("sub/-d.md", "sub/-d.md", "Svc.cs")],
    );
    let (code, stdout, stderr) = docsin(repo.path(), &["baseline"]);
    assert_eq!((code, stdout.as_str()), (Some(0), ""), "stderr: {stderr}");
    assert_check(repo.path(), &[]);
    assert_check(&sub, &[]);
}

#[test]
fn staleness_findings_appear_in_json_output_with_exit_1() {
    let dir = project(&class_with(METHOD), &["Svc.M"]);
    accept_ok(dir.path(), &[]);
    write(
        dir.path(),
        "Svc.cs",
        &class_with("public long M(int x, string y) { return x; }"),
    );
    let (code, stdout, stderr) = docsin(dir.path(), &["check", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.contains("\"stale-reference\""), "{stdout}");
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n[n](Svc.cs#Svc)\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["check", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.contains("\"unlocked-reference\""), "{stdout}");
}

// --- fingerprint stability ---

#[test]
fn line_endings_inside_a_verbatim_default_value_do_not_make_a_signature_stale() {
    let with = |eol: &str| {
        class_with(&format!(
            "public void M(string s = @\"a{eol}b\") {{ }}\npublic int Other => 1;"
        ))
    };
    assert_staleness("lf to crlf", "Svc.M", &with("\n"), &with("\r\n"), false);
    assert_staleness("crlf to lf", "Svc.M", &with("\r\n"), &with("\n"), false);
}

#[test]
fn line_endings_inside_a_verbatim_string_do_not_make_a_body_stale() {
    let with = |eol: &str| {
        class_with(&format!(
            "public string M() {{ return @\"a{eol}b\"; }}\npublic int Other => 1;"
        ))
    };
    assert_staleness(
        "lf to crlf",
        "Svc.M?body",
        &with("\n"),
        &with("\r\n"),
        false,
    );
    assert_staleness(
        "crlf to lf",
        "Svc.M?body",
        &with("\r\n"),
        &with("\n"),
        false,
    );
}

#[test]
fn reordering_overloads_is_not_a_change() {
    let ab = class_with("public void M(int a) { var x = 1; }\npublic void M(string b) { }");
    let ba = class_with("public void M(string b) { }\npublic void M(int a) { var x = 1; }");
    assert_staleness("signature, swapped", "Svc.M", &ab, &ba, false);
    assert_staleness("body, swapped", "Svc.M?body", &ab, &ba, false);
}

// --- pruning ---

fn lock_docs(dir: &Path) -> Vec<String> {
    let json: Value = serde_json::from_str(&read(dir, LOCK)).unwrap();
    json["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["doc"].as_str().unwrap().to_owned())
        .collect()
}

fn two_docs() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", &class_with(METHOD));
    write(dir.path(), "a.md", "[l](Svc.cs#Svc.M)\n");
    write(dir.path(), "b.md", "[l](Svc.cs#Svc.M)\n");
    accept_ok(dir.path(), &[]);
    assert_eq!(lock_docs(dir.path()), vec!["a.md", "b.md"]);
    dir
}

#[test]
fn accept_without_paths_prunes_entries_of_deleted_docs() {
    let dir = two_docs();
    fs::remove_file(dir.path().join("b.md")).unwrap();
    accept_ok(dir.path(), &[]);
    assert_eq!(lock_docs(dir.path()), vec!["a.md"]);
}

#[test]
fn scoped_accept_keeps_entries_of_deleted_docs() {
    let dir = two_docs();
    fs::remove_file(dir.path().join("b.md")).unwrap();
    accept_ok(dir.path(), &["a.md"]);
    assert_eq!(lock_docs(dir.path()), vec!["a.md", "b.md"]);
}
