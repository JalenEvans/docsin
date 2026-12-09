//! Flexible built-in checks (the default) and the `strict` setting of
//! `docsin.toml`, which restores the full built-in templates.
//!
//! Flexible core: tutorial and how-to need an H1 and an ordered list
//! anywhere; every other built-in type needs an H1 and a paragraph anywhere.
//! Nothing else is required and order does not matter. Project templates are
//! always strict.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

fn run(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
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

/// Exact human output of `check` (any order), and the exit code it implies.
#[track_caller]
fn assert_check(cwd: &Path, expected: &[&str]) {
    let (code, stdout, stderr) = run(cwd, &["check"]);
    let mut got: Vec<&str> = stdout.lines().collect();
    got.sort_unstable();
    let mut want = expected.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "stderr: {stderr}");
    assert_eq!(
        code,
        Some(i32::from(!expected.is_empty())),
        "stderr: {stderr}"
    );
}

#[track_caller]
fn assert_tool_error(cwd: &Path) -> String {
    let (code, stdout, stderr) = run(cwd, &["check"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    stderr
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// `config` as `docsin.toml` (if non-empty) plus `a.md` with `body`.
fn project(config: &str, body: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    if !config.is_empty() {
        write(dir.path(), "docsin.toml", config);
    }
    write(dir.path(), "a.md", body);
    dir
}

/// `a.md` mapped to `doc_type`, with an optional extra config line.
fn mapped(doc_type: &str, extra: &str, body: &str) -> TempDir {
    project(
        &format!("{extra}[types]\n\"a.md\" = \"{doc_type}\"\n"),
        body,
    )
}

const LIST_TYPES: [&str; 2] = ["tutorial", "how-to"];
const PARAGRAPH_TYPES: [&str; 6] = [
    "reference",
    "explanation",
    "readme",
    "architecture",
    "contributing",
    "adr",
];

const NEEDS_LIST: &str = "a.md:1:1: missing-content the doc needs an ordered list below its title";
const NEEDS_PARAGRAPH: &str = "a.md:1:1: missing-content the doc needs a paragraph below its title";
const MISSING_TITLE: &str = "a.md:1:1: missing-section the doc has no top-level title (`# ...`)";

// --- the flexible core ---

#[test]
fn list_types_need_only_a_title_and_an_ordered_list() {
    for doc_type in LIST_TYPES {
        let dir = mapped(doc_type, "", "# Anything at all\n\n1. a\n");
        assert_check(dir.path(), &[]);
        let dir = mapped(doc_type, "", "# T\n\ntext only\n");
        assert_check(dir.path(), &[NEEDS_LIST]);
        let dir = mapped(doc_type, "", "1. a\n");
        assert_check(dir.path(), &[MISSING_TITLE]);
    }
}

#[test]
fn paragraph_types_need_only_a_title_and_a_paragraph() {
    for doc_type in PARAGRAPH_TYPES {
        let dir = mapped(doc_type, "", "# Anything at all\n\ntext\n");
        assert_check(dir.path(), &[]);
        let dir = mapped(doc_type, "", "# T\n\n1. a list is not a paragraph\n");
        assert_check(dir.path(), &[NEEDS_PARAGRAPH]);
        let dir = mapped(doc_type, "", "text\n");
        assert_check(dir.path(), &[MISSING_TITLE]);
    }
}

#[test]
fn the_required_content_may_appear_anywhere_under_any_heading() {
    let dir = mapped("how-to", "", "# T\n\n## A\n\n### B\n\n1. deep\n");
    assert_check(dir.path(), &[]);
    let dir = mapped("reference", "", "# T\n\n## A\n\n### B\n\ndeep text\n");
    assert_check(dir.path(), &[]);
}

#[test]
fn flexible_checks_require_no_other_sections_and_no_order() {
    // Out of the strict template's order, with unrelated sections, and an
    // ADR title that does not match `# {{number}}. {{title}}`.
    let dir = mapped(
        "adr",
        "",
        "# Use Rust\n\n## Consequences\n\nfine\n\n## Random\n",
    );
    assert_check(dir.path(), &[]);
    let dir = mapped("readme", "", "# X\n\ntext\n");
    assert_check(dir.path(), &[]);
}

#[test]
fn front_matter_typed_docs_are_flexible_too() {
    let dir = project("", "---\ntype: how-to\n---\n# How to x\n\n1. a\n");
    assert_check(dir.path(), &[]);
}

// --- strict = true ---

#[test]
fn strict_true_restores_every_full_built_in_template() {
    let dir = mapped("readme", "strict = true\n\n", "# X\n\ntext\n");
    assert_check(
        dir.path(),
        &[
            "a.md:1:1: missing-section section `## Installation` is missing",
            "a.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
    let dir = mapped("how-to", "strict = true\n\n", "# How to x\n\n1. a\n");
    assert_check(
        dir.path(),
        &["a.md:1:1: missing-section section `## Steps` is missing"],
    );
}

#[test]
fn strict_applies_to_conventionally_typed_docs() {
    let dir = project("strict = true\n", "text\n");
    write(dir.path(), "README.md", "# X\n\ntext\n");
    assert_check(
        dir.path(),
        &[
            "README.md:1:1: missing-section section `## Installation` is missing",
            "README.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
}

#[test]
fn strict_applies_to_front_matter_typed_docs() {
    let dir = project(
        "strict = true\n",
        "---\ntype: how-to\n---\n# How to x\n\n1. a\n",
    );
    assert_check(
        dir.path(),
        &["a.md:1:1: missing-section section `## Steps` is missing"],
    );
}

#[test]
fn strict_false_and_an_empty_list_keep_flexible_checks() {
    for extra in ["strict = false\n\n", "strict = []\n\n"] {
        let dir = mapped("readme", extra, "# X\n\ntext\n");
        assert_check(dir.path(), &[]);
    }
}

// --- strict = [types] ---

#[test]
fn a_strict_list_applies_only_to_the_listed_types() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "docsin.toml",
        "strict = [\"readme\"]\n\n[types]\n\"guide.md\" = \"how-to\"\n",
    );
    write(dir.path(), "README.md", "# X\n\ntext\n");
    // Strict how-to would need `## Steps`; flexible does not.
    write(dir.path(), "guide.md", "# How to x\n\n1. a\n");
    assert_check(
        dir.path(),
        &[
            "README.md:1:1: missing-section section `## Installation` is missing",
            "README.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
}

#[test]
fn a_strict_list_may_name_a_project_template_type() {
    let dir = project("strict = [\"runbook\"]\n", "text\n");
    write(
        dir.path(),
        ".docsin/templates/runbook.md",
        "---\ntype: runbook\n---\n# Runbook\n",
    );
    assert_check(dir.path(), &[]);
}

// --- project templates ---

#[test]
fn project_templates_are_always_strict() {
    for extra in ["", "strict = false\n\n", "strict = [\"readme\"]\n\n"] {
        let dir = mapped("runbook", extra, "# Runbook api\n\ntext\n\n1. a\n");
        write(
            dir.path(),
            ".docsin/templates/runbook.md",
            "---\ntype: runbook\n---\n# Runbook {{service}}\n\n## Rollback\n",
        );
        assert_check(
            dir.path(),
            &["a.md:1:1: missing-section section `## Rollback` is missing"],
        );
    }
}

// --- config errors ---

#[test]
fn a_strict_value_that_is_not_a_bool_or_list_of_strings_is_a_tool_error() {
    for config in [
        "strict = \"readme\"\n",
        "strict = 1\n",
        "strict = [\"readme\", 1]\n",
        "strict = [true]\n",
        "[strict]\nreadme = true\n",
    ] {
        let dir = project(config, "text\n");
        assert_tool_error(dir.path());
    }
}

#[test]
fn a_strict_list_naming_an_unknown_type_is_a_tool_error_naming_it() {
    let dir = project("strict = [\"readme\", \"nonexistent\"]\n", "text\n");
    let stderr = assert_tool_error(dir.path());
    assert!(stderr.contains("nonexistent"), "{stderr}");
}

#[test]
fn none_is_not_a_strict_type() {
    let dir = project("strict = [\"none\"]\n", "text\n");
    let stderr = assert_tool_error(dir.path());
    assert!(stderr.contains("none"), "{stderr}");
}
