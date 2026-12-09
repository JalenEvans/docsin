//! `docsin init`: writes a starter `docsin.toml` at the boundary and reports
//! what docsin finds with it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::ErrorKind;

use anyhow::bail;

use crate::types::Source;
use crate::{Inputs, atomic, baseline, config, discover, find, paths};

/// The starter config: every setting at its default, each explained.
const STARTER: &str = r#"# docsin configuration. See https://github.com/JalenEvans/docsin#configuration

# Paths docsin skips, in .gitignore syntax, relative to this file.
# For example: exclude = ["vendor/", "docs/drafts/"]
exclude = []

# Give conventional files a doc type without front matter: README.md (readme),
# CONTRIBUTING.md (contributing), ARCHITECTURE.md (architecture), and
# docs/adr/*.md or doc/adr/*.md (adr). Set to false to turn this off.
conventions = true

# Built-in types are checked flexibly by default: a title, plus an ordered
# list (tutorial, how-to) or a paragraph (the rest) below it, before any other
# top-level heading.
# To check every section of their full templates, in order, make them strict:
# `true` for every built-in type, or a list of types. Project templates are
# always checked as written.
# strict = ["readme", "adr"]

# Assign doc types by path. Patterns are globs over paths relative to this
# file (`*` stays in one directory, `**` crosses any number); the last
# matching pattern wins. Use "none" to leave matching docs untyped.
# [types]
# "docs/guides/**/*.md" = "how-to"
# "docs/legacy/**/*.md" = "none"
"#;

/// Scans the repository as the starter config would, then writes the config
/// and returns the report. Nothing is written on any error, or with
/// `dry_run`, which reports what would be created.
pub fn run(dry_run: bool) -> anyhow::Result<String> {
    let cwd = crate::current_dir()?;
    let boundary = discover::boundary(&cwd);
    let path = boundary.join(config::FILE_NAME);
    let shown = paths::display(&paths::normalize(&cwd, &path));
    if path.exists() {
        bail!("`{shown}` already exists; edit it instead");
    }

    // With no docsin.toml, the run uses exactly the starter's defaults.
    let inputs = Inputs {
        paths: vec![boundary.clone()],
        exclude: Vec::new(),
    };
    // Staleness is on, and the baseline applies, as in `docsin check`.
    let run = find(&inputs, true, None)?;
    let findings = baseline::suppress(&run.boundary, run.findings)?.len();
    let references: BTreeSet<_> = run
        .references
        .iter()
        .map(|r| (&r.doc, &r.target, &r.symbol, r.mode))
        .collect();
    // The types the check actually used, where a conventional default
    // decided them.
    let typed: BTreeSet<_> = run
        .typed
        .iter()
        .filter(|(_, _, source)| *source == Source::Convention)
        .map(|(doc, doc_type, _)| (doc, doc_type))
        .collect();

    if !dry_run {
        atomic::create_new(&path, STARTER.as_bytes()).map_err(|err| match err.kind() {
            ErrorKind::AlreadyExists => {
                anyhow::anyhow!("`{shown}` already exists; edit it instead")
            }
            _ => anyhow::Error::new(err).context(format!("cannot write `{shown}`")),
        })?;
    }

    let mut out = String::new();
    let verb = if dry_run { "Would create" } else { "Created" };
    let _ = writeln!(out, "{verb} {shown}");
    let _ = writeln!(out, "Found {}", count(run.docs.len(), "Markdown file"));
    if !typed.is_empty() {
        out.push_str("Typed by convention:\n");
        for (doc, doc_type) in typed {
            let _ = writeln!(out, "  {doc}: {doc_type}");
        }
    }
    let _ = writeln!(out, "{}", count(findings, "finding"));
    // The report covers the whole repository; from a subdirectory, these
    // commands would only see part of it.
    let at_root = if cwd == boundary {
        ""
    } else {
        "from the repository root: "
    };
    out.push_str("\nNext steps:\n");
    let _ = writeln!(out, "  docsin check      # {at_root}see the findings");
    if findings > 0 {
        let _ = writeln!(
            out,
            "  docsin baseline   # {at_root}accept the current findings, then fix them over time"
        );
    }
    if !references.is_empty() {
        let _ = writeln!(
            out,
            "  docsin accept     # {at_root}record the {} so changes to that code are caught",
            count(references.len(), "code reference")
        );
    }
    out.push_str("  Run it in CI: https://github.com/JalenEvans/docsin#using-docsin-in-ci\n");
    Ok(out)
}

/// `n` and `noun`, pluralized with `s` unless `n` is 1.
fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}
