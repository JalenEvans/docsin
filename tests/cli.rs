//! CLI contract tests for `docsin check`.
//!
//! Message formats (the implementation must match these exactly):
//!
//! - `missing-target`: ``link target `{dest}` does not exist``
//!   `{dest}` is the link destination as parsed from Markdown: not
//!   percent-decoded, with any `?query` and `#fragment` kept. For
//!   reference-style links it is the destination from the definition.
//!   Images use the same message.
//! - `missing-anchor`: ``anchor `#{fragment}` not found in `{path}` ``
//!   (no trailing space). `{path}` is the target file's printed path
//!   (relative to cwd), which for `#frag` links is the containing file.
//!
//! Line and column are 1-based, columns count characters, and both point at
//! the opening `[`, `!` or `<` of the link at its use site.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use tempfile::TempDir;

/// A private copy of a fixture tree, so that this repository's `docsin.toml`
/// and `.gitignore` files cannot affect the test.
struct Fixture(TempDir);

impl std::ops::Deref for Fixture {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.0.path()
    }
}

fn fixture(name: &str) -> Fixture {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let copy = tempdir();
    copy_tree(&source, copy.path());
    Fixture(copy)
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&target).unwrap();
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn docsin(cwd: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_docsin"));
    cmd.current_dir(cwd).arg("check");
    cmd
}

fn run(cmd: &mut Command) -> (Option<i32>, String, String) {
    let out = cmd.output().expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout is not UTF-8"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Asserts the exact human output, and the exit code it implies.
#[track_caller]
fn assert_findings(cwd: &Path, args: &[&str], expected: &[String]) {
    let (code, stdout, stderr) = run(docsin(cwd).args(args));
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    let want_code = i32::from(!expected.is_empty());
    assert_eq!(code, Some(want_code), "args {args:?}, stderr: {stderr}");
}

#[track_caller]
fn assert_tool_error(cwd: &Path, args: &[&str]) {
    let (code, stdout, stderr) = run(docsin(cwd).args(args));
    assert_eq!(code, Some(2), "args {args:?}, stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
}

fn target(path: &str, line: usize, col: usize, dest: &str) -> String {
    format!("{path}:{line}:{col}: missing-target link target `{dest}` does not exist")
}

fn anchor(path: &str, line: usize, col: usize, frag: &str, file: &str) -> String {
    format!("{path}:{line}:{col}: missing-anchor anchor `#{frag}` not found in `{file}`")
}

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn tempdir() -> TempDir {
    tempfile::tempdir().unwrap()
}

/// Removes insignificant JSON whitespace so layout is not part of the contract.
fn compact_json(json: &str) -> String {
    let mut out = String::new();
    let (mut in_string, mut escaped) = (false, false);
    for c in json.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c.is_ascii_whitespace() {
            continue;
        } else if c == '"' {
            in_string = true;
        }
        out.push(c);
    }
    out
}

// --- clean runs and output formats ---

#[test]
fn clean_tree_exits_zero_with_no_output() {
    assert_findings(&fixture("clean"), &[], &[]);
}

#[test]
fn clean_tree_json_is_an_empty_array() {
    let (code, stdout, _) = run(docsin(&fixture("clean")).args(["--format", "json"]));
    assert_eq!(compact_json(&stdout), "[]");
    assert_eq!(code, Some(0));
}

#[test]
fn json_findings_have_ordered_keys() {
    let (code, stdout, _) = run(docsin(&fixture("anchors")).args(["--format", "json", "index.md"]));
    let want = concat!(
        r#"[{"path":"index.md","line":3,"column":14,"rule":"missing-anchor","message":"anchor `#nope` not found in `index.md`"},"#,
        r#"{"path":"index.md","line":4,"column":36,"rule":"missing-anchor","message":"anchor `#absent` not found in `sub/page.markdown`"},"#,
        r#"{"path":"index.md","line":6,"column":1,"rule":"missing-target","message":"link target `gone.md#top` does not exist"},"#,
        r#"{"path":"index.md","line":7,"column":1,"rule":"missing-anchor","message":"anchor `#Top` not found in `index.md`"}]"#,
    );
    assert_eq!(compact_json(&stdout), want);
    assert_eq!(code, Some(1));
}

#[test]
fn json_strings_are_escaped() {
    let (code, stdout, _) = run(docsin(&fixture("json-escape")).args(["--format", "json"]));
    let want = r#"[{"path":"index.md","line":1,"column":1,"rule":"missing-target","message":"link target `a\"b.md` does not exist"}]"#;
    assert_eq!(compact_json(&stdout), want);
    assert_eq!(code, Some(1));
}

// --- missing-target ---

#[test]
fn missing_links_images_and_directories_are_reported() {
    assert_findings(
        &fixture("missing-target"),
        &[],
        &[
            target("README.md", 3, 25, "gone.md"),
            target("README.md", 4, 23, "img/nope.png"),
            target("README.md", 5, 32, "nodir/"),
            target("README.md", 6, 24, "/nope.md"),
            target("docs/guide.md", 2, 1, "../docs/nothere.md"),
            target("docs/guide.md", 2, 27, "docs/guide.md"),
        ],
    );
}

#[test]
fn destinations_are_percent_decoded_and_query_stripped() {
    assert_findings(
        &fixture("percent"),
        &[],
        &[
            target("index.md", 2, 1, "my%20gone.md"),
            target("index.md", 3, 1, "gone.md?x=1#y"),
        ],
    );
}

#[test]
fn uri_schemes_and_protocol_relative_links_are_ignored() {
    assert_findings(
        &fixture("schemes"),
        &[],
        &[target("index.md", 5, 1, "sentinel.md")],
    );
}

#[test]
fn links_inside_code_are_ignored() {
    assert_findings(
        &fixture("code"),
        &[],
        &[target("index.md", 11, 1, "sentinel.md")],
    );
}

#[test]
fn reference_links_are_reported_at_the_use_site() {
    assert_findings(
        &fixture("reference"),
        &[],
        &[
            target("index.md", 1, 5, "gone-one.md"),
            target("index.md", 1, 18, "gone-two.md"),
            target("index.md", 1, 30, "gone-three.md"),
            target("index.md", 2, 1, "gone.png"),
        ],
    );
}

#[test]
fn target_existence_is_case_sensitive() {
    assert_findings(
        &fixture("case"),
        &[],
        &[
            target("index.md", 1, 1, "readme.md"),
            target("index.md", 2, 1, "Docs/Guide.md"),
            target("index.md", 3, 1, "docs/guide.md#intro"),
        ],
    );
}

// --- missing-anchor ---

#[test]
fn heading_slugs_follow_github_rules() {
    let missing = |line, frag| anchor("index.md", line, 1, frag, "target.md");
    assert_findings(
        &fixture("slugs"),
        &[],
        &[
            missing(20, "Hello-World"),
            missing(21, "fenced"),
            missing(22, "dup-3"),
            missing(23, "foo-3"),
            missing(24, "ship-it"),
            missing(25, "foo-1-1"),
        ],
    );
}

#[test]
fn anchors_are_checked_in_same_and_other_markdown_files() {
    assert_findings(
        &fixture("anchors"),
        &[],
        &[
            anchor("index.md", 3, 14, "nope", "index.md"),
            anchor("index.md", 4, 36, "absent", "sub/page.markdown"),
            target("index.md", 6, 1, "gone.md#top"),
            anchor("index.md", 7, 1, "Top", "index.md"),
            anchor("sub/page.markdown", 3, 1, "nah", "index.md"),
        ],
    );
}

// --- positions ---

#[test]
fn columns_count_characters() {
    assert_findings(
        &fixture("columns"),
        &[],
        &[
            target("index.md", 1, 9, "gone.md"),
            target("index.md", 2, 8, "g.png"),
            target("index.md", 3, 9, "q.md"),
            target("index.md", 4, 3, "t.md"),
            target("index.md", 5, 1, "out.md"),
            target("index.md", 5, 2, "in.png"),
            target("index.md", 7, 8, "s.md"),
        ],
    );
}

#[test]
fn crlf_files_have_correct_positions_and_slugs() {
    let dir = tempdir();
    write(
        dir.path(),
        "index.md",
        "# Title\r\n\r\nSetext\r\n------\r\n\r\n[a](#title) [b](#setext)\r\né [c](gone.md)\r\n",
    );
    assert_findings(dir.path(), &[], &[target("index.md", 7, 3, "gone.md")]);
}

// --- discovery and ordering ---

fn order_expected() -> Vec<String> {
    [
        ("Z.md", 1, 1),
        ("a-b.md", 1, 1),
        ("a.md", 2, 1),
        ("a.md", 2, 14),
        ("a.md", 10, 1),
        ("a/b.md", 1, 1),
    ]
    .map(|(path, line, col)| target(path, line, col, "gone.md"))
    .to_vec()
}

#[test]
fn findings_are_sorted_by_printed_path_line_and_column() {
    assert_findings(&fixture("order"), &[], &order_expected());
}

#[test]
fn overlapping_inputs_are_deduplicated_and_normalized() {
    assert_findings(
        &fixture("order"),
        &["./a/b.md", "a", ".", "./a.md", "a.md"],
        &order_expected(),
    );
}

#[test]
fn explicit_paths_limit_the_check_and_print_relative_to_cwd() {
    assert_findings(
        &fixture("order"),
        &["./a/", "./Z.md"],
        &[
            target("Z.md", 1, 1, "gone.md"),
            target("a/b.md", 1, 1, "gone.md"),
        ],
    );
}

#[test]
fn only_markdown_extensions_are_discovered() {
    let dir = tempdir();
    for name in ["a.md", "b.markdown", "c.txt", "d.mdx", "md"] {
        write(dir.path(), name, "[x](gone)\n");
    }
    assert_findings(
        dir.path(),
        &[],
        &[
            target("a.md", 1, 1, "gone"),
            target("b.markdown", 1, 1, "gone"),
        ],
    );
}

fn ignore_tree() -> TempDir {
    let dir = tempdir();
    let root = dir.path();
    write(root, ".gitignore", "skipped.md\nvendor/\n");
    write(root, "sub/.gitignore", "local.md\n");
    for name in [
        "kept.md",
        "skipped.md",
        "vendor/dep.md",
        "sub/kept.md",
        "sub/local.md",
        ".hidden.md",
        ".config/inner.md",
    ] {
        write(root, name, "[x](gone)\n");
    }
    dir
}

#[test]
fn gitignored_and_hidden_files_are_skipped_outside_a_git_repo() {
    let dir = ignore_tree();
    assert_findings(
        dir.path(),
        &[],
        &[
            target("kept.md", 1, 1, "gone"),
            target("sub/kept.md", 1, 1, "gone"),
        ],
    );
}

#[test]
fn explicitly_passed_ignored_markdown_is_still_checked() {
    let dir = ignore_tree();
    assert_findings(
        dir.path(),
        &["skipped.md", "vendor/dep.md"],
        &[
            target("skipped.md", 1, 1, "gone"),
            target("vendor/dep.md", 1, 1, "gone"),
        ],
    );
}

#[test]
fn global_git_excludes_are_not_applied() {
    let home = tempdir();
    write(home.path(), "global-ignore", "*.md\n");
    write(home.path(), "git/ignore", "*.md\n");
    // git config treats `\` as an escape, so the path is written with `/`.
    let excludes = home
        .path()
        .join("global-ignore")
        .to_str()
        .unwrap()
        .replace('\\', "/");
    write(
        home.path(),
        ".gitconfig",
        format!("[core]\n\texcludesFile = {excludes}\n"),
    );
    let dir = tempdir();
    write(dir.path(), "a.md", "[x](gone)\n");

    let (code, stdout, stderr) = run(docsin(dir.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("XDG_CONFIG_HOME", home.path()));
    assert_eq!(
        stdout,
        format!("{}\n", target("a.md", 1, 1, "gone")),
        "stderr: {stderr}"
    );
    assert_eq!(code, Some(1));
}

// --- exit code 2 ---

#[test]
fn nonexistent_path_is_a_tool_error() {
    let cwd = fixture("order");
    assert_tool_error(&cwd, &["nope.md"]);
    // A valid path with findings must not produce partial output.
    assert_tool_error(&cwd, &["a.md", "nope.md"]);
}

#[test]
fn explicit_non_markdown_file_is_a_tool_error() {
    assert_tool_error(&fixture("anchors"), &["index.md", "notes.txt"]);
}

#[test]
fn unknown_format_and_flag_are_tool_errors() {
    let cwd = fixture("clean");
    assert_tool_error(&cwd, &["--format", "xml"]);
    assert_tool_error(&cwd, &["--nope"]);
}

#[test]
fn invalid_utf8_is_a_tool_error() {
    let dir = tempdir();
    write(dir.path(), "a.md", "[x](gone)\n");
    write(dir.path(), "b.md", b"ok\n\xff\xfe\n");
    assert_tool_error(dir.path(), &[]);
    assert_tool_error(dir.path(), &["--format", "json"]);
}

#[cfg(unix)]
#[test]
fn unreadable_file_is_a_tool_error() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir();
    write(dir.path(), "a.md", "[x](gone)\n");
    write(dir.path(), "locked.md", "secret\n");
    let locked = dir.path().join("locked.md");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Permission bits do not restrict root.
    if fs::read(&locked).is_ok() {
        return;
    }
    assert_tool_error(dir.path(), &[]);
}

/// A backslash is not a path separator in a Markdown link, on any OS.
#[test]
fn backslash_in_a_link_target_is_not_a_path_separator() {
    let dir = tempdir();
    write(dir.path(), "sub/file.md", "text\n");
    write(dir.path(), "a.md", "[x](sub\\file.md)\n");
    assert_findings(
        dir.path(),
        &["a.md"],
        &[target("a.md", 1, 1, "sub\\file.md")],
    );
}

// --- ignore rule boundaries ---

/// `outer/.gitignore` ignores all Markdown; the project is `outer/proj`.
fn nested_project() -> (TempDir, PathBuf) {
    let outer = tempdir();
    write(outer.path(), ".gitignore", "*.md\n");
    write(outer.path(), "proj/a.md", "[x](gone)\n");
    let proj = outer.path().join("proj");
    (outer, proj)
}

#[test]
fn gitignore_above_the_working_directory_is_not_applied_outside_a_repo() {
    let (_outer, proj) = nested_project();
    assert_findings(&proj, &[], &[target("a.md", 1, 1, "gone")]);
}

#[test]
fn gitignore_above_the_repository_root_is_not_applied() {
    let (_outer, proj) = nested_project();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&proj)
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return;
    }
    assert_findings(&proj, &[], &[target("a.md", 1, 1, "gone")]);
}

#[test]
fn working_directory_gitignore_applies_to_relative_walk_roots() {
    let dir = tempdir();
    write(dir.path(), ".gitignore", "sub/x.md\n");
    write(dir.path(), "sub/x.md", "[x](gone)\n");
    write(dir.path(), "sub/y.md", "[x](gone)\n");
    assert_findings(dir.path(), &["sub"], &[target("sub/y.md", 1, 1, "gone")]);
}

/// Initializes a repository in a new temp dir, or `None` without git.
fn git_repo() -> Option<TempDir> {
    let dir = tempdir();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(dir.path())
        .status();
    if !init.is_ok_and(|status| status.success()) {
        eprintln!("skipped: git is not available");
        return None;
    }
    Some(dir)
}

#[test]
fn deeper_gitignore_negation_wins_regardless_of_cwd() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), ".gitignore", "*.md\n");
    write(repo.path(), "docs/.gitignore", "!keep.md\n");
    write(repo.path(), "docs/keep.md", "[x](gone)\n");
    assert_findings(repo.path(), &[], &[target("docs/keep.md", 1, 1, "gone")]);
    assert_findings(
        &repo.path().join("docs"),
        &[],
        &[target("keep.md", 1, 1, "gone")],
    );
}

#[test]
fn repository_root_gitignore_applies_from_a_subdirectory() {
    let Some(repo) = git_repo() else { return };
    write(repo.path(), ".gitignore", "docs/x.md\n");
    write(repo.path(), "docs/x.md", "[x](gone)\n");
    write(repo.path(), "docs/y.md", "[x](gone)\n");
    assert_findings(
        &repo.path().join("docs"),
        &[],
        &[target("y.md", 1, 1, "gone")],
    );
}

// --- byte order mark ---

#[test]
fn byte_order_mark_does_not_hide_the_first_heading() {
    let dir = tempdir();
    write(dir.path(), "bom.md", "\u{feff}# Title\n");
    write(dir.path(), "index.md", "[a](bom.md#title)\n");
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn byte_order_mark_does_not_shift_columns() {
    let dir = tempdir();
    write(dir.path(), "a.md", "\u{feff}[x](gone)\n");
    assert_findings(dir.path(), &[], &[target("a.md", 1, 1, "gone")]);
}

// --- printed paths outside or absolute ---

/// `proj/x.md` with one finding, checked from `proj/sub`.
fn parent_tree() -> (TempDir, PathBuf) {
    let dir = tempdir();
    write(dir.path(), "proj/x.md", "[x](gone)\n");
    fs::create_dir_all(dir.path().join("proj/sub")).unwrap();
    let cwd = dir.path().join("proj/sub");
    (dir, cwd)
}

#[test]
fn parent_relative_path_prints_relative_to_cwd() {
    let (_dir, cwd) = parent_tree();
    assert_findings(&cwd, &["../x.md"], &[target("../x.md", 1, 1, "gone")]);
}

#[test]
fn canonical_absolute_path_prints_relative_to_cwd() {
    let (dir, cwd) = parent_tree();
    let file = dir.path().canonicalize().unwrap().join("proj/x.md");
    assert_findings(
        &cwd,
        &[file.to_str().unwrap()],
        &[target("../x.md", 1, 1, "gone")],
    );
}

/// On macOS the temp dir is reached through the `/var` symlink, while the
/// process sees its working directory under `/private/var`.
#[test]
fn symlinked_absolute_path_prints_relative_to_cwd() {
    let (dir, cwd) = parent_tree();
    let file = dir.path().join("proj/x.md");
    assert_findings(
        &cwd,
        &[file.to_str().unwrap()],
        &[target("../x.md", 1, 1, "gone")],
    );
}

#[test]
fn relative_and_absolute_inputs_for_one_file_are_deduplicated() {
    let (dir, cwd) = parent_tree();
    let plain = dir.path().join("proj/x.md");
    let canonical = plain.canonicalize().unwrap();
    assert_findings(
        &cwd,
        &[
            "../x.md",
            canonical.to_str().unwrap(),
            plain.to_str().unwrap(),
        ],
        &[target("../x.md", 1, 1, "gone")],
    );
}

// --- GitHub slug rules ---

#[test]
fn slugs_keep_combining_marks_and_connector_punctuation() {
    let dir = tempdir();
    write(
        dir.path(),
        "index.md",
        concat!(
            "## Cafe\u{301}\n",
            "## नमस्ते\n",
            "## a\u{203f}b\n",
            "\n",
            "[a](#cafe\u{301})\n",
            "[b](#नमस्ते)\n",
            "[c](#a\u{203f}b)\n",
        ),
    );
    assert_findings(dir.path(), &[], &[]);
}

/// An image contributes no text to its heading, and GitHub does not trim the
/// space left behind: it becomes a leading or trailing `-`.
#[test]
fn image_alt_text_is_excluded_from_heading_slugs() {
    let dir = tempdir();
    write(dir.path(), "b.svg", "<svg/>\n");
    write(
        dir.path(),
        "index.md",
        concat!(
            "## ![badge](b.svg) Install\n",
            "## Usage ![badge](b.svg)\n",
            "\n",
            "[a](#-install)\n",
            "[b](#usage-)\n",
            "[c](#badge-install)\n",
        ),
    );
    assert_findings(
        dir.path(),
        &[],
        &[anchor("index.md", 6, 1, "badge-install", "index.md")],
    );
}

// --- declared choices ---

#[test]
fn percent_encoded_fragment_matches_heading() {
    let dir = tempdir();
    write(dir.path(), "index.md", "## Café\n\n[a](#caf%C3%A9)\n");
    assert_findings(dir.path(), &[], &[]);
}

#[test]
fn invalid_utf8_anchor_target_is_a_tool_error() {
    let dir = tempdir();
    write(dir.path(), ".hid/bad.md", b"\xff\xfe\n");
    write(dir.path(), "bad.md", b"\xff\xfe\n");
    write(dir.path(), "hidden.md", "[a](.hid/bad.md#top)\n");
    write(dir.path(), "outside.md", "[a](bad.md#top)\n");
    assert_tool_error(dir.path(), &["hidden.md"]);
    assert_tool_error(dir.path(), &["outside.md"]);
}

/// Hidden entries are skipped when found by a walk, not when passed as a root.
#[test]
fn explicitly_passed_hidden_directory_is_checked() {
    let dir = tempdir();
    write(dir.path(), ".hid/a.md", "[x](gone)\n");
    write(dir.path(), ".hid/.deeper.md", "[x](gone)\n");
    assert_findings(dir.path(), &[".hid"], &[target(".hid/a.md", 1, 1, "gone")]);
}

#[test]
fn json_escapes_backslashes_and_control_characters() {
    let dir = tempdir();
    write(dir.path(), "a.md", "[x](a\\b.md)\n[y](c&#1;d.md)\n");
    let (code, stdout, stderr) = run(docsin(dir.path()).args(["--format", "json"]));
    let want = concat!(
        r#"[{"path":"a.md","line":1,"column":1,"rule":"missing-target","message":"link target `a\\b.md` does not exist"},"#,
        r#"{"path":"a.md","line":2,"column":1,"rule":"missing-target","message":"link target `c\u0001d.md` does not exist"}]"#,
    );
    assert_eq!(compact_json(&stdout), want, "stderr: {stderr}");
    assert_eq!(code, Some(1));
}
