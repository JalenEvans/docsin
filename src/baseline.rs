//! `docsin.baseline.json`: accepted findings that `check` suppresses.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::atomic;
use crate::check::Finding;

pub const FILE_NAME: &str = "docsin.baseline.json";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Baseline {
    version: u32,
    findings: Vec<Entry>,
}

/// A finding identified without its position, so it survives line moves, and
/// with paths relative to the boundary, so it does not depend on the working
/// directory.
#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Entry {
    /// Relative to the boundary, with `/` separators.
    path: String,
    rule: String,
    /// Any paths in it are relative to the boundary.
    message: String,
}

impl Entry {
    fn of(finding: &Finding) -> Self {
        Self {
            path: finding.boundary_path.clone(),
            rule: finding.rule.to_owned(),
            message: finding.boundary_message.clone(),
        }
    }
}

/// Writes `text` (from [`render`]) as the baseline in `dir`, replacing any
/// existing one atomically via a temporary file in the same directory.
pub fn write(dir: &Path, text: &str) -> anyhow::Result<()> {
    let path = dir.join(FILE_NAME);
    atomic::write(&path, text.as_bytes())
        .with_context(|| format!("cannot write `{}`", path.display()))
}

/// The baseline file's content for `findings`: entries sorted by path, rule
/// and message, duplicates kept.
pub fn render(findings: &[Finding]) -> anyhow::Result<String> {
    let mut entries: Vec<Entry> = findings.iter().map(Entry::of).collect();
    entries.sort();
    let baseline = Baseline {
        version: VERSION,
        findings: entries,
    };
    let mut text = serde_json::to_string_pretty(&baseline).context("cannot encode the baseline")?;
    text.push('\n');
    Ok(text)
}

/// Removes findings matched by the baseline in `dir`, if there is one. Each
/// entry suppresses at most one finding; entries that match nothing are
/// ignored.
pub fn suppress(dir: &Path, findings: Vec<Finding>) -> anyhow::Result<Vec<Finding>> {
    let Some(entries) = load(dir)? else {
        return Ok(findings);
    };
    let mut remaining: HashMap<Entry, usize> = HashMap::new();
    for entry in entries {
        *remaining.entry(entry).or_default() += 1;
    }
    Ok(findings
        .into_iter()
        .filter(|finding| match remaining.get_mut(&Entry::of(finding)) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .collect())
}

/// The number of entries in the baseline in `dir`, or `None` without one.
/// A malformed baseline is an error.
pub fn entry_count(dir: &Path) -> anyhow::Result<Option<usize>> {
    Ok(load(dir)?.map(|entries| entries.len()))
}

/// The baseline's entries in `dir`, or `None` without one.
fn load(dir: &Path) -> anyhow::Result<Option<Vec<Entry>>> {
    let path = dir.join(FILE_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("cannot read `{}`", path.display())),
    };
    let invalid = || format!("invalid `{}`", path.display());
    // Check the version before the schema, which may differ between versions.
    let value: serde_json::Value = serde_json::from_str(&text).with_context(invalid)?;
    let version = value.get("version");
    if let Some(version) = version.filter(|v| v.as_u64() != Some(VERSION.into())) {
        bail!(
            "unsupported baseline version {version} in `{}` (expected {VERSION})",
            path.display()
        );
    }
    let baseline: Baseline = serde_json::from_value(value).with_context(invalid)?;
    Ok(Some(baseline.findings))
}
