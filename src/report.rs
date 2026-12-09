//! Output formats: human, JSON, GitHub Actions and Azure Pipelines logging
//! commands, and SARIF.

use std::collections::BTreeSet;
use std::fmt::Write;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;

use crate::check::Finding;

/// One `path:line:col: rule-id message` line per finding, with control
/// characters escaped so they cannot drive the terminal.
pub fn human(findings: &[Finding]) -> String {
    let mut out = String::new();
    for f in findings {
        let _ = writeln!(
            out,
            "{}:{}:{}: {} {}",
            escape_controls(&f.path),
            f.line,
            f.column,
            f.rule,
            escape_controls(&f.message)
        );
    }
    out
}

/// Writes each character of general category Cc as Rust-style `\u{xx}`.
fn escape_controls(s: &str) -> String {
    escape_with(s, |_| None)
}

/// Replaces characters that `special` maps, then writes remaining control
/// characters as in human output.
fn escape_with(s: &str, special: impl Fn(char) -> Option<&'static str>) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if let Some(escaped) = special(c) {
            out.push_str(escaped);
        } else if c.is_control() {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

/// One GitHub Actions `::error` workflow command per finding.
pub fn github(findings: &[Finding]) -> String {
    fn data(c: char) -> Option<&'static str> {
        match c {
            '%' => Some("%25"),
            '\r' => Some("%0D"),
            '\n' => Some("%0A"),
            _ => None,
        }
    }
    fn property(c: char) -> Option<&'static str> {
        match c {
            ':' => Some("%3A"),
            ',' => Some("%2C"),
            c => data(c),
        }
    }
    let mut out = String::new();
    for f in findings {
        let _ = writeln!(
            out,
            "::error file={},line={},col={},title={}::{}",
            escape_with(&f.path, property),
            f.line,
            f.column,
            escape_with(f.rule, property),
            escape_with(&f.message, data)
        );
    }
    out
}

/// One Azure Pipelines `##vso[task.logissue]` logging command per finding.
pub fn azure(findings: &[Finding]) -> String {
    fn escape(c: char) -> Option<&'static str> {
        match c {
            '%' => Some("%AZP25"),
            ';' => Some("%3B"),
            '\r' => Some("%0D"),
            '\n' => Some("%0A"),
            ']' => Some("%5D"),
            _ => None,
        }
    }
    let mut out = String::new();
    for f in findings {
        let _ = writeln!(
            out,
            "##vso[task.logissue type=error;sourcepath={};linenumber={};columnnumber={};code={}]{}",
            escape_with(&f.path, escape),
            f.line,
            f.column,
            escape_with(f.rule, escape),
            escape_with(&f.message, escape)
        );
    }
    out
}

/// A SARIF 2.1.0 log with one run. `rules` lists the rule ids that occur,
/// sorted; artifact URIs are relative to `%SRCROOT%`.
pub fn sarif(findings: &[Finding]) -> String {
    let rules = findings
        .iter()
        .map(|f| f.rule)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|id| SarifRule { id })
        .collect();
    let results = findings
        .iter()
        .map(|f| SarifResult {
            rule_id: f.rule,
            level: "error",
            message: SarifMessage { text: &f.message },
            locations: [SarifLocation {
                physical_location: SarifPhysicalLocation {
                    artifact_location: SarifArtifactLocation {
                        uri: utf8_percent_encode(&f.path, URI_ESCAPED).to_string(),
                        uri_base_id: "%SRCROOT%",
                    },
                    region: SarifRegion {
                        start_line: f.line,
                        start_column: f.column,
                    },
                },
            }],
        })
        .collect();
    let log = SarifLog {
        schema: "https://json.schemastore.org/sarif-2.1.0.json",
        version: "2.1.0",
        runs: [SarifRun {
            tool: SarifTool {
                driver: SarifDriver {
                    name: "docsin",
                    version: env!("CARGO_PKG_VERSION"),
                    information_uri: "https://github.com/JalenEvans/docsin",
                    rules,
                },
            },
            column_kind: "unicodeCodePoints",
            results,
        }],
    };
    let mut out = serde_json::to_string_pretty(&log).expect("SARIF serializes");
    out.push('\n');
    out
}

/// Everything but RFC 3986 unreserved characters and the `/` separator.
const URI_ESCAPED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'/');

#[derive(Serialize)]
struct SarifLog<'a> {
    #[serde(rename = "$schema")]
    schema: &'static str,
    version: &'static str,
    runs: [SarifRun<'a>; 1],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifRun<'a> {
    tool: SarifTool,
    /// Columns count characters, i.e. Unicode code points.
    column_kind: &'static str,
    results: Vec<SarifResult<'a>>,
}

#[derive(Serialize)]
struct SarifTool {
    driver: SarifDriver,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifDriver {
    name: &'static str,
    version: &'static str,
    information_uri: &'static str,
    rules: Vec<SarifRule>,
}

#[derive(Serialize)]
struct SarifRule {
    id: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifResult<'a> {
    rule_id: &'static str,
    level: &'static str,
    message: SarifMessage<'a>,
    locations: [SarifLocation; 1],
}

#[derive(Serialize)]
struct SarifMessage<'a> {
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifLocation {
    physical_location: SarifPhysicalLocation,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifPhysicalLocation {
    artifact_location: SarifArtifactLocation,
    region: SarifRegion,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifArtifactLocation {
    uri: String,
    uri_base_id: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SarifRegion {
    start_line: usize,
    start_column: usize,
}

/// A JSON array of objects with keys in the order path, line, column, rule,
/// message.
pub fn json(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return "[]\n".to_owned();
    }
    let mut out = String::from("[\n");
    for (i, f) in findings.iter().enumerate() {
        let _ = write!(
            out,
            "  {{\"path\": {}, \"line\": {}, \"column\": {}, \"rule\": {}, \"message\": {}}}",
            string(&f.path),
            f.line,
            f.column,
            string(f.rule),
            string(&f.message)
        );
        out.push_str(if i + 1 < findings.len() { ",\n" } else { "\n" });
    }
    out.push_str("]\n");
    out
}

fn string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
