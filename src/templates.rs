//! Doc-type templates: the built-ins plus `.docsin/templates/*.md` at the
//! boundary.
//!
//! A template is Markdown whose front matter names its `type`. Each heading
//! is a section docs of that type must contain, in order, at the same level.
//! Heading markers adjust that: `<!-- optional -->`, and
//! `<!-- requires: KIND -->` for content the section must contain.
//! `{{name}}` placeholders in headings match one or more characters.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::Path;

use anyhow::{Context, anyhow, bail};

use crate::frontmatter;
use crate::markdown::{self, BlockKind};

const BUILTINS: [&str; 8] = [
    include_str!("templates/tutorial.md.tmpl"),
    include_str!("templates/how-to.md.tmpl"),
    include_str!("templates/reference.md.tmpl"),
    include_str!("templates/explanation.md.tmpl"),
    include_str!("templates/readme.md.tmpl"),
    include_str!("templates/adr.md.tmpl"),
    include_str!("templates/architecture.md.tmpl"),
    include_str!("templates/contributing.md.tmpl"),
];

/// Where project templates live, relative to the boundary.
pub const PROJECT_DIR: &str = ".docsin/templates";

pub struct Section {
    pub level: usize,
    /// Heading text to match, which may contain `{{name}}` placeholders.
    pub pattern: String,
    /// The heading as written in the template, such as `## Steps`.
    pub display: String,
    pub optional: bool,
    pub requires: Vec<BlockKind>,
    /// The title section of a built-in's flexible core, whose findings talk
    /// about the doc ("the doc has no top-level title") rather than quoting
    /// the internal pattern.
    pub core: bool,
}

pub struct Template {
    pub sections: Vec<Section>,
    source: String,
    /// Byte ranges of the markers in `source`.
    markers: Vec<Range<usize>>,
}

/// A type's templates: the full one (written by `docsin new`, and checked
/// when strict), and for a built-in its flexible core.
struct Entry {
    full: Template,
    /// The core a built-in type is checked against unless strict: a title
    /// and one kind of content anywhere below it. `None` for project
    /// templates, which are always checked as written.
    core: Option<Template>,
}

/// Templates by type.
pub struct Templates(BTreeMap<String, Entry>);

/// The content kind a built-in type's flexible core requires under its H1.
fn core_kind(doc_type: &str) -> &'static str {
    match doc_type {
        "tutorial" | "how-to" => "ordered-list",
        _ => "paragraph",
    }
}

impl Templates {
    /// The built-ins, with project templates in `boundary` adding types or
    /// replacing built-ins of the same type. Any invalid template is an error.
    pub fn load(boundary: &Path) -> anyhow::Result<Self> {
        let mut templates = BTreeMap::new();
        for source in BUILTINS {
            // A Windows checkout may have given the embedded files CRLF line
            // endings; `docsin new` should write the same text everywhere.
            let source = source.replace("\r\n", "\n");
            let (doc_type, full) = parse(&source).context("invalid built-in template")?;
            let core_source = format!(
                "---\ntype: {doc_type}\n---\n# {{{{title}}}} <!-- requires: {} -->\n",
                core_kind(&doc_type)
            );
            let (_, mut core) = parse(&core_source).context("invalid built-in core template")?;
            for section in &mut core.sections {
                section.core = true;
            }
            templates.insert(
                doc_type,
                Entry {
                    full,
                    core: Some(core),
                },
            );
        }
        let dir = boundary.join(PROJECT_DIR);
        if !dir.is_dir() {
            return Ok(Self(templates));
        }
        let mut files = Vec::new();
        for entry in
            fs::read_dir(&dir).with_context(|| format!("cannot read `{}`", dir.display()))?
        {
            let path = entry
                .with_context(|| format!("cannot read `{}`", dir.display()))?
                .path();
            if path.extension().is_some_and(|ext| ext == "md") && path.is_file() {
                files.push(path);
            }
        }
        files.sort();
        let mut project_types = HashSet::new();
        for path in files {
            let source = fs::read_to_string(&path)
                .with_context(|| format!("cannot read `{}`", path.display()))?;
            let (doc_type, template) =
                parse(&source).with_context(|| format!("invalid template `{}`", path.display()))?;
            if !project_types.insert(doc_type.clone()) {
                bail!(
                    "more than one template in `{}` has type `{doc_type}`",
                    dir.display()
                );
            }
            templates.insert(
                doc_type,
                Entry {
                    full: template,
                    core: None,
                },
            );
        }
        Ok(Self(templates))
    }

    /// The full template for `doc_type`, as `docsin new` writes it.
    pub fn get(&self, doc_type: &str) -> Option<&Template> {
        self.0.get(doc_type).map(|entry| &entry.full)
    }

    /// The template a doc of `doc_type` is checked against: the full one
    /// when `strict` or for a project template, otherwise a built-in's
    /// flexible core.
    pub fn for_check(&self, doc_type: &str, strict: bool) -> Option<&Template> {
        let entry = self.0.get(doc_type)?;
        match &entry.core {
            Some(core) if !strict => Some(core),
            _ => Some(&entry.full),
        }
    }
}

impl Template {
    /// The template as a new doc: markers and the whitespace before them
    /// removed, and placeholders with a value in `values` substituted.
    pub fn render(&self, values: &BTreeMap<String, String>) -> String {
        let mut text = String::with_capacity(self.source.len());
        let mut last = 0;
        for marker in &self.markers {
            text.push_str(self.source[last..marker.start].trim_end_matches([' ', '\t']));
            last = marker.end;
        }
        text.push_str(&self.source[last..]);
        substitute(&text, values)
    }
}

/// Parses a template, returning its type.
fn parse(source: &str) -> anyhow::Result<(String, Template)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let front = frontmatter::parse(source)
        .ok_or_else(|| anyhow!("missing or unterminated front matter"))?;
    let doc_type = front
        .doc_type
        .as_ref()
        .ok_or_else(|| anyhow!("front matter has no `type`"))?
        .name
        .clone();
    let doc = markdown::parse(&frontmatter::mask(source, &front));
    let mut sections = Vec::new();
    let mut markers = Vec::new();
    for heading in doc.headings {
        let mut optional = false;
        let mut requires = Vec::new();
        for (html, range) in heading.html {
            match marker(&html)? {
                Some(Marker::Optional) => optional = true,
                Some(Marker::Requires(kind)) => requires.push(kind),
                None => continue,
            }
            markers.push(range);
        }
        let pattern = heading.text.trim().to_owned();
        sections.push(Section {
            level: heading.level,
            display: format!("{} {pattern}", "#".repeat(heading.level)),
            pattern,
            optional,
            requires,
            core: false,
        });
    }
    markers.sort_by_key(|range| range.start);
    Ok((
        doc_type,
        Template {
            sections,
            source: source.to_owned(),
            markers,
        },
    ))
}

enum Marker {
    Optional,
    Requires(BlockKind),
}

/// Reads a marker comment; other HTML is not a marker.
fn marker(html: &str) -> anyhow::Result<Option<Marker>> {
    let Some(inner) = html
        .strip_prefix("<!--")
        .and_then(|rest| rest.strip_suffix("-->"))
        .map(str::trim)
    else {
        return Ok(None);
    };
    if inner == "optional" {
        return Ok(Some(Marker::Optional));
    }
    let Some(kind) = inner.strip_prefix("requires:").map(str::trim) else {
        return Ok(None);
    };
    let kind = match kind {
        "paragraph" => BlockKind::Paragraph,
        "ordered-list" => BlockKind::OrderedList,
        "unordered-list" => BlockKind::UnorderedList,
        "code-block" => BlockKind::CodeBlock,
        "table" => BlockKind::Table,
        other => bail!(
            "unknown content kind `{other}` in `{html}` (expected paragraph, ordered-list, \
             unordered-list, code-block or table)"
        ),
    };
    Ok(Some(Marker::Requires(kind)))
}

/// Replaces `{{name}}` with `values[name]` where set.
fn substitute(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        out.push_str(&rest[..start]);
        match values.get(&after[..end]) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}
