//! Human output writes control characters (category Cc) as `\u{xx}`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;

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

fn target(line: usize, dest: &str) -> String {
    format!("a.md:{line}:1: missing-target link target `{dest}` does not exist\n")
}

/// The JSON assertion proves the parser delivers the control characters, which
/// JSON output keeps unchanged: C0 escaped, DEL and C1 verbatim.
#[test]
fn human_output_escapes_control_characters_in_messages() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("a.md"),
        "[a](x&#x1b;y)\n[b](x&#x7f;y)\n[c](x&#x9b;y)\n[d](x&#9;y)\n[e](#z&#x1b;)\n",
    )
    .unwrap();

    let (_, json) = run(dir.path(), &["--format", "json"]);
    for delivered in [r"x\u001by", "x\u{7f}y", "x\u{9b}y", r"x\ty", r"#z\u001b"] {
        assert!(json.contains(delivered), "{delivered:?} not in {json:?}");
    }

    let want = [
        target(1, r"x\u{1b}y"),
        target(2, r"x\u{7f}y"),
        target(3, r"x\u{9b}y"),
        target(4, r"x\u{9}y"),
        format!(
            "a.md:5:1: missing-anchor anchor `#{}` not found in `a.md`\n",
            r"z\u{1b}"
        ),
    ]
    .concat();
    assert_eq!(run(dir.path(), &[]), (Some(1), want));
}

#[cfg(unix)]
#[test]
fn human_output_escapes_control_characters_in_paths() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a\u{1b}b.md"), "[x](#nope)\n").unwrap();
    let shown = r"a\u{1b}b.md";
    let want = format!("{shown}:1:1: missing-anchor anchor `#nope` not found in `{shown}`\n");
    assert_eq!(run(dir.path(), &[]), (Some(1), want));
}
