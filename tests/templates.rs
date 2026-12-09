//! Doc-type templates: front matter `type`, structure checks, project
//! templates and `docsin new`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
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

/// A temp dir holding one `a.md`.
fn doc(content: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", content);
    dir
}

/// Front matter for a typed doc: three lines, so content starts at line 4.
fn fm(doc_type: &str) -> String {
    format!("---\ntype: {doc_type}\n---\n")
}

fn typed(doc_type: &str, body: &str) -> TempDir {
    doc(&format!("{}{body}", fm(doc_type)))
}

const STRICT_ALL: &str = "strict = true\n";

/// Like `typed`, with `strict = true`: built-in types are checked against
/// their full template.
fn strict_typed(doc_type: &str, body: &str) -> TempDir {
    let dir = typed(doc_type, body);
    write(dir.path(), "docsin.toml", STRICT_ALL);
    dir
}

/// Every line of `content` holding an HTML comment is a suggestion prompt
/// (`<!-- docsin: ... -->` on its own line); no template markers survive.
#[track_caller]
fn assert_only_prompts(content: &str) {
    for line in content.lines().filter(|l| l.contains("<!--")) {
        let line = line.trim();
        assert!(
            line.starts_with("<!-- docsin:") && line.ends_with("-->"),
            "only `<!-- docsin: ... -->` prompt lines may remain, found {line:?} in:\n{content}"
        );
    }
    for marker in ["requires:", "optional"] {
        assert!(
            !content.contains(&format!("<!-- {marker}")),
            "marker `{marker}` must be stripped:\n{content}"
        );
    }
}

/// Exact human output of `check`, and the exit code it implies.
#[track_caller]
fn assert_check(cwd: &Path, args: &[&str], expected: &[&str]) {
    let mut full = vec!["check"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(code, Some(want_code), "args {args:?}, stderr: {stderr}");
}

/// Like `assert_check`, but ignores the order of findings (for findings that
/// share a position, where the tie order is unspecified).
#[track_caller]
fn assert_check_unordered(cwd: &Path, expected: &[&str]) {
    let (code, stdout, stderr) = docsin(cwd, &["check"]);
    let mut got: Vec<&str> = stdout.lines().collect();
    got.sort_unstable();
    let mut want: Vec<&str> = expected.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "stderr: {stderr}");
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

fn git_init(dir: &Path) -> bool {
    std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(dir)
        .status()
        .is_ok_and(|status| status.success())
}

// --- opting in ---

#[test]
fn docs_without_front_matter_or_type_get_no_structure_checks() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "plain.md", "just text\n");
    write(dir.path(), "untyped.md", "---\ntitle: x\n---\n\ntext\n");
    write(dir.path(), "late.md", "\n---\ntype: nope\n---\n\ntext\n");
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn other_front_matter_keys_are_ignored() {
    let dir =
        doc("---\ntitle: x\ntype: how-to\ntags: [a, b]\n---\n# How to x\n\n## Steps\n\n1. a\n");
    assert_check(dir.path(), &[], &[]);
    let dir = doc("---\ntitle: x\ntype: nope\n---\n# x\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:3:1: unknown-type no template for type `nope`"],
    );
}

#[test]
fn unknown_type_is_reported_at_the_type_line() {
    let dir = typed("nope", "# x\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:2:1: unknown-type no template for type `nope`"],
    );
}

// --- front matter and the existing checks ---

#[test]
fn front_matter_does_not_shift_link_line_numbers() {
    let dir = typed("reference", "# T\n\n[x](gone)\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-target link target `gone` does not exist"],
    );
    let dir = doc("---\ntitle: x\n---\n\n[x](gone)\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:5:1: missing-target link target `gone` does not exist"],
    );
}

#[test]
fn front_matter_is_not_reported_as_content() {
    let dir = doc("---\ntitle: see [x](gone)\ntype: reference\n---\n# T\n\ntext\n");
    assert_check(dir.path(), &[], &[]);
}

// --- missing-section ---

#[test]
fn a_conforming_how_to_is_clean_and_optional_and_extra_sections_are_allowed() {
    let dir = strict_typed("how-to", "# How to deploy\n\n## Steps\n\n1. one\n");
    assert_check(dir.path(), &[], &[]);
    let dir = strict_typed(
        "how-to",
        "# How to x\n\n## Intro\n\n## Prerequisites\n\ntext\n\n### Deep\n\n## Steps\n\n1. a\n\n## Troubleshooting\n\n## Appendix\n",
    );
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn missing_required_section_is_reported_at_line_one() {
    let dir = strict_typed("how-to", "# How to deploy\n\ntext\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Steps` is missing"],
    );
}

#[test]
fn placeholder_needs_at_least_one_character() {
    let dir = strict_typed("how-to", "# How to\n\n## Steps\n\n1. a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `# How to {{goal}}` is missing"],
    );
    let dir = strict_typed("how-to", "# How to ship it fast\n\n## Steps\n\n1. a\n");
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn multiple_placeholders_and_literal_text_must_match() {
    let dir = strict_typed(
        "adr",
        "# 12. Use Rust\n\n## Status\n\nok\n\n## Context\n\nc\n\n## Decision\n\nd\n\n## Consequences\n\ne\n",
    );
    assert_check(dir.path(), &[], &[]);
    let dir = strict_typed(
        "adr",
        "# Use Rust\n\n## Status\n\nok\n\n## Context\n\nc\n\n## Decision\n\nd\n\n## Consequences\n\ne\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `# {{number}}. {{title}}` is missing"],
    );
}

#[test]
fn heading_matching_is_case_sensitive_and_level_exact() {
    let dir = strict_typed("how-to", "# How to x\n\n## steps\n\n1. a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Steps` is missing"],
    );
    let dir = strict_typed("how-to", "# How to x\n\n### Steps\n\n1. a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Steps` is missing"],
    );
}

#[test]
fn several_missing_sections_are_each_reported() {
    let dir = strict_typed("adr", "# 1. T\n");
    assert_check_unordered(
        dir.path(),
        &[
            "a.md:1:1: missing-section section `## Status` is missing",
            "a.md:1:1: missing-section section `## Context` is missing",
            "a.md:1:1: missing-section section `## Decision` is missing",
            "a.md:1:1: missing-section section `## Consequences` is missing",
        ],
    );
}

// --- section-order ---

#[test]
fn sections_out_of_template_order_are_reported_at_the_later_heading() {
    let dir = strict_typed(
        "how-to",
        "# How to x\n\n## Steps\n\n1. a\n\n## Prerequisites\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:10:1: section-order section `## Prerequisites` should come before `## Steps`"],
    );
}

#[test]
fn extra_headings_between_ordered_sections_do_not_trigger_section_order() {
    let dir = strict_typed(
        "how-to",
        "# How to x\n\n## Prerequisites\n\n## Extra\n\n## Steps\n\n1. a\n\n## Extra 2\n\n## Troubleshooting\n",
    );
    assert_check(dir.path(), &[], &[]);
}

// --- missing-content ---

#[test]
fn required_content_kind_must_be_present() {
    let dir = strict_typed("how-to", "# How to x\n\n## Steps\n\ntext\n\n- a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content section `## Steps` needs an ordered list"],
    );
}

#[test]
fn nested_subsections_count_as_section_content() {
    let dir = strict_typed("how-to", "# How to x\n\n## Steps\n\n### Part one\n\n1. a\n");
    assert_check(dir.path(), &[], &[]);
    let dir = strict_typed("reference", "# R\n\n## Sub\n\ntext\n");
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn content_after_the_next_same_level_heading_does_not_count() {
    let dir = strict_typed(
        "how-to",
        "# How to x\n\n## Steps\n\n## Troubleshooting\n\n1. a\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content section `## Steps` needs an ordered list"],
    );
}

#[test]
fn placeholder_headings_are_shown_as_written_in_missing_content() {
    let dir = strict_typed("reference", "# R\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content section `# {{title}}` needs a paragraph"],
    );
}

#[test]
fn readme_requires_a_code_block_under_usage() {
    let ok = "# n\n\ntext\n\n## Installation\n\n## Usage\n\n```sh\nx\n```\n";
    assert_check(strict_typed("readme", ok).path(), &[], &[]);
    let dir = strict_typed(
        "readme",
        "# n\n\ntext\n\n## Installation\n\n## Usage\n\njust prose\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:10:1: missing-content section `## Usage` needs a code block"],
    );
    let dir = strict_typed("readme", "# n\n\ntext\n\n## Usage\n\n```sh\nx\n```\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Installation` is missing"],
    );
}

// --- the built-in templates ---

#[test]
fn minimal_conforming_docs_pass_for_every_builtin_type() {
    let cases = [
        ("tutorial", "# T\n\nintro\n\n## Steps\n\n1. a\n"),
        (
            "tutorial",
            "# T\n\nintro\n\n## Before you start\n\n## Steps\n\n1. a\n\n## Next steps\n",
        ),
        ("how-to", "# How to x\n\n## Steps\n\n1. a\n"),
        ("reference", "# R\n\ntext\n"),
        ("explanation", "# E\n\ntext\n"),
        (
            "readme",
            "# n\n\ntext\n\n## Installation\n\n## Usage\n\n```sh\nx\n```\n\n## License\n",
        ),
        (
            "adr",
            "# 1. Use X\n\n## Status\n\nA\n\n## Context\n\nc\n\n## Decision\n\nd\n\n## Consequences\n\ne\n",
        ),
        ("architecture", "# Architecture\n\ntext\n\n## Code map\n"),
        (
            "architecture",
            "# Architecture\n\ntext\n\n## Code map\n\n## Invariants\n\n## Cross-cutting concerns\n",
        ),
        (
            "contributing",
            "# Contributing\n\ntext\n\n## Development setup\n\n```sh\nx\n```\n\n## Running tests\n\n```sh\ny\n```\n\n## Submitting changes\n",
        ),
        (
            "contributing",
            "# Contributing\n\ntext\n\n## Development setup\n\n```sh\nx\n```\n\n## Running tests\n\n```sh\ny\n```\n\n## Submitting changes\n\n## Code of conduct\n\n## License\n",
        ),
    ];
    for (doc_type, body) in cases {
        let dir = strict_typed(doc_type, body);
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(
            (code, stdout.as_str()),
            (Some(0), ""),
            "type {doc_type}, stderr: {stderr}"
        );
    }
}

#[test]
fn tutorial_and_explanation_require_a_paragraph_under_the_title() {
    let dir = strict_typed("tutorial", "# T\n\n## Steps\n\n1. a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content section `# {{title}}` needs a paragraph"],
    );
    let dir = strict_typed("explanation", "# E\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content section `# {{title}}` needs a paragraph"],
    );
}

// --- project templates ---

const KINDS: &str = "---\ntype: kinds\n---\n# Kinds\n\n## P <!-- requires: paragraph -->\n\n## O <!-- requires: ordered-list -->\n\n## U <!-- requires: unordered-list -->\n\n## C <!-- requires: code-block -->\n\n## T <!-- requires: table -->\n";

#[test]
fn every_requires_kind_is_checked_with_its_phrase() {
    let dir = typed("kinds", "# Kinds\n\n## P\n\n## O\n\n## U\n\n## C\n\n## T\n");
    write(dir.path(), ".docsin/templates/kinds.md", KINDS);
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:6:1: missing-content section `## P` needs a paragraph",
            "a.md:8:1: missing-content section `## O` needs an ordered list",
            "a.md:10:1: missing-content section `## U` needs an unordered list",
            "a.md:12:1: missing-content section `## C` needs a code block",
            "a.md:14:1: missing-content section `## T` needs a table",
        ],
    );
    let dir = typed(
        "kinds",
        "# Kinds\n\n## P\n\ntext\n\n## O\n\n1. a\n\n## U\n\n- a\n\n## C\n\n```\nx\n```\n\n## T\n\n| a | b |\n| - | - |\n| 1 | 2 |\n",
    );
    write(dir.path(), ".docsin/templates/kinds.md", KINDS);
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn multiple_requires_markers_must_all_be_satisfied() {
    let template = "---\ntype: multi\n---\n# M\n\n## Both <!-- requires: paragraph --> <!-- requires: code-block -->\n";
    let dir = typed("multi", "# M\n\n## Both\n\ntext\n");
    write(dir.path(), ".docsin/templates/multi.md", template);
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content section `## Both` needs a code block"],
    );
    let dir = typed("multi", "# M\n\n## Both\n\n```\nx\n```\n");
    write(dir.path(), ".docsin/templates/multi.md", template);
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content section `## Both` needs a paragraph"],
    );
    let dir = typed("multi", "# M\n\n## Both\n\ntext\n\n```\nx\n```\n");
    write(dir.path(), ".docsin/templates/multi.md", template);
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn optional_section_with_requires_is_checked_only_when_present() {
    let template =
        "---\ntype: opt\n---\n# O\n\n## Maybe <!-- optional --> <!-- requires: table -->\n";
    let dir = typed("opt", "# O\n");
    write(dir.path(), ".docsin/templates/opt.md", template);
    assert_check(dir.path(), &[], &[]);
    let dir = typed("opt", "# O\n\n## Maybe\n\ntext\n");
    write(dir.path(), ".docsin/templates/opt.md", template);
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content section `## Maybe` needs a table"],
    );
}

#[test]
fn project_template_adds_a_new_type() {
    let template = "---\ntype: runbook\n---\n# Runbook {{service}}\n\n## Rollback\n";
    let dir = typed("runbook", "# Runbook api\n\n## Rollback\n");
    write(dir.path(), ".docsin/templates/runbook.md", template);
    assert_check(dir.path(), &[], &[]);
    let dir = typed("runbook", "# Runbook api\n");
    write(dir.path(), ".docsin/templates/runbook.md", template);
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Rollback` is missing"],
    );
}

#[test]
fn project_template_replaces_a_builtin_of_the_same_type() {
    let template =
        "---\ntype: how-to\n---\n# Guide\n\n## Do it <!-- requires: unordered-list -->\n";
    let dir = typed("how-to", "# Guide\n\n## Do it\n\n- a\n");
    write(dir.path(), ".docsin/templates/how-to.md", template);
    assert_check(dir.path(), &[], &[]);
    // The built-in's sections no longer apply, and the new ones do.
    let dir = typed("how-to", "# How to x\n\n## Steps\n\n1. a\n");
    write(dir.path(), ".docsin/templates/how-to.md", template);
    assert_check_unordered(
        dir.path(),
        &[
            "a.md:1:1: missing-section section `# Guide` is missing",
            "a.md:1:1: missing-section section `## Do it` is missing",
        ],
    );
    // Other built-ins are untouched.
    let dir = typed("reference", "# R\n\ntext\n");
    write(dir.path(), ".docsin/templates/how-to.md", template);
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn project_templates_are_read_from_the_repository_root() {
    let repo = tempfile::tempdir().unwrap();
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(
        repo.path(),
        ".docsin/templates/runbook.md",
        "---\ntype: runbook\n---\n# Runbook\n\n## Rollback\n",
    );
    write(
        repo.path(),
        "docs/a.md",
        &format!("{}# Runbook\n", fm("runbook")),
    );
    assert_check(
        &repo.path().join("docs"),
        &[],
        &["a.md:1:1: missing-section section `## Rollback` is missing"],
    );
}

// --- template errors ---

#[test]
fn invalid_project_templates_are_tool_errors() {
    let bad = [
        "# No front matter\n",
        "---\ntitle: x\n---\n# No type\n",
        "---\ntype: broken\n# unterminated front matter\n",
        "---\ntype: broken\n---\n# T\n\n## S <!-- requires: diagram -->\n",
    ];
    for template in bad {
        let dir = doc("clean\n");
        write(dir.path(), ".docsin/templates/broken.md", template);
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(code, Some(2), "template {template:?}, stderr: {stderr}");
        assert_eq!(stdout, "", "stdout must be empty on exit 2");
        assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    }
}

// --- output formats and ordering ---

#[test]
fn template_findings_interleave_with_link_findings_in_sort_order() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", STRICT_ALL);
    write(
        dir.path(),
        "a.md",
        &format!(
            "{}# How to x\n\n[l](gone)\n\n## Steps\n\ntext\n",
            fm("how-to")
        ),
    );
    write(
        dir.path(),
        "b.md",
        &format!("{}# How to x\n\n[l](gone)\n", fm("how-to")),
    );
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:6:1: missing-target link target `gone` does not exist",
            "a.md:8:1: missing-content section `## Steps` needs an ordered list",
            "b.md:1:1: missing-section section `## Steps` is missing",
            "b.md:6:1: missing-target link target `gone` does not exist",
        ],
    );
}

#[test]
fn template_findings_appear_in_json_output_with_exit_1() {
    let dir = typed("nope", "# x\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["check", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.contains("\"unknown-type\""), "{stdout}");
    assert!(stdout.contains("no template for type `nope`"), "{stdout}");
}

// --- `docsin new` ---

#[test]
fn new_writes_the_builtin_template_with_markers_stripped() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stdout, stderr) = docsin(dir.path(), &["new", "how-to", "guide.md"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "");
    let content = fs::read_to_string(dir.path().join("guide.md")).unwrap();
    assert!(content.starts_with("---\ntype: how-to\n---\n"), "{content}");
    for heading in [
        "# How to {{goal}}",
        "## Prerequisites",
        "## Steps",
        "## Troubleshooting",
    ] {
        assert!(
            content.lines().any(|line| line == heading),
            "missing exact line {heading:?} in:\n{content}"
        );
    }
    assert_only_prompts(&content);
}

/// Built-in templates are embedded with LF endings, whatever the checkout's
/// line-ending settings were.
#[test]
fn builtin_templates_are_written_with_lf_endings() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _, stderr) = docsin(dir.path(), &["new", "how-to", "x.md"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let bytes = fs::read(dir.path().join("x.md")).unwrap();
    assert!(!bytes.contains(&b'\r'), "CR found in {bytes:?}");
}

#[test]
fn new_substitutes_set_values_and_keeps_unset_placeholders() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# {{title}} by {{author}} <!-- requires: paragraph -->\n\n## Notes   <!-- optional -->\n",
    );
    let (code, stdout, stderr) = docsin(
        dir.path(),
        &["new", "memo", "m.md", "--set", "title=Hello there"],
    );
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert_eq!(
        fs::read_to_string(dir.path().join("m.md")).unwrap(),
        "---\ntype: memo\n---\n# Hello there by {{author}}\n\n## Notes\n"
    );
    let (code, _, stderr) = docsin(
        dir.path(),
        &[
            "new",
            "memo",
            "m2.md",
            "--set",
            "title=A",
            "--set",
            "author=Me",
        ],
    );
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join("m2.md")).unwrap(),
        "---\ntype: memo\n---\n# A by Me\n\n## Notes\n"
    );
}

#[test]
fn new_creates_parent_directories_relative_to_cwd() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let (code, _, stderr) = docsin(
        &dir.path().join("sub"),
        &["new", "reference", "out/deep/r.md"],
    );
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(dir.path().join("sub/out/deep/r.md").is_file());
}

#[test]
fn new_refuses_to_overwrite_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "g.md", "precious\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["new", "how-to", "g.md"]);
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(stderr.contains("already exists"), "{stderr}");
    assert!(stderr.contains("g.md"), "{stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join("g.md")).unwrap(),
        "precious\n"
    );
}

#[test]
fn new_with_an_unknown_type_is_a_tool_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert_tool_error(dir.path(), &["new", "nope", "g.md"]);
    assert!(!dir.path().join("g.md").exists());
}

#[test]
fn new_uses_project_templates() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/how-to.md",
        "---\ntype: how-to\n---\n# Guide\n",
    );
    let (code, _, stderr) = docsin(dir.path(), &["new", "how-to", "g.md"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        fs::read_to_string(dir.path().join("g.md")).unwrap(),
        "---\ntype: how-to\n---\n# Guide\n"
    );
}

#[test]
fn a_fresh_strict_how_to_is_only_missing_its_steps_content() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", STRICT_ALL);
    let (code, _, stderr) = docsin(dir.path(), &["new", "how-to", "g.md"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "only one finding expected: {stdout}");
    assert!(lines[0].starts_with("g.md:"), "{}", lines[0]);
    assert!(
        lines[0].ends_with(": missing-content section `## Steps` needs an ordered list"),
        "{}",
        lines[0]
    );
}

#[test]
fn a_generated_doc_passes_check_once_filled_in() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _, stderr) = docsin(
        dir.path(),
        &["new", "how-to", "g.md", "--set", "goal=deploy"],
    );
    assert_eq!(code, Some(0), "stderr: {stderr}");
    let path = dir.path().join("g.md");
    let content = fs::read_to_string(&path).unwrap();
    assert!(
        content.lines().any(|line| line == "# How to deploy"),
        "{content}"
    );
    fs::write(&path, content.replace("## Steps", "## Steps\n\n1. Do it")).unwrap();
    assert_check(dir.path(), &[], &[]);
    // The full template is satisfied too.
    write(dir.path(), "docsin.toml", STRICT_ALL);
    assert_check(dir.path(), &[], &[]);
}

// --- non-ASCII front matter and placeholder matching ---

#[test]
fn non_ascii_front_matter_does_not_shift_finding_positions() {
    let dir = doc("---\ntitle: Café ünïcødé 😀\ntype: nope\n---\n# X\n[a](gone.md)\n");
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:3:1: unknown-type no template for type `nope`",
            "a.md:6:1: missing-target link target `gone.md` does not exist",
        ],
    );
    // Columns count characters on the link's own line too.
    let dir = doc("---\ntitle: Café ünïcødé 😀\ntype: nope\n---\n# X\né😀 [a](gone.md)\n");
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:3:1: unknown-type no template for type `nope`",
            "a.md:6:4: missing-target link target `gone.md` does not exist",
        ],
    );
}

#[test]
fn new_preserves_non_ascii_front_matter_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\nauthor: Zoë 😀\n---\n# {{title}}\n\n## Notes   <!-- optional -->\n",
    );
    let (code, stdout, stderr) =
        docsin(dir.path(), &["new", "memo", "out.md", "--set", "title=Hi"]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "");
    assert_eq!(
        fs::read(dir.path().join("out.md")).unwrap(),
        "---\ntype: memo\nauthor: Zoë 😀\n---\n# Hi\n\n## Notes\n".as_bytes()
    );
}

const FAQ_TEMPLATE: &str = "---\ntype: faq\n---\n# {{title}}\n\n## {{topic}}\n\n## FAQ\n";

#[test]
fn placeholder_heading_does_not_steal_a_literal_sections_heading() {
    let dir = typed("faq", "# T\n\n## Intro\n\n## FAQ\n");
    write(dir.path(), ".docsin/templates/faq.md", FAQ_TEMPLATE);
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn literal_section_is_matched_so_the_placeholder_section_is_the_missing_one() {
    let dir = typed("faq", "# T\n\n## FAQ\n");
    write(dir.path(), ".docsin/templates/faq.md", FAQ_TEMPLATE);
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## {{topic}}` is missing"],
    );
}

// --- the architecture and contributing built-ins ---

const CONTRIBUTING_OK: &str = "# Contributing\n\ntext\n\n## Development setup\n\n```sh\nx\n```\n\n## Running tests\n\n```sh\ny\n```\n\n## Submitting changes\n";

#[test]
fn architecture_requires_a_code_map_section() {
    let dir = strict_typed("architecture", "# Architecture\n\ntext\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Code map` is missing"],
    );
    let dir = strict_typed("architecture", "# Overview\n\ntext\n\n## Code map\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `# Architecture` is missing"],
    );
}

#[test]
fn architecture_requires_a_paragraph_under_the_title() {
    let dir = strict_typed("architecture", "# Architecture\n\n## Code map\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content section `# Architecture` needs a paragraph"],
    );
}

#[test]
fn architecture_optional_sections_are_ordered_when_present() {
    let dir = strict_typed(
        "architecture",
        "# Architecture\n\ntext\n\n## Invariants\n\n## Code map\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:10:1: section-order section `## Code map` should come before `## Invariants`"],
    );
}

#[test]
fn contributing_requires_its_mandatory_sections() {
    let dir = strict_typed("contributing", "# Contributing\n\ntext\n");
    assert_check_unordered(
        dir.path(),
        &[
            "a.md:1:1: missing-section section `## Development setup` is missing",
            "a.md:1:1: missing-section section `## Running tests` is missing",
            "a.md:1:1: missing-section section `## Submitting changes` is missing",
        ],
    );
    let dir = strict_typed(
        "contributing",
        &CONTRIBUTING_OK.replace("\n## Submitting changes\n", ""),
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-section section `## Submitting changes` is missing"],
    );
}

#[test]
fn contributing_requires_code_blocks_in_setup_and_tests_sections() {
    let dir = strict_typed(
        "contributing",
        "# Contributing\n\ntext\n\n## Development setup\n\n```sh\nx\n```\n\n## Running tests\n\njust prose\n\n## Submitting changes\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:14:1: missing-content section `## Running tests` needs a code block"],
    );
    let dir = strict_typed(
        "contributing",
        "# Contributing\n\ntext\n\n## Development setup\n\nprose\n\n## Running tests\n\n```sh\ny\n```\n\n## Submitting changes\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:8:1: missing-content section `## Development setup` needs a code block"],
    );
}

#[test]
fn contributing_requires_a_paragraph_under_the_title() {
    let dir = strict_typed(
        "contributing",
        "# Contributing\n\n## Development setup\n\n```sh\nx\n```\n\n## Running tests\n\n```sh\ny\n```\n\n## Submitting changes\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content section `# Contributing` needs a paragraph"],
    );
}

#[test]
fn contributing_sections_must_be_in_template_order() {
    let dir = strict_typed(
        "contributing",
        "# Contributing\n\ntext\n\n## Running tests\n\n```sh\ny\n```\n\n## Development setup\n\n```sh\nx\n```\n\n## Submitting changes\n",
    );
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:14:1: section-order section `## Development setup` should come before `## Running tests`",
        ],
    );
}

#[test]
fn new_architecture_and_contributing_write_clean_templates() {
    for (doc_type, file, headings) in [
        (
            "architecture",
            "ARCHITECTURE.md",
            &[
                "# Architecture",
                "## Code map",
                "## Invariants",
                "## Cross-cutting concerns",
            ][..],
        ),
        (
            "contributing",
            "CONTRIBUTING.md",
            &[
                "# Contributing",
                "## Development setup",
                "## Running tests",
                "## Submitting changes",
                "## Code of conduct",
                "## License",
            ][..],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (code, stdout, stderr) = docsin(dir.path(), &["new", doc_type, file]);
        assert_eq!(code, Some(0), "{doc_type}, stderr: {stderr}");
        assert_eq!(stdout, "");
        let bytes = fs::read(dir.path().join(file)).unwrap();
        assert!(!bytes.contains(&b'\r'), "{doc_type}: LF line endings only");
        let content = String::from_utf8(bytes).unwrap();
        assert!(
            content.starts_with(&format!("---\ntype: {doc_type}\n---\n")),
            "{content}"
        );
        assert_only_prompts(&content);
        assert!(!content.contains("{{"), "no placeholders: {content}");
        let lines: Vec<&str> = content.lines().collect();
        for heading in headings {
            assert!(
                lines.contains(heading),
                "missing {heading:?} in:\n{content}"
            );
        }
    }
}

#[test]
fn project_template_overrides_the_architecture_builtin() {
    let template = "---\ntype: architecture\n---\n# Design\n\n## Components\n";
    let dir = typed("architecture", "# Design\n\n## Components\n");
    write(dir.path(), ".docsin/templates/architecture.md", template);
    assert_check(dir.path(), &[], &[]);
    let dir = typed("architecture", "# Architecture\n\ntext\n\n## Code map\n");
    write(dir.path(), ".docsin/templates/architecture.md", template);
    assert_check_unordered(
        dir.path(),
        &[
            "a.md:1:1: missing-section section `# Design` is missing",
            "a.md:1:1: missing-section section `## Components` is missing",
        ],
    );
}

// --- generated files are already formatted ---

#[test]
fn every_builtin_new_output_passes_fmt_check() {
    let cases: [(&str, &[&str]); 8] = [
        ("tutorial", &["title=T"]),
        ("how-to", &["goal=deploy"]),
        ("reference", &["title=R"]),
        ("explanation", &["title=E"]),
        ("readme", &["name=n"]),
        ("adr", &["number=1", "title=Use X"]),
        ("architecture", &[]),
        ("contributing", &[]),
    ];
    for (doc_type, sets) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut args = vec!["new", doc_type, "out.md"];
        for set in sets {
            args.extend(["--set", set]);
        }
        let (code, _, stderr) = docsin(dir.path(), &args);
        assert_eq!(code, Some(0), "{doc_type}, stderr: {stderr}");
        let (code, stdout, stderr) = docsin(dir.path(), &["fmt", "--check", "out.md"]);
        let content = fs::read_to_string(dir.path().join("out.md")).unwrap();
        assert_eq!(
            (code, stdout.as_str()),
            (Some(0), ""),
            "{doc_type} output is not formatted, stderr: {stderr}, content:\n{content}"
        );
    }
}

// --- flexible (default) checking of built-in types ---

const ORDERED_LIST_TYPES: [&str; 2] = ["tutorial", "how-to"];
const PARAGRAPH_TYPES: [&str; 6] = [
    "reference",
    "explanation",
    "readme",
    "architecture",
    "contributing",
    "adr",
];

const NO_H1: &str = "a.md:1:1: missing-section the doc has no top-level title (`# ...`)";

#[test]
fn flexible_tutorial_and_how_to_need_only_an_h1_and_an_ordered_list() {
    for doc_type in ORDERED_LIST_TYPES {
        for body in [
            "# Anything at all\n\n1. a\n",
            "# T\n\n## Whatever\n\n### Deeper\n\n1. a\n",
            "# T\n\n## Steps\n\n- a\n\n## Later\n\n1. a\n",
        ] {
            let dir = typed(doc_type, body);
            assert_check(dir.path(), &[], &[]);
        }
    }
}

#[test]
fn flexible_tutorial_and_how_to_without_an_ordered_list_are_reported_at_the_h1() {
    for doc_type in ORDERED_LIST_TYPES {
        let dir = typed(doc_type, "# T\n\ntext\n\n## Steps\n\n- a\n");
        assert_check(
            dir.path(),
            &[],
            &["a.md:4:1: missing-content the doc needs an ordered list below its title"],
        );
    }
}

#[test]
fn flexible_tutorial_and_how_to_without_an_h1_are_reported() {
    for doc_type in ORDERED_LIST_TYPES {
        let dir = typed(doc_type, "## Steps\n\n1. a\n");
        assert_check(dir.path(), &[], &[NO_H1]);
    }
}

#[test]
fn flexible_paragraph_types_need_only_an_h1_and_a_paragraph() {
    for doc_type in PARAGRAPH_TYPES {
        for body in [
            "# Anything at all\n\ntext\n",
            "# T\n\n## Whatever\n\n### Deeper\n\ntext\n",
        ] {
            let dir = typed(doc_type, body);
            let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
            assert_eq!(
                (code, stdout.as_str()),
                (Some(0), ""),
                "type {doc_type}, body {body:?}, stderr: {stderr}"
            );
        }
    }
}

#[test]
fn flexible_paragraph_types_without_a_paragraph_are_reported_at_the_h1() {
    for doc_type in PARAGRAPH_TYPES {
        let dir = typed(doc_type, "# T\n\n- a\n\n## Sub\n\n```\ncode\n```\n");
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(
            stdout, "a.md:4:1: missing-content the doc needs a paragraph below its title\n",
            "type {doc_type}, stderr: {stderr}"
        );
        assert_eq!(code, Some(1), "type {doc_type}");
    }
}

#[test]
fn flexible_paragraph_types_without_an_h1_are_reported() {
    for doc_type in PARAGRAPH_TYPES {
        let dir = typed(doc_type, "text\n\n## Sub\n\nmore\n");
        let (_, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(
            stdout,
            format!("{NO_H1}\n"),
            "type {doc_type}, stderr: {stderr}"
        );
    }
}

#[test]
fn flexible_mode_requires_no_other_sections_and_no_order() {
    let cases = [
        // Out of the full template's order, with its sections missing.
        (
            "how-to",
            "# Deploying\n\n## Troubleshooting\n\n## Steps\n\n1. a\n\n## Prerequisites\n",
        ),
        ("readme", "# n\n\ntext\n"),
        (
            "readme",
            "# n\n\ntext\n\n## Usage\n\nprose\n\n## Installation\n",
        ),
        ("adr", "# Use Rust\n\nWe will.\n"),
        ("architecture", "# Overview\n\ntext\n\n## Invariants\n"),
        (
            "contributing",
            "# How to help\n\ntext\n\n## Running tests\n\n## Development setup\n",
        ),
        (
            "tutorial",
            "# Learn\n\n1. a\n\n## Next steps\n\n## Before you start\n",
        ),
    ];
    for (doc_type, body) in cases {
        let dir = typed(doc_type, body);
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(
            (code, stdout.as_str()),
            (Some(0), ""),
            "type {doc_type}, body {body:?}, stderr: {stderr}"
        );
    }
}

#[test]
fn the_conforming_full_docs_also_pass_in_flexible_mode() {
    let cases = [
        ("tutorial", "# T\n\nintro\n\n## Steps\n\n1. a\n"),
        ("how-to", "# How to x\n\n## Steps\n\n1. a\n"),
        ("reference", "# R\n\ntext\n"),
        (
            "readme",
            "# n\n\ntext\n\n## Installation\n\n## Usage\n\n```sh\nx\n```\n",
        ),
        (
            "adr",
            "# 1. Use X\n\n## Status\n\nA\n\n## Context\n\nc\n\n## Decision\n\nd\n\n## Consequences\n\ne\n",
        ),
        ("contributing", CONTRIBUTING_OK),
    ];
    for (doc_type, body) in cases {
        let dir = typed(doc_type, body);
        assert_check(dir.path(), &[], &[]);
    }
}

// --- opting in to strict ---

#[test]
fn strict_true_applies_the_full_template_to_every_builtin_type() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", STRICT_ALL);
    write(
        dir.path(),
        "h.md",
        &format!("{}# Deploying\n\n1. a\n", fm("how-to")),
    );
    write(
        dir.path(),
        "r.md",
        &format!("{}# n\n\ntext\n", fm("readme")),
    );
    assert_check_unordered(
        dir.path(),
        &[
            "h.md:1:1: missing-section section `# How to {{goal}}` is missing",
            "h.md:1:1: missing-section section `## Steps` is missing",
            "r.md:1:1: missing-section section `## Installation` is missing",
            "r.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
}

#[test]
fn a_strict_list_applies_only_to_the_listed_types() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", "strict = [\"readme\"]\n");
    write(
        dir.path(),
        "r.md",
        &format!("{}# n\n\ntext\n", fm("readme")),
    );
    write(
        dir.path(),
        "h.md",
        &format!(
            "{}# Deploying\n\n## Troubleshooting\n\n1. a\n",
            fm("how-to")
        ),
    );
    assert_check_unordered(
        dir.path(),
        &[
            "r.md:1:1: missing-section section `## Installation` is missing",
            "r.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
}

#[test]
fn a_strict_list_with_several_types() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "docsin.toml",
        "strict = [\"readme\", \"adr\"]\n",
    );
    write(
        dir.path(),
        "r.md",
        &format!("{}# n\n\ntext\n", fm("readme")),
    );
    write(
        dir.path(),
        "d.md",
        &format!("{}# Use Rust\n\nok\n", fm("adr")),
    );
    write(
        dir.path(),
        "x.md",
        &format!("{}# X\n\nok\n", fm("reference")),
    );
    assert_check_unordered(
        dir.path(),
        &[
            "d.md:1:1: missing-section section `# {{number}}. {{title}}` is missing",
            "d.md:1:1: missing-section section `## Status` is missing",
            "d.md:1:1: missing-section section `## Context` is missing",
            "d.md:1:1: missing-section section `## Decision` is missing",
            "d.md:1:1: missing-section section `## Consequences` is missing",
            "r.md:1:1: missing-section section `## Installation` is missing",
            "r.md:1:1: missing-section section `## Usage` is missing",
        ],
    );
}

// --- project templates are always enforced as written ---

#[test]
fn project_templates_are_enforced_in_full_whatever_the_strict_setting() {
    let template = "---\ntype: how-to\n---\n# Guide\n\n## Do it <!-- requires: unordered-list -->\n\n## After\n";
    let body = "# Guide\n\n## After\n\n## Do it\n\n1. a\n";
    for config in [None, Some("strict = [\"readme\"]\n"), Some(STRICT_ALL)] {
        let dir = typed("how-to", body);
        write(dir.path(), ".docsin/templates/how-to.md", template);
        if let Some(config) = config {
            write(dir.path(), "docsin.toml", config);
        }
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        let mut got: Vec<&str> = stdout.lines().collect();
        got.sort_unstable();
        assert_eq!(
            got,
            [
                "a.md:8:1: missing-content section `## Do it` needs an unordered list",
                "a.md:8:1: section-order section `## Do it` should come before `## After`",
            ],
            "config {config:?}, stderr: {stderr}"
        );
        assert_eq!(code, Some(1), "config {config:?}");
    }
}

// --- suggestion prompts ---

/// Each built-in type with `--set` values for its placeholders, and the core
/// content a writer adds to satisfy flexible checking.
const NEW_CASES: [(&str, &[&str], &str); 8] = [
    ("tutorial", &["title=T"], "\n1. Do it\n"),
    ("how-to", &["goal=deploy"], "\n1. Do it\n"),
    ("reference", &["title=R"], "\nSome text.\n"),
    ("explanation", &["title=E"], "\nSome text.\n"),
    ("readme", &["name=n"], "\nSome text.\n"),
    ("adr", &["number=1", "title=Use X"], "\nSome text.\n"),
    ("architecture", &[], "\nSome text.\n"),
    ("contributing", &[], "\nSome text.\n"),
];

fn new_doc(dir: &Path, doc_type: &str, sets: &[&str], file: &str) -> String {
    let mut args = vec!["new", doc_type, file];
    for set in sets {
        args.extend(["--set", set]);
    }
    let (code, stdout, stderr) = docsin(dir, &args);
    assert_eq!(code, Some(0), "{doc_type}, stderr: {stderr}");
    assert_eq!(stdout, "");
    fs::read_to_string(dir.join(file)).unwrap()
}

#[test]
fn new_writes_suggestion_prompts_for_every_builtin_type() {
    for (doc_type, sets, _) in NEW_CASES {
        let dir = tempfile::tempdir().unwrap();
        let content = new_doc(dir.path(), doc_type, sets, "out.md");
        assert!(
            content
                .lines()
                .any(|l| l.trim_start().starts_with("<!-- docsin:")),
            "{doc_type}: no `<!-- docsin:` prompt in:\n{content}"
        );
        assert_only_prompts(&content);
        assert!(
            content.starts_with(&format!("---\ntype: {doc_type}\n---\n")),
            "{content}"
        );
    }
}

#[test]
fn generated_docs_pass_flexible_check_once_the_core_is_added_with_prompts_left_in() {
    for (doc_type, sets, core) in NEW_CASES {
        let dir = tempfile::tempdir().unwrap();
        let content = new_doc(dir.path(), doc_type, sets, "out.md");
        fs::write(dir.path().join("out.md"), format!("{content}{core}")).unwrap();
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_eq!(
            (code, stdout.as_str()),
            (Some(0), ""),
            "{doc_type}, stderr: {stderr}, content:\n{content}{core}"
        );
    }
}

#[test]
fn a_fresh_flexible_how_to_needs_only_an_ordered_list() {
    let dir = tempfile::tempdir().unwrap();
    let content = new_doc(dir.path(), "how-to", &[], "g.md");
    let h1 = content
        .lines()
        .position(|l| l.starts_with("# "))
        .expect("an H1")
        + 1;
    assert_check(
        dir.path(),
        &[],
        &[&format!(
            "g.md:{h1}:1: missing-content the doc needs an ordered list below its title"
        )],
    );
}

#[test]
fn prompts_are_never_findings_in_either_mode() {
    for strict in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        if strict {
            write(dir.path(), "docsin.toml", STRICT_ALL);
        }
        for (doc_type, sets, _) in NEW_CASES {
            new_doc(dir.path(), doc_type, sets, &format!("{doc_type}.md"));
        }
        let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
        assert_ne!(code, Some(2), "strict {strict}, stderr: {stderr}");
        for line in stdout.lines() {
            assert!(
                !line.contains("docsin:") && !line.contains("<!--"),
                "strict {strict}: a prompt surfaced as a finding: {line}"
            );
            let (_, rest) = line.split_once(": ").unwrap();
            assert!(
                rest.starts_with("missing-content ") || rest.starts_with("missing-section "),
                "strict {strict}: unexpected finding about a fresh doc: {line}"
            );
        }
    }
}

#[test]
fn a_prompt_does_not_count_as_a_paragraph() {
    let dir = typed("reference", "# R\n\n<!-- docsin: say what this is -->\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:4:1: missing-content the doc needs a paragraph below its title"],
    );
}

#[test]
fn hand_written_prompts_in_a_project_typed_doc_are_not_findings() {
    let dir = typed(
        "memo",
        "# Memo\n\n<!-- docsin: who is this for? -->\n\ntext\n\n## Notes\n\n<!-- docsin: anything else -->\n",
    );
    write(
        dir.path(),
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# Memo <!-- requires: paragraph -->\n\n## Notes <!-- optional -->\n",
    );
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn flexible_content_counts_only_below_the_first_title() {
    let dir = typed("reference", "Intro text above the title.\n\n# T\n\n- a\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content the doc needs a paragraph below its title"],
    );
    let dir = typed("how-to", "1. a list above the title\n\n# T\n\ntext\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:6:1: missing-content the doc needs an ordered list below its title"],
    );
}
