//! `docsin status`: a read-only summary of the selected docs, from the same
//! run as `check`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use serde::Serialize;

use crate::lock;
use crate::types::Source;
use crate::{Inputs, baseline, find};

#[derive(Serialize)]
struct Status {
    files: usize,
    typed: Typed,
    findings: Findings,
    baseline: Baseline,
    references: References,
}

#[derive(Serialize)]
struct Typed {
    front_matter: usize,
    mapped: usize,
    convention: usize,
}

#[derive(Serialize)]
struct Findings {
    /// Findings left after the baseline.
    total: usize,
    by_rule: BTreeMap<&'static str, usize>,
    /// Findings the baseline matched.
    suppressed: usize,
}

#[derive(Serialize)]
struct Baseline {
    present: bool,
    entries: usize,
}

#[derive(Serialize)]
struct References {
    /// Whether `docsin.lock` exists.
    tracked: bool,
    /// Distinct resolvable code references.
    total: usize,
    locked: usize,
    stale: usize,
    unlocked: usize,
}

/// Summarizes the docs `inputs` select, as human-readable lines or JSON.
pub fn run(inputs: &Inputs, json: bool) -> anyhow::Result<String> {
    let run = find(inputs, true, None)?;
    let total_findings = run.findings.len();
    let findings = baseline::suppress(&run.boundary, run.findings)?;
    let entries = baseline::entry_count(&run.boundary)?;
    let lock = lock::load(&run.boundary)?;

    let mut by_rule = BTreeMap::new();
    for finding in &findings {
        *by_rule.entry(finding.rule).or_insert(0) += 1;
    }
    let count = |wanted: Source| run.typed.iter().filter(|(_, _, s)| *s == wanted).count();

    let references: BTreeMap<_, _> = run
        .references
        .iter()
        .map(|r| ((&r.doc, &r.target, &r.symbol, r.mode), &r.fingerprint))
        .collect();
    let (mut locked, mut stale, mut unlocked) = (0, 0, 0);
    if let Some(entries) = &lock {
        let accepted: HashMap<_, _> = entries
            .iter()
            .map(|e| ((&e.doc, &e.target, &e.symbol, e.mode), &e.fingerprint))
            .collect();
        for (key, fingerprint) in &references {
            match accepted.get(key) {
                Some(accepted) if accepted == fingerprint => locked += 1,
                Some(_) => stale += 1,
                None => unlocked += 1,
            }
        }
    }

    let status = Status {
        files: run.docs.len(),
        typed: Typed {
            front_matter: count(Source::FrontMatter),
            mapped: count(Source::Mapped),
            convention: count(Source::Convention),
        },
        findings: Findings {
            total: findings.len(),
            by_rule,
            suppressed: total_findings - findings.len(),
        },
        baseline: Baseline {
            present: entries.is_some(),
            entries: entries.unwrap_or(0),
        },
        references: References {
            tracked: lock.is_some(),
            total: references.len(),
            locked,
            stale,
            unlocked,
        },
    };
    Ok(if json {
        let mut out = serde_json::to_string_pretty(&status).expect("status serializes");
        out.push('\n');
        out
    } else {
        human(&status)
    })
}

fn human(status: &Status) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Markdown files: {}", status.files);
    let typed = &status.typed;
    let _ = writeln!(
        out,
        "Typed docs: {} (front matter {}, [types] {}, convention {})",
        typed.front_matter + typed.mapped + typed.convention,
        typed.front_matter,
        typed.mapped,
        typed.convention
    );

    let findings = &status.findings;
    let _ = write!(out, "Findings: {}", findings.total);
    if !findings.by_rule.is_empty() {
        let rules: Vec<String> = findings
            .by_rule
            .iter()
            .map(|(rule, n)| format!("{rule} {n}"))
            .collect();
        let _ = write!(out, " ({})", rules.join(", "));
    }
    if findings.suppressed > 0 {
        let _ = write!(out, "; {} suppressed by baseline", findings.suppressed);
    }
    out.push('\n');

    if status.baseline.present {
        let entries = status.baseline.entries;
        let noun = if entries == 1 { "entry" } else { "entries" };
        let _ = writeln!(out, "Baseline: {entries} {noun}");
    } else {
        out.push_str("Baseline: none\n");
    }

    let refs = &status.references;
    if refs.tracked {
        let _ = writeln!(
            out,
            "Code references: {} locked, {} stale, {} unlocked",
            refs.locked, refs.stale, refs.unlocked
        );
    } else if refs.total == 0 {
        out.push_str("Code references: 0\n");
    } else {
        let _ = writeln!(
            out,
            "Code references: {} (not tracked; run docsin accept to start)",
            refs.total
        );
    }
    out
}
