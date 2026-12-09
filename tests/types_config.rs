//! How a doc gets its type: front matter, the `[types]` table of
//! `docsin.toml`, and conventional defaults.
//!
//! These tests are about typing, not structure, so they use the flexible
//! built-in checks (the default) as a probe: a doc holding only an H1 is
//! clean when untyped, `needs an ordered list` as a how-to, and `needs a
//! paragraph` as a readme, contributing, architecture, adr or reference doc.
//! Full-template (strict) behavior is covered in `strict.rs`.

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
fn assert_findings(cwd: &Path, args: &[&str], expected: &[&str]) {
    let (code, stdout, stderr) = run(cwd, args);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(code, Some(want_code), "args {args:?}, stderr: {stderr}");
}

/// Like `assert_findings` with no args, ignoring the order of findings.
#[track_caller]
fn assert_findings_unordered(cwd: &Path, expected: &[String]) {
    let (code, stdout, stderr) = run(cwd, &[]);
    let mut got: Vec<&str> = stdout.lines().collect();
    got.sort_unstable();
    let mut want: Vec<&str> = expected.iter().map(String::as_str).collect();
    want.sort_unstable();
    assert_eq!(got, want, "stderr: {stderr}");
    assert_eq!(
        code,
        Some(i32::from(!expected.is_empty())),
        "stderr: {stderr}"
    );
}

/// Exit 2 with empty stdout; returns stderr for further assertions.
#[track_caller]
fn assert_tool_error(cwd: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = run(cwd, args);
    assert_eq!(code, Some(2), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    stderr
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

/// A temp dir holding `docsin.toml` with the given content.
fn project(config: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docsin.toml", config);
    dir
}

/// The probe: an H1 and nothing else, no front matter.
const TITLE_ONLY: &str = "# X\n";
/// A flexible how-to that conforms: an H1 and an ordered list.
const GOOD_HOW_TO: &str = "# How to x\n\n1. a\n";

/// The finding for a probe typed as how-to (or tutorial), at `line`.
fn needs_list_at(path: &str, line: usize) -> String {
    format!("{path}:{line}:1: missing-content the doc needs an ordered list below its title")
}

/// The finding for a probe typed as a paragraph type, at `line`.
fn needs_paragraph_at(path: &str, line: usize) -> String {
    format!("{path}:{line}:1: missing-content the doc needs a paragraph below its title")
}

fn needs_list(path: &str) -> String {
    needs_list_at(path, 1)
}

fn needs_paragraph(path: &str) -> String {
    needs_paragraph_at(path, 1)
}

// --- matching ---

#[test]
fn a_mapped_doc_is_checked_like_a_front_matter_typed_doc() {
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("a.md")]);
    write(dir.path(), "a.md", GOOD_HOW_TO);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn unmapped_docs_get_no_structure_checks() {
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "b.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn without_a_types_table_nothing_changes() {
    let dir = project("exclude = []\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn a_root_only_pattern_does_not_match_a_nested_file_of_the_same_name() {
    let dir = project("[types]\n\"README.md\" = \"readme\"\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    write(dir.path(), "sub/README.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_paragraph("README.md")]);
}

#[test]
fn double_star_crosses_directories_and_matches_zero_of_them() {
    let dir = project("[types]\n\"**/README.md\" = \"readme\"\n");
    let paths = ["README.md", "sub/README.md", "a/b/README.md"];
    for path in paths {
        write(dir.path(), path, TITLE_ONLY);
    }
    let expected: Vec<String> = paths.into_iter().map(needs_paragraph).collect();
    assert_findings_unordered(dir.path(), &expected);
}

#[test]
fn single_star_does_not_cross_a_slash_and_patterns_are_anchored() {
    let dir = project("[types]\n\"docs/*.md\" = \"how-to\"\n");
    write(dir.path(), "docs/a.md", TITLE_ONLY);
    write(dir.path(), "docs/deep/b.md", TITLE_ONLY);
    write(dir.path(), "x/docs/c.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("docs/a.md")]);
}

#[test]
fn nested_glob_maps_every_matching_file() {
    let dir = project("[types]\n\"docs/guides/**/*.md\" = \"how-to\"\n");
    write(dir.path(), "docs/guides/a.md", TITLE_ONLY);
    write(dir.path(), "docs/guides/x/y/b.md", TITLE_ONLY);
    write(dir.path(), "docs/other.md", TITLE_ONLY);
    assert_findings(
        dir.path(),
        &[],
        &[
            &needs_list("docs/guides/a.md"),
            &needs_list("docs/guides/x/y/b.md"),
        ],
    );
}

#[test]
fn the_last_matching_pattern_wins() {
    let dir = project("[types]\n\"**/*.md\" = \"readme\"\n\"docs/*.md\" = \"how-to\"\n");
    write(dir.path(), "docs/a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("docs/a.md")]);

    // Reversed order: the broader pattern comes last and wins.
    let dir = project("[types]\n\"docs/*.md\" = \"how-to\"\n\"**/*.md\" = \"readme\"\n");
    write(dir.path(), "docs/a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_paragraph("docs/a.md")]);
}

// --- front matter and other opt-ins ---

#[test]
fn a_front_matter_type_overrides_the_mapping() {
    let dir = project("[types]\n\"a.md\" = \"readme\"\n");
    // Clean as a how-to; as a readme it would need a paragraph.
    write(
        dir.path(),
        "a.md",
        &format!("---\ntype: how-to\n---\n{GOOD_HOW_TO}"),
    );
    assert_findings(dir.path(), &[], &[]);
    write(dir.path(), "a.md", "---\ntype: how-to\n---\n# How to x\n");
    assert_findings(dir.path(), &[], &[&needs_list_at("a.md", 4)]);
}

#[test]
fn a_front_matter_without_type_falls_back_to_the_mapping() {
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", "---\ntitle: x\n---\n# How to x\n");
    assert_findings(dir.path(), &[], &[&needs_list_at("a.md", 4)]);
}

#[test]
fn a_mapping_can_name_a_project_template() {
    let dir = project("[types]\n\"ops/*.md\" = \"runbook\"\n");
    write(
        dir.path(),
        ".docsin/templates/runbook.md",
        "---\ntype: runbook\n---\n# Runbook {{service}}\n\n## Rollback\n",
    );
    write(dir.path(), "ops/api.md", "# Runbook api\n");
    write(dir.path(), "ops/ok.md", "# Runbook db\n\n## Rollback\n");
    assert_findings(
        dir.path(),
        &[],
        &["ops/api.md:1:1: missing-section section `## Rollback` is missing"],
    );
}

#[test]
fn excluded_docs_are_not_checked_even_when_mapped() {
    let dir = project("exclude = [\"drafts/\"]\n\n[types]\n\"**/*.md\" = \"how-to\"\n");
    write(dir.path(), "drafts/a.md", TITLE_ONLY);
    write(dir.path(), "b.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("b.md")]);
}

#[test]
fn explicitly_passed_docs_are_typed_by_the_mapping() {
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    write(dir.path(), "b.md", TITLE_ONLY);
    assert_findings(dir.path(), &["a.md"], &[&needs_list("a.md")]);
    assert_findings(dir.path(), &["b.md"], &[]);
}

#[test]
fn mapped_findings_appear_in_json_output() {
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    let (code, stdout, stderr) = run(dir.path(), &["--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.contains("\"missing-content\""), "{stdout}");
}

#[test]
fn docsin_new_is_unaffected_by_the_types_table() {
    let dir = project("[types]\n\"**/*.md\" = \"nonexistent\"\n");
    let (code, _, stderr) = docsin_new(dir.path());
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(dir.path().join("x.md").exists());
}

fn docsin_new(cwd: &Path) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .args(["new", "how-to", "x.md"])
        .output()
        .expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// --- subdirectories ---

#[test]
fn patterns_are_relative_to_the_boundary_when_run_from_a_subdirectory() {
    let repo = project("[types]\n\"docs/*.md\" = \"how-to\"\n");
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "docs/a.md", TITLE_ONLY);
    write(repo.path(), "other.md", TITLE_ONLY);
    // Output paths are cwd-relative; the pattern still matches `docs/a.md`.
    assert_findings(&repo.path().join("docs"), &[], &[&needs_list("a.md")]);
}

#[test]
fn a_subdirectory_relative_pattern_does_not_match_from_inside_it() {
    let repo = project("[types]\n\"a.md\" = \"how-to\"\n");
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "docs/a.md", TITLE_ONLY);
    // `a.md` is anchored at the boundary, so `docs/a.md` is not mapped.
    assert_findings(&repo.path().join("docs"), &[], &[]);
}

// --- config errors ---

#[test]
fn a_type_without_a_template_is_a_tool_error_naming_type_and_pattern() {
    let dir = project("[types]\n\"docs/*.md\" = \"nonexistent\"\n");
    write(dir.path(), "a.md", "# A\n");
    let stderr = assert_tool_error(dir.path(), &[]);
    assert!(stderr.contains("nonexistent"), "{stderr}");
    assert!(stderr.contains("docs/*.md"), "{stderr}");
}

#[test]
fn a_type_defined_only_by_a_project_template_is_valid() {
    let dir = project("[types]\n\"a.md\" = \"runbook\"\n");
    write(
        dir.path(),
        ".docsin/templates/runbook.md",
        "---\ntype: runbook\n---\n# Runbook\n",
    );
    write(dir.path(), "a.md", "# Runbook\n");
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn an_invalid_glob_is_a_tool_error() {
    let dir = project("[types]\n\"docs/[*.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", "# A\n");
    let stderr = assert_tool_error(dir.path(), &[]);
    assert!(stderr.contains("docs/[*.md"), "{stderr}");
}

#[test]
fn a_non_string_value_is_a_tool_error() {
    for config in [
        "[types]\n\"a.md\" = 1\n",
        "[types]\n\"a.md\" = [\"how-to\"]\n",
        "[types]\n\"a.md\" = true\n",
    ] {
        let dir = project(config);
        write(dir.path(), "a.md", "# A\n");
        assert_tool_error(dir.path(), &[]);
    }
}

#[test]
fn types_that_is_not_a_table_is_a_tool_error() {
    for config in ["types = \"how-to\"\n", "types = [\"a.md\"]\n"] {
        let dir = project(config);
        write(dir.path(), "a.md", "# A\n");
        assert_tool_error(dir.path(), &[]);
    }
}

#[test]
fn config_errors_are_reported_even_without_any_mapped_doc() {
    let dir = project("[types]\n\"zzz.md\" = \"nonexistent\"\n");
    write(dir.path(), "a.md", "# A\n");
    assert_tool_error(dir.path(), &[]);
}

// --- conventional defaults ---

/// The given files, each holding the probe, with no `docsin.toml`.
fn bare(files: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        write(dir.path(), file, TITLE_ONLY);
    }
    dir
}

#[test]
fn root_readme_is_a_readme_without_any_config() {
    let dir = bare(&["README.md"]);
    assert_findings(dir.path(), &[], &[&needs_paragraph("README.md")]);
}

#[test]
fn root_contributing_is_typed_without_any_config() {
    let dir = bare(&["CONTRIBUTING.md"]);
    assert_findings(dir.path(), &[], &[&needs_paragraph("CONTRIBUTING.md")]);
}

#[test]
fn root_architecture_is_typed_without_any_config() {
    let dir = bare(&["ARCHITECTURE.md"]);
    assert_findings(dir.path(), &[], &[&needs_paragraph("ARCHITECTURE.md")]);
}

#[test]
fn adr_directories_are_typed_without_any_config() {
    let dir = bare(&["docs/adr/0001-x.md", "doc/adr/0002-y.md"]);
    assert_findings_unordered(
        dir.path(),
        &[
            needs_paragraph("docs/adr/0001-x.md"),
            needs_paragraph("doc/adr/0002-y.md"),
        ],
    );
}

#[test]
fn a_conforming_default_typed_doc_is_clean() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/adr/0001-x.md", "# 1. X\n\ntext\n");
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn defaults_apply_with_a_docsin_toml_that_has_no_types() {
    let dir = project("exclude = [\"vendor/\"]\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_paragraph("README.md")]);
}

#[test]
fn defaults_match_only_the_exact_root_paths() {
    let dir = bare(&[
        "sub/README.md",
        "packages/x/README.md",
        "sub/CONTRIBUTING.md",
        "sub/ARCHITECTURE.md",
        "docs/adr/sub/x.md",
        "docs/adr.md",
        "adr/0001.md",
        "docs/other/0001.md",
    ]);
    assert_findings(dir.path(), &[], &[]);
}

/// Different-case names are different files only on case-sensitive disks.
#[cfg(target_os = "linux")]
#[test]
fn default_names_are_case_sensitive() {
    let dir = bare(&[
        "readme.md",
        "Readme.md",
        "contributing.md",
        "Architecture.md",
    ]);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn a_nested_readme_is_untyped_next_to_a_typed_root_readme() {
    let dir = bare(&["README.md", "sub/README.md"]);
    assert_findings(dir.path(), &[], &[&needs_paragraph("README.md")]);
}

#[test]
fn a_front_matter_type_beats_the_default() {
    let dir = tempfile::tempdir().unwrap();
    // Clean as a how-to; as a readme it would need a paragraph.
    write(
        dir.path(),
        "README.md",
        &format!("---\ntype: how-to\n---\n{GOOD_HOW_TO}"),
    );
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn a_types_mapping_beats_the_default() {
    let dir = project("[types]\n\"README.md\" = \"how-to\"\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("README.md")]);
}

#[test]
fn none_disables_a_default() {
    let dir = project("[types]\n\"README.md\" = \"none\"\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    write(dir.path(), "CONTRIBUTING.md", TITLE_ONLY);
    // Only the README default is turned off.
    assert_findings(dir.path(), &[], &[&needs_paragraph("CONTRIBUTING.md")]);
}

#[test]
fn none_opts_out_a_subtree_of_a_broader_mapping() {
    let dir =
        project("[types]\n\"docs/**/*.md\" = \"how-to\"\n\"docs/legacy/**/*.md\" = \"none\"\n");
    write(dir.path(), "docs/a.md", TITLE_ONLY);
    write(dir.path(), "docs/legacy/old/b.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("docs/a.md")]);
}

#[test]
fn none_opts_a_subtree_out_of_the_adr_default() {
    let dir = project("[types]\n\"docs/adr/*.md\" = \"none\"\n");
    write(dir.path(), "docs/adr/0001-x.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn front_matter_type_none_means_untyped() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "README.md", "---\ntype: none\n---\n# X\n");
    assert_findings(dir.path(), &[], &[]);
    // It also beats an explicit mapping.
    let dir = project("[types]\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", "---\ntype: none\n---\n# How to x\n");
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn docs_outside_the_boundary_are_never_mapped() {
    let outer = tempfile::tempdir().unwrap();
    let repo = outer.path().join("repo");
    fs::create_dir(&repo).unwrap();
    if !git_init(&repo) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(
        &repo,
        "docsin.toml",
        "[types]\n\"**/README.md\" = \"readme\"\n",
    );
    write(outer.path(), "other/README.md", TITLE_ONLY);
    assert_findings(&repo, &["../other/README.md"], &[]);
}

#[test]
fn types_follow_file_order_even_when_keys_are_not_alphabetical() {
    let tree = |config: &str| {
        let dir = project(config);
        write(dir.path(), "z/a.md", TITLE_ONLY);
        write(dir.path(), "z/b.md", TITLE_ONLY);
        dir
    };
    // The narrower `none` comes last, so it wins for `z/a.md` only.
    let dir = tree("[types]\n\"z/**\" = \"how-to\"\n\"z/a.md\" = \"none\"\n");
    assert_findings(dir.path(), &[], &[&needs_list("z/b.md")]);
    // Reversed: the broad pattern comes last and types both.
    let dir = tree("[types]\n\"z/a.md\" = \"none\"\n\"z/**\" = \"how-to\"\n");
    assert_findings(
        dir.path(),
        &[],
        &[&needs_list("z/a.md"), &needs_list("z/b.md")],
    );
}

#[test]
fn a_later_mapping_can_re_enable_after_none() {
    let dir = project("[types]\n\"**/*.md\" = \"none\"\n\"a.md\" = \"how-to\"\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    write(dir.path(), "b.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("a.md")]);
}

#[test]
fn none_is_not_reported_as_an_unknown_type() {
    let dir = project("[types]\n\"a.md\" = \"none\"\n");
    write(dir.path(), "a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn conventions_false_disables_every_default() {
    let dir = project("conventions = false\n");
    for file in [
        "README.md",
        "CONTRIBUTING.md",
        "ARCHITECTURE.md",
        "docs/adr/0001-x.md",
        "doc/adr/0002-y.md",
    ] {
        write(dir.path(), file, TITLE_ONLY);
    }
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn conventions_false_still_applies_explicit_types() {
    let dir = project("conventions = false\n\n[types]\n\"docs/*.md\" = \"how-to\"\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    write(dir.path(), "docs/a.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_list("docs/a.md")]);
}

#[test]
fn conventions_true_keeps_the_defaults() {
    let dir = project("conventions = true\n");
    write(dir.path(), "README.md", TITLE_ONLY);
    assert_findings(dir.path(), &[], &[&needs_paragraph("README.md")]);
}

#[test]
fn a_non_boolean_conventions_value_is_a_tool_error() {
    for config in [
        "conventions = \"false\"\n",
        "conventions = 0\n",
        "conventions = [\"README.md\"]\n",
    ] {
        let dir = project(config);
        write(dir.path(), "a.md", "# A\n");
        assert_tool_error(dir.path(), &[]);
    }
}

/// Project templates are always checked strictly, even without `strict`.
#[test]
fn a_project_template_overrides_the_built_in_for_a_default_doc() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        ".docsin/templates/readme.md",
        "---\ntype: readme\n---\n# {{name}}\n\n## Overview\n",
    );
    write(
        dir.path(),
        "README.md",
        "# X\n\n## Installation\n\n## Usage\n",
    );
    // The built-in's checks no longer apply; the project's do.
    assert_findings(
        dir.path(),
        &[],
        &["README.md:1:1: missing-section section `## Overview` is missing"],
    );
}

#[test]
fn defaults_work_from_a_subdirectory_with_cwd_relative_output() {
    let repo = tempfile::tempdir().unwrap();
    if !git_init(repo.path()) {
        eprintln!("skipped: git is not available");
        return;
    }
    write(repo.path(), "README.md", TITLE_ONLY);
    write(repo.path(), "docs/adr/0001-x.md", "# 1. X\n");
    // The root README is outside `docs/`, so it is not checked from there.
    assert_findings(
        &repo.path().join("docs"),
        &[],
        &[&needs_paragraph("adr/0001-x.md")],
    );
}
