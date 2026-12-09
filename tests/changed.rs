//! `docsin check --changed <REF>`: only docs affected by changes since the
//! merge base are checked.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Git;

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

/// A real git repository in a temp dir, with `main` as the base branch.
struct Repo {
    dir: TempDir,
    /// Holds an empty git config, kept outside the repository so it is never
    /// an untracked file. `/dev/null` does not exist on Windows.
    config_dir: TempDir,
}

impl Repo {
    /// `None` (after printing a skip notice) when git is unavailable.
    fn new() -> Option<Self> {
        let repo = Self {
            dir: tempfile::tempdir().unwrap(),
            config_dir: tempfile::tempdir().unwrap(),
        };
        fs::write(repo.empty_config(), "").unwrap();
        if repo.try_git(&["init", "--quiet"]).is_none() {
            eprintln!("skipped: git is not available");
            return None;
        }
        repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.excludesFile", &repo.empty_config_arg()]);
        Some(repo)
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn empty_config(&self) -> PathBuf {
        self.config_dir.path().join("empty")
    }

    /// The empty file as a git config value: git wants `/` separators.
    fn empty_config_arg(&self) -> String {
        self.empty_config().to_str().unwrap().replace('\\', "/")
    }

    fn try_git(&self, args: &[&str]) -> Option<String> {
        let out = Git::new("git")
            .args(args)
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", self.empty_config())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[track_caller]
    fn git(&self, args: &[&str]) {
        let out = Git::new("git")
            .args(args)
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", self.empty_config())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("failed to run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn write(&self, rel: &str, content: &str) {
        let path: PathBuf = self.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn commit_all(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ]);
    }

    /// Commits everything on `main`, then continues on a `feature` branch.
    fn branch_off(&self) {
        self.commit_all("base");
        self.git(&["checkout", "--quiet", "-b", "feature"]);
    }

    fn check(&self, args: &[&str]) -> (Option<i32>, String, String) {
        self.check_in(self.path(), args)
    }

    fn check_in(&self, cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
        let mut full = vec!["check"];
        full.extend_from_slice(args);
        docsin(cwd, &full)
    }
}

fn broken(path: &str) -> String {
    format!("{path}:1:1: missing-target link target `gone` does not exist")
}

#[track_caller]
fn assert_findings(result: (Option<i32>, String, String), expected: &[String]) {
    let (code, stdout, stderr) = result;
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "stderr: {stderr}");
    assert_eq!(
        code,
        Some(i32::from(!expected.is_empty())),
        "stderr: {stderr}"
    );
}

#[track_caller]
fn assert_tool_error(result: (Option<i32>, String, String)) -> String {
    let (code, stdout, stderr) = result;
    assert_eq!(code, Some(2), "stderr: {stderr}");
    assert_eq!(stdout, "", "stdout must be empty on exit 2");
    assert!(!stderr.trim().is_empty(), "stderr must explain exit 2");
    stderr
}

const BROKEN: &str = "[x](gone)\n";

// --- selecting changed docs ---

#[test]
fn only_changed_docs_are_reported() {
    let Some(repo) = Repo::new() else { return };
    repo.write("old.md", BROKEN);
    repo.write("changed.md", BROKEN);
    repo.branch_off();
    repo.write("changed.md", "[x](gone)\nmore\n");
    repo.commit_all("edit");
    assert_findings(repo.check(&["--changed", "main"]), &[broken("changed.md")]);
    assert_findings(repo.check(&[]), &[broken("changed.md"), broken("old.md")]);
}

#[test]
fn committed_staged_unstaged_and_untracked_docs_are_selected() {
    let Some(repo) = Repo::new() else { return };
    for name in ["old.md", "c.md", "s.md", "u.md"] {
        repo.write(name, BROKEN);
    }
    repo.branch_off();
    repo.write("c.md", "[x](gone)\ncommitted\n");
    repo.commit_all("edit c");
    repo.write("s.md", "[x](gone)\nstaged\n");
    repo.git(&["add", "s.md"]);
    repo.write("u.md", "[x](gone)\nunstaged\n");
    repo.write("n.md", BROKEN);
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            broken("c.md"),
            broken("n.md"),
            broken("s.md"),
            broken("u.md"),
        ],
    );
}

#[test]
fn changes_on_the_ref_after_the_merge_base_do_not_count() {
    let Some(repo) = Repo::new() else { return };
    repo.write("changed.md", BROKEN);
    repo.write("other.md", BROKEN);
    repo.branch_off();
    repo.write("changed.md", "[x](gone)\nfeature\n");
    repo.commit_all("feature edit");
    repo.git(&["checkout", "--quiet", "main"]);
    repo.write("other.md", "[x](gone)\nmain moved on\n");
    repo.commit_all("main edit");
    repo.git(&["checkout", "--quiet", "feature"]);
    assert_findings(repo.check(&["--changed", "main"]), &[broken("changed.md")]);
}

#[test]
fn changed_against_head_selects_only_uncommitted_work() {
    let Some(repo) = Repo::new() else { return };
    repo.write("committed.md", BROKEN);
    repo.write("dirty.md", BROKEN);
    repo.commit_all("base");
    repo.write("committed.md", "[x](gone)\nedit\n");
    repo.commit_all("edit");
    repo.write("dirty.md", "[x](gone)\nedit\n");
    assert_findings(repo.check(&["--changed", "HEAD"]), &[broken("dirty.md")]);
}

#[test]
fn nothing_changed_means_nothing_checked() {
    let Some(repo) = Repo::new() else { return };
    repo.write("old.md", BROKEN);
    repo.branch_off();
    assert_findings(repo.check(&["--changed", "main"]), &[]);
}

// --- selecting docs by their link targets ---

#[test]
fn docs_linking_to_a_changed_file_are_selected() {
    let Some(repo) = Repo::new() else { return };
    repo.write("src/Svc.cs", "public class Svc {}\n");
    repo.write("docs/a.md", "[x](../src/Svc.cs)\n[y](gone)\n");
    repo.write("docs/b.md", "[x](gone)\n");
    repo.branch_off();
    repo.write("src/Svc.cs", "public class Svc { void M() {} }\n");
    repo.commit_all("edit code");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["docs/a.md:2:1: missing-target link target `gone` does not exist".to_owned()],
    );
}

#[test]
fn docs_with_a_code_reference_to_a_changed_file_are_selected() {
    let Some(repo) = Repo::new() else { return };
    repo.write("src/Svc.cs", "public class Svc {}\n");
    repo.write("a.md", "[x](src/Svc.cs#Svc)\n[y](gone)\n");
    repo.write("b.md", "[x](gone)\n");
    repo.branch_off();
    repo.write("src/Svc.cs", "public class Svc { void M() {} }\n");
    repo.commit_all("edit code");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["a.md:2:1: missing-target link target `gone` does not exist".to_owned()],
    );
}

#[test]
fn docs_with_an_anchor_link_into_a_changed_doc_are_selected() {
    let Some(repo) = Repo::new() else { return };
    repo.write("target.md", "# Top\n");
    repo.write("linker.md", "[x](target.md#top)\n[y](gone)\n");
    repo.write("other.md", BROKEN);
    repo.branch_off();
    repo.write("target.md", "# Top\n\nedited\n");
    repo.commit_all("edit target");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["linker.md:2:1: missing-target link target `gone` does not exist".to_owned()],
    );
}

#[test]
fn docs_linking_to_an_untracked_file_are_selected() {
    let Some(repo) = Repo::new() else { return };
    repo.write("a.md", "[x](gone)\n");
    repo.branch_off();
    repo.write("a.md", "[x](gone)\n[n](new.txt)\n");
    repo.commit_all("link to a file that is still untracked");
    repo.write("new.txt", "hello\n");
    repo.write("b.md", "[n](new.txt)\n[y](gone)\n");
    repo.git(&["add", "b.md"]);
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            broken("a.md"),
            "b.md:2:1: missing-target link target `gone` does not exist".to_owned(),
        ],
    );
}

#[test]
fn renames_count_both_the_old_and_the_new_name() {
    let Some(repo) = Repo::new() else { return };
    repo.write("target.md", "[z](gone)\n");
    repo.write("l1.md", "[x](target.md)\n");
    repo.write("l2.md", "[x](moved.md)\n[y](gone)\n");
    repo.write("unrelated.md", BROKEN);
    repo.branch_off();
    repo.git(&["mv", "target.md", "moved.md"]);
    repo.commit_all("rename");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            "l1.md:1:1: missing-target link target `target.md` does not exist".to_owned(),
            "l2.md:2:1: missing-target link target `gone` does not exist".to_owned(),
            broken("moved.md"),
        ],
    );
}

// --- deletions ---

#[test]
fn docs_linking_to_a_deleted_file_report_it() {
    let Some(repo) = Repo::new() else { return };
    repo.write("dead.md", "# Dead\n");
    repo.write("a.md", "[x](dead.md)\n");
    repo.write("b.md", BROKEN);
    repo.branch_off();
    fs::remove_file(repo.path().join("dead.md")).unwrap();
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["a.md:1:1: missing-target link target `dead.md` does not exist".to_owned()],
    );
    repo.commit_all("delete");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["a.md:1:1: missing-target link target `dead.md` does not exist".to_owned()],
    );
}

#[test]
fn a_deleted_doc_is_not_checked_and_does_not_break_the_run() {
    let Some(repo) = Repo::new() else { return };
    repo.write("deleted.md", BROKEN);
    repo.write("kept.md", BROKEN);
    repo.branch_off();
    repo.git(&["rm", "--quiet", "deleted.md"]);
    assert_findings(repo.check(&["--changed", "main"]), &[]);
}

// --- subdirectories ---

#[test]
fn selection_works_from_a_subdirectory() {
    let Some(repo) = Repo::new() else { return };
    repo.write("docs/old.md", BROKEN);
    repo.write("docs/a.md", BROKEN);
    repo.write("docs/Svc.cs", "public class Svc {}\n");
    repo.write("docs/l.md", "[c](Svc.cs)\n[y](gone)\n");
    repo.write("other/b.md", BROKEN);
    repo.branch_off();
    repo.write("docs/a.md", "[x](gone)\nedit\n");
    repo.write("docs/Svc.cs", "public class Svc { void M() {} }\n");
    repo.write("other/b.md", "[x](gone)\nedit\n");
    repo.commit_all("edits");
    let docs = repo.path().join("docs");
    assert_findings(
        repo.check_in(&docs, &["--changed", "main"]),
        &[
            broken("a.md"),
            "l.md:2:1: missing-target link target `gone` does not exist".to_owned(),
        ],
    );
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            broken("docs/a.md"),
            "docs/l.md:2:1: missing-target link target `gone` does not exist".to_owned(),
            broken("other/b.md"),
        ],
    );
}

// --- composition ---

#[test]
fn changed_composes_with_excludes_baseline_and_json() {
    let Some(repo) = Repo::new() else { return };
    repo.write("old.md", BROKEN);
    repo.write("a.md", BROKEN);
    repo.write("skip.md", BROKEN);
    repo.branch_off();
    repo.write("a.md", "[x](gone)\nedit\n");
    repo.write("skip.md", "[x](gone)\nedit\n");
    repo.commit_all("edits");
    assert_findings(
        repo.check(&["--changed", "main", "--exclude", "skip.md"]),
        &[broken("a.md")],
    );
    let (code, stdout, stderr) = repo.check(&["--changed", "main", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(
        stdout.contains("a.md") && stdout.contains("skip.md"),
        "{stdout}"
    );
    assert!(!stdout.contains("old.md"), "{stdout}");
    repo.write(
        "docsin.baseline.json",
        "{\"version\":1,\"findings\":[{\"path\":\"a.md\",\"rule\":\"missing-target\",\"message\":\"link target `gone` does not exist\"}]}\n",
    );
    assert_findings(repo.check(&["--changed", "main"]), &[broken("skip.md")]);
}

// --- errors ---

#[test]
fn an_invalid_ref_is_a_tool_error_that_names_the_ref() {
    let Some(repo) = Repo::new() else { return };
    repo.write("a.md", BROKEN);
    repo.branch_off();
    let stderr = assert_tool_error(repo.check(&["--changed", "no-such-ref"]));
    assert!(stderr.contains("no-such-ref"), "{stderr}");
}

#[test]
fn no_merge_base_suggests_fetching_more_history() {
    let Some(repo) = Repo::new() else { return };
    repo.write("a.md", BROKEN);
    repo.commit_all("base");
    repo.git(&["checkout", "--quiet", "--orphan", "unrelated"]);
    repo.git(&["rm", "-rf", "--quiet", "."]);
    repo.write("b.md", BROKEN);
    repo.commit_all("orphan root");
    let stderr = assert_tool_error(repo.check(&["--changed", "main"])).to_lowercase();
    assert!(
        stderr.contains("history") || stderr.contains("shallow"),
        "{stderr}"
    );
}

#[test]
fn outside_a_git_repository_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.md"), BROKEN).unwrap();
    let stderr = assert_tool_error(docsin(dir.path(), &["check", "--changed", "main"]));
    assert!(stderr.to_lowercase().contains("git"), "{stderr}");
}

// --- inputs that affect every doc force a full check ---

#[test]
fn a_changed_template_triggers_a_full_check() {
    let Some(repo) = Repo::new() else { return };
    repo.write(
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# {{title}}\n",
    );
    repo.write("note.md", "---\ntype: memo\n---\n# Hello\n");
    repo.branch_off();
    assert_findings(repo.check(&[]), &[]);
    assert_findings(repo.check(&["--changed", "main"]), &[]);
    repo.write(
        ".docsin/templates/memo.md",
        "---\ntype: memo\n---\n# {{title}}\n\n## Notes\n",
    );
    repo.commit_all("require a Notes section");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["note.md:1:1: missing-section section `## Notes` is missing".to_owned()],
    );
}

#[test]
fn a_changed_config_triggers_a_full_check() {
    let Some(repo) = Repo::new() else { return };
    repo.write("docsin.toml", "exclude = [\"drafts/\"]\n");
    repo.write("drafts/d.md", BROKEN);
    repo.write("old.md", BROKEN);
    repo.branch_off();
    assert_findings(repo.check(&["--changed", "main"]), &[]);
    repo.write("docsin.toml", "exclude = []\n");
    repo.commit_all("stop excluding drafts");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[broken("drafts/d.md"), broken("old.md")],
    );
}

fn stale(doc: &str, line: usize, symbol: &str, target: &str) -> String {
    format!(
        "{doc}:{line}:1: stale-reference `{symbol}` in `{target}` changed since it was accepted; review `{doc}` against it, then run `docsin accept {doc}`"
    )
}

fn unlocked(doc: &str, line: usize, symbol: &str, target: &str) -> String {
    format!(
        "{doc}:{line}:1: unlocked-reference `{symbol}` in `{target}` is not in docsin.lock; review `{doc}`, then run `docsin accept {doc}`"
    )
}

impl Repo {
    #[track_caller]
    fn accept(&self, args: &[&str]) {
        let mut full = vec!["accept"];
        full.extend_from_slice(args);
        let (code, _, stderr) = docsin(self.path(), &full);
        assert_eq!(code, Some(0), "accept {args:?} failed, stderr: {stderr}");
    }

    /// Sets the fingerprint of the lock entry for `doc` to 64 zeros.
    fn tamper_lock_entry(&self, doc: &str) {
        let lock_path = self.path().join("docsin.lock");
        let mut lock: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&lock_path).unwrap()).unwrap();
        let entry = lock["references"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|e| e["doc"] == doc)
            .expect("no lock entry for doc");
        entry["fingerprint"] = "0".repeat(64).into();
        fs::write(
            &lock_path,
            format!("{}\n", serde_json::to_string_pretty(&lock).unwrap()),
        )
        .unwrap();
    }
}

const SVC: &str = "public class Svc { public void M() {} public void N() {} }\n";

/// main: Svc.cs, a.md and b.md each referencing `Svc.M` (b.md also has a
/// broken link), unrelated.md broken; everything accepted and committed.
fn locked_repo() -> Option<Repo> {
    let repo = Repo::new()?;
    repo.write("Svc.cs", SVC);
    repo.write("a.md", "[m](Svc.cs#Svc.M)\n");
    repo.write("b.md", "[m](Svc.cs#Svc.M)\n[x](gone)\n");
    repo.write("unrelated.md", BROKEN);
    repo.accept(&[]);
    repo.branch_off();
    Some(repo)
}

#[test]
fn accepting_one_doc_on_the_branch_does_not_select_unrelated_docs() {
    let Some(repo) = locked_repo() else { return };
    assert_findings(repo.check(&["--changed", "main"]), &[]);
    repo.write("a.md", "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n");
    repo.accept(&["a.md"]);
    repo.commit_all("accept a.md");
    // Only a.md is selected; b.md and unrelated.md are broken but untouched.
    assert_findings(repo.check(&["--changed", "main"]), &[]);
    assert_findings(
        repo.check(&[]),
        &[
            "b.md:2:1: missing-target link target `gone` does not exist".to_owned(),
            broken("unrelated.md"),
        ],
    );
}

#[test]
fn editing_one_docs_lock_entry_selects_only_that_doc() {
    let Some(repo) = locked_repo() else { return };
    repo.tamper_lock_entry("b.md");
    repo.commit_all("tamper with b.md's entry");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            stale("b.md", 1, "Svc.M", "Svc.cs"),
            "b.md:2:1: missing-target link target `gone` does not exist".to_owned(),
        ],
    );
}

#[test]
fn a_new_reference_in_a_changed_doc_is_unlocked_with_the_new_wording() {
    let Some(repo) = locked_repo() else { return };
    repo.write("a.md", "[m](Svc.cs#Svc.M)\n[n](Svc.cs#Svc.N)\n");
    repo.commit_all("link N without accepting");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[unlocked("a.md", 2, "Svc.N", "Svc.cs")],
    );
}

#[test]
fn a_changed_lock_entry_selects_its_doc_from_a_subdirectory() {
    let Some(repo) = Repo::new() else { return };
    repo.write("docs/Svc.cs", SVC);
    repo.write("docs/d.md", "[m](Svc.cs#Svc.M)\n");
    repo.write("docs/other.md", BROKEN);
    repo.accept(&[]);
    repo.branch_off();
    repo.tamper_lock_entry("docs/d.md");
    repo.commit_all("tamper");
    let docs = repo.path().join("docs");
    assert_findings(
        repo.check_in(&docs, &["--changed", "main"]),
        &[stale("d.md", 1, "Svc.M", "Svc.cs")],
    );
}

#[test]
fn a_lock_created_on_the_branch_selects_docs_with_entries() {
    let Some(repo) = Repo::new() else { return };
    repo.write("Svc.cs", SVC);
    repo.write("d.md", "[m](Svc.cs#Svc.M)\n[x](gone)\n");
    repo.write("e.md", BROKEN);
    repo.branch_off();
    assert_findings(repo.check(&["--changed", "main"]), &[]);
    repo.accept(&[]);
    repo.commit_all("create the lock");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["d.md:2:1: missing-target link target `gone` does not exist".to_owned()],
    );
}

#[test]
fn a_deleted_lock_selects_docs_that_had_entries() {
    let Some(repo) = Repo::new() else { return };
    repo.write("Svc.cs", SVC);
    repo.write("d.md", "[m](Svc.cs#Svc.M)\n[x](gone)\n");
    repo.write("e.md", BROKEN);
    repo.accept(&[]);
    repo.branch_off();
    fs::remove_file(repo.path().join("docsin.lock")).unwrap();
    assert_findings(
        repo.check(&["--changed", "main"]),
        &["d.md:2:1: missing-target link target `gone` does not exist".to_owned()],
    );
}

#[test]
fn an_unparseable_lock_at_the_merge_base_falls_back_to_a_full_check() {
    let Some(repo) = Repo::new() else { return };
    repo.write("Svc.cs", SVC);
    repo.write("d.md", "[m](Svc.cs#Svc.M)\n[x](gone)\n");
    repo.write("e.md", BROKEN);
    repo.write("docsin.lock", "{not json");
    repo.branch_off();
    fs::remove_file(repo.path().join("docsin.lock")).unwrap();
    repo.accept(&[]);
    repo.commit_all("replace the broken lock");
    assert_findings(
        repo.check(&["--changed", "main"]),
        &[
            "d.md:2:1: missing-target link target `gone` does not exist".to_owned(),
            broken("e.md"),
        ],
    );
}

// --- environment isolation ---

#[test]
fn inherited_git_environment_does_not_redirect_the_selection() {
    let Some(repo) = Repo::new() else { return };
    let Some(other) = Repo::new() else { return };
    other.write("elsewhere.md", BROKEN);
    other.commit_all("other base");
    repo.write("old.md", BROKEN);
    repo.write("changed.md", BROKEN);
    repo.branch_off();
    repo.write("changed.md", "[x](gone)\nedit\n");
    repo.commit_all("edit");

    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(repo.path())
        .env("GIT_DIR", other.path().join(".git"))
        .env("GIT_WORK_TREE", other.path())
        .args(["check", "--changed", "main"])
        .output()
        .expect("failed to run docsin");
    assert_findings(
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        &[broken("changed.md")],
    );
}
