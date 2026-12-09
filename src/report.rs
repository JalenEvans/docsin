//! Human and JSON output.

use std::fmt::Write;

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
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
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
