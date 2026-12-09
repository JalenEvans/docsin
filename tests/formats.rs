//! Pipeline output formats: `--format github|azure|sarif`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{Value, json};

fn run(cwd: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .arg("check")
        .args(args)
        .output()
        .expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout is not UTF-8"),
    )
}

/// `a.md` has a missing target (1:1) and `docs/b.md` a missing anchor (2:3).
fn two_file_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](gone.md)\n").unwrap();
    fs::create_dir(dir.path().join("docs")).unwrap();
    fs::write(dir.path().join("docs/b.md"), "text\n  [y](#nope)\n").unwrap();
    dir
}

fn clean_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "# Title\n\n[t](#title)\n").unwrap();
    dir
}

fn sarif(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("not JSON ({e}): {stdout:?}"))
}

// --- github ---

#[test]
fn github_prints_one_error_command_per_finding() {
    let dir = two_file_tree();
    let want = "\
::error file=a.md,line=1,col=1,title=missing-target::link target `gone.md` does not exist
::error file=docs/b.md,line=2,col=3,title=missing-anchor::anchor `#nope` not found in `docs/b.md`
";
    assert_eq!(
        run(dir.path(), &["--format", "github"]),
        (Some(1), want.into())
    );
}

#[test]
fn github_clean_run_prints_nothing() {
    let dir = clean_tree();
    assert_eq!(
        run(dir.path(), &["--format", "github"]),
        (Some(0), String::new())
    );
}

#[test]
fn github_escapes_percent_in_message_but_not_colon_or_comma() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](a%b:c,d;e]f.md)\n").unwrap();
    let want = "::error file=a.md,line=1,col=1,title=missing-target::\
                link target `a%25b:c,d;e]f.md` does not exist\n";
    assert_eq!(
        run(dir.path(), &["--format", "github"]),
        (Some(1), want.into())
    );
}

#[cfg(unix)]
#[test]
fn github_escapes_colon_comma_percent_in_property_values() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a,b:c%d.md"), "[x](#nope)\n").unwrap();
    // In the message (data) only `%` is escaped; in `file=` also `:` and `,`.
    let want = "::error file=a%2Cb%3Ac%25d.md,line=1,col=1,title=missing-anchor::\
                anchor `#nope` not found in `a,b:c%25d.md`\n";
    assert_eq!(
        run(dir.path(), &["--format", "github"]),
        (Some(1), want.into())
    );
}

#[test]
fn github_escapes_control_characters_like_human_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](x&#x1b;y)\n").unwrap();
    let want = "::error file=a.md,line=1,col=1,title=missing-target::\
                link target `x\\u{1b}y` does not exist\n";
    assert_eq!(
        run(dir.path(), &["--format", "github"]),
        (Some(1), want.into())
    );
}

// --- azure ---

#[test]
fn azure_prints_one_logissue_per_finding() {
    let dir = two_file_tree();
    let want = "\
##vso[task.logissue type=error;sourcepath=a.md;linenumber=1;columnnumber=1;code=missing-target]link target `gone.md` does not exist
##vso[task.logissue type=error;sourcepath=docs/b.md;linenumber=2;columnnumber=3;code=missing-anchor]anchor `#nope` not found in `docs/b.md`
";
    assert_eq!(
        run(dir.path(), &["--format", "azure"]),
        (Some(1), want.into())
    );
}

#[test]
fn azure_clean_run_prints_nothing() {
    let dir = clean_tree();
    assert_eq!(
        run(dir.path(), &["--format", "azure"]),
        (Some(0), String::new())
    );
}

#[test]
fn azure_escapes_percent_semicolon_and_bracket_in_message() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](a%b:c,d;e]f.md)\n").unwrap();
    let want = "##vso[task.logissue type=error;sourcepath=a.md;linenumber=1;columnnumber=1;\
                code=missing-target]link target `a%AZP25b:c,d%3Be%5Df.md` does not exist\n";
    assert_eq!(
        run(dir.path(), &["--format", "azure"]),
        (Some(1), want.into())
    );
}

#[cfg(unix)]
#[test]
fn azure_escapes_property_values() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a;b]c%d.md"), "[x](#nope)\n").unwrap();
    let want = "##vso[task.logissue type=error;sourcepath=a%3Bb%5Dc%AZP25d.md;linenumber=1;\
                columnnumber=1;code=missing-anchor]anchor `#nope` not found in \
                `a%3Bb%5Dc%AZP25d.md`\n";
    assert_eq!(
        run(dir.path(), &["--format", "azure"]),
        (Some(1), want.into())
    );
}

#[test]
fn azure_escapes_control_characters_like_human_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](x&#x1b;y)\n").unwrap();
    let want = "##vso[task.logissue type=error;sourcepath=a.md;linenumber=1;columnnumber=1;\
                code=missing-target]link target `x\\u{1b}y` does not exist\n";
    assert_eq!(
        run(dir.path(), &["--format", "azure"]),
        (Some(1), want.into())
    );
}

// --- sarif ---

fn driver(rules: Value) -> Value {
    json!({
        "name": "docsin",
        "version": env!("CARGO_PKG_VERSION"),
        "informationUri": "https://github.com/JalenEvans/docsin",
        "rules": rules,
    })
}

fn result(rule: &str, text: &str, uri: &str, line: u64, col: u64) -> Value {
    json!({
        "ruleId": rule,
        "level": "error",
        "message": { "text": text },
        "locations": [{ "physicalLocation": {
            "artifactLocation": { "uri": uri, "uriBaseId": "%SRCROOT%" },
            "region": { "startLine": line, "startColumn": col },
        }}],
    })
}

#[test]
fn sarif_document_has_exact_structure() {
    let dir = two_file_tree();
    let (code, stdout) = run(dir.path(), &["--format", "sarif"]);
    assert_eq!(code, Some(1));
    let want = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "columnKind": "unicodeCodePoints",
            "tool": { "driver": driver(json!([{"id": "missing-anchor"}, {"id": "missing-target"}])) },
            "results": [
                result("missing-target", "link target `gone.md` does not exist", "a.md", 1, 1),
                result("missing-anchor", "anchor `#nope` not found in `docs/b.md`", "docs/b.md", 2, 3),
            ],
        }],
    });
    assert_eq!(sarif(&stdout), want);
}

#[test]
fn sarif_rules_list_only_occurring_rules() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "[x](gone.md)\n[y](gone2.md)\n").unwrap();
    let (code, stdout) = run(dir.path(), &["--format", "sarif"]);
    assert_eq!(code, Some(1));
    let doc = sarif(&stdout);
    assert_eq!(
        doc["runs"][0]["tool"]["driver"]["rules"],
        json!([{"id": "missing-target"}])
    );
    assert_eq!(doc["runs"][0]["results"].as_array().unwrap().len(), 2);
}

#[test]
fn sarif_clean_run_has_empty_results_and_rules() {
    let dir = clean_tree();
    let (code, stdout) = run(dir.path(), &["--format", "sarif"]);
    assert_eq!(code, Some(0));
    let want = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "columnKind": "unicodeCodePoints",
            "tool": { "driver": driver(json!([])) },
            "results": [],
        }],
    });
    assert_eq!(sarif(&stdout), want);
}

#[test]
fn sarif_start_column_counts_code_points_after_emoji() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), "😀 [x](gone.md)\n").unwrap();
    let (code, stdout) = run(dir.path(), &["--format", "sarif"]);
    assert_eq!(code, Some(1));
    let doc = sarif(&stdout);
    assert_eq!(doc["runs"][0]["columnKind"], "unicodeCodePoints");
    let region = &doc["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"];
    assert_eq!(region["startLine"], 1);
    // Emoji (1) + space (1) precede the link: code point column 3, not UTF-16 (4) or bytes (6).
    assert_eq!(region["startColumn"], 3);
}

#[test]
fn sarif_uri_percent_encodes_space_and_non_ascii() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("my docs")).unwrap();
    fs::write(dir.path().join("my docs/café.md"), "[x](#nope)\n").unwrap();
    let (code, stdout) = run(dir.path(), &["--format", "sarif"]);
    assert_eq!(code, Some(1));
    let doc = sarif(&stdout);
    let loc = &doc["runs"][0]["results"][0]["locations"][0]["physicalLocation"];
    assert_eq!(loc["artifactLocation"]["uri"], "my%20docs/caf%C3%A9.md");
    assert_eq!(loc["artifactLocation"]["uriBaseId"], "%SRCROOT%");
    // The message keeps the readable path.
    assert_eq!(
        doc["runs"][0]["results"][0]["message"]["text"],
        "anchor `#nope` not found in `my docs/café.md`"
    );
}

// --- exit codes ---

#[test]
fn unknown_format_is_still_a_tool_error() {
    let dir = clean_tree();
    for bad in ["xml", "GitHub", "sarif2"] {
        let (code, stdout) = run(dir.path(), &["--format", bad]);
        assert_eq!((code, stdout.as_str()), (Some(2), ""), "format {bad}");
    }
}

#[test]
fn new_formats_keep_exit_codes() {
    let bad = two_file_tree();
    let good = clean_tree();
    for fmt in ["github", "azure", "sarif"] {
        assert_eq!(
            run(bad.path(), &["--format", fmt]).0,
            Some(1),
            "{fmt} findings"
        );
        assert_eq!(
            run(good.path(), &["--format", fmt]).0,
            Some(0),
            "{fmt} clean"
        );
        assert_eq!(
            run(good.path(), &["--format", fmt, "nope.md"]).0,
            Some(2),
            "{fmt} bad path"
        );
    }
}
