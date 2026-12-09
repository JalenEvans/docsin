//! Checks a typed doc against its template: `missing-section`,
//! `section-order` and `missing-content`.

use crate::markdown::{BlockKind, Document};
use crate::templates::Template;

pub struct Issue {
    /// Byte offset the finding points at.
    pub offset: usize,
    pub rule: &'static str,
    pub message: String,
}

/// Compares `doc` (whose source is `len` bytes long) with `template`.
pub fn check(template: &Template, doc: &Document, len: usize) -> Vec<Issue> {
    // Each section matches the first unused heading, in document order, at
    // its level whose text fits its pattern. Literal sections match first so
    // a placeholder section such as `## {{topic}}` cannot take a heading a
    // later literal section needs.
    let mut used = vec![false; doc.headings.len()];
    let mut found: Vec<Option<usize>> = vec![None; template.sections.len()];
    for literal_pass in [true, false] {
        for (s, section) in template.sections.iter().enumerate() {
            if placeholder(&section.pattern).is_some() == literal_pass {
                continue;
            }
            let index = doc.headings.iter().enumerate().position(|(i, h)| {
                !used[i] && h.level == section.level && matches(&section.pattern, h.text.trim())
            });
            if let Some(i) = index {
                used[i] = true;
            }
            found[s] = index;
        }
    }

    let mut issues = Vec::new();
    for (section, index) in template.sections.iter().zip(&found) {
        let Some(i) = *index else {
            if !section.optional {
                issues.push(Issue {
                    offset: 0,
                    rule: "missing-section",
                    message: if section.core {
                        "the doc has no top-level title (`# ...`)".to_owned()
                    } else {
                        format!("section `{}` is missing", section.display)
                    },
                });
            }
            continue;
        };
        let heading = &doc.headings[i];
        // Content runs to the next heading of the same or a higher level, so
        // nested subsections count.
        let end = doc.headings[i + 1..]
            .iter()
            .find(|h| h.level <= heading.level)
            .map_or(len, |h| h.offset);
        let present = |kind: BlockKind| {
            doc.blocks
                .iter()
                .any(|&(k, offset)| k == kind && offset > heading.offset && offset < end)
        };
        let mut reported = Vec::new();
        for &kind in &section.requires {
            if !present(kind) && !reported.contains(&kind) {
                reported.push(kind);
                issues.push(Issue {
                    offset: heading.offset,
                    rule: "missing-content",
                    message: if section.core {
                        format!("the doc needs {} below its title", phrase(kind))
                    } else {
                        format!("section `{}` needs {}", section.display, phrase(kind))
                    },
                });
            }
        }
    }

    // A present section that appears after a section the template lists
    // later is reported at its own (the later-appearing) heading.
    for (a, index_a) in found.iter().enumerate() {
        let Some(i) = *index_a else { continue };
        let offset = doc.headings[i].offset;
        let earlier = found[a + 1..].iter().enumerate().find_map(|(b, index_b)| {
            index_b
                .filter(|&j| doc.headings[j].offset < offset)
                .map(|_| a + 1 + b)
        });
        if let Some(b) = earlier {
            issues.push(Issue {
                offset,
                rule: "section-order",
                message: format!(
                    "section `{}` should come before `{}`",
                    template.sections[a].display, template.sections[b].display
                ),
            });
        }
    }
    issues
}

fn phrase(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Paragraph => "a paragraph",
        BlockKind::OrderedList => "an ordered list",
        BlockKind::UnorderedList => "an unordered list",
        BlockKind::CodeBlock => "a code block",
        BlockKind::Table => "a table",
    }
}

/// Whether `text` matches `pattern` exactly, where each `{{name}}` in the
/// pattern matches one or more characters.
fn matches(pattern: &str, text: &str) -> bool {
    let Some((start, end)) = placeholder(pattern) else {
        return pattern == text;
    };
    let (literal, rest) = (&pattern[..start], &pattern[end..]);
    let Some(remaining) = text.strip_prefix(literal) else {
        return false;
    };
    // The placeholder takes at least one character; try each split.
    remaining
        .char_indices()
        .skip(1)
        .map(|(i, _)| i)
        .chain([remaining.len()].into_iter().filter(|&n| n > 0))
        .any(|i| matches(rest, &remaining[i..]))
}

/// The byte range of the first `{{name}}` placeholder (non-empty name) in
/// `pattern`; without one the pattern is literal text.
fn placeholder(pattern: &str) -> Option<(usize, usize)> {
    let start = pattern.find("{{")?;
    let len = pattern[start + 2..].find("}}").filter(|&len| len > 0)?;
    Some((start, start + 2 + len + 2))
}
