//! Extracts links, headings and content blocks from Markdown source.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// A link or image destination and the byte offset of its opening
/// `[`, `!` or `<`.
pub struct Link {
    pub dest: String,
    pub offset: usize,
}

pub struct Heading {
    /// 1 for `#` through 6 for `######`.
    pub level: usize,
    /// Visible text: text and code spans, without image alt text or HTML.
    pub text: String,
    /// Byte offset where the heading starts.
    pub offset: usize,
    /// Inline HTML inside the heading (such as comments), with its byte range.
    pub html: Vec<(String, Range<usize>)>,
}

/// Kinds of content block a template section can require.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// A paragraph outside list items.
    Paragraph,
    OrderedList,
    UnorderedList,
    CodeBlock,
    Table,
}

/// Links, headings and content blocks, each in document order.
#[derive(Default)]
pub struct Document {
    pub links: Vec<Link>,
    pub headings: Vec<Heading>,
    /// Content blocks at any depth, with the byte offset each starts at.
    pub blocks: Vec<(BlockKind, usize)>,
}

pub fn parse(source: &str) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let mut doc = Document::default();
    let mut heading: Option<Heading> = None;
    // Image alt text contributes nothing to a heading's anchor.
    let mut image_depth = 0usize;
    // Paragraphs inside list items belong to the list, not the section.
    let mut item_depth = 0usize;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match &event {
            Event::Start(Tag::Image { .. }) => image_depth += 1,
            Event::End(TagEnd::Image) => image_depth -= 1,
            Event::Start(Tag::Item) => item_depth += 1,
            Event::End(TagEnd::Item) => item_depth -= 1,
            _ => {}
        }
        let block = match &event {
            Event::Start(Tag::Paragraph) if item_depth == 0 => Some(BlockKind::Paragraph),
            Event::Start(Tag::List(Some(_))) => Some(BlockKind::OrderedList),
            Event::Start(Tag::List(None)) => Some(BlockKind::UnorderedList),
            Event::Start(Tag::CodeBlock(_)) => Some(BlockKind::CodeBlock),
            Event::Start(Tag::Table(_)) => Some(BlockKind::Table),
            _ => None,
        };
        if let Some(kind) = block {
            doc.blocks.push((kind, range.start));
        }
        match event {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            })
            | Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            }) => {
                if link_type != LinkType::Email {
                    doc.links.push(Link {
                        dest: dest_url.into_string(),
                        offset: range.start,
                    });
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(Heading {
                    level: level as usize,
                    text: String::new(),
                    offset: range.start,
                    html: Vec::new(),
                });
            }
            Event::End(TagEnd::Heading(_)) => doc.headings.extend(heading.take()),
            Event::Text(text) | Event::Code(text) => {
                if let Some(heading) = heading.as_mut().filter(|_| image_depth == 0) {
                    heading.text.push_str(&text);
                }
            }
            Event::InlineHtml(html) => {
                if let Some(heading) = heading.as_mut() {
                    heading.html.push((html.into_string(), range));
                }
            }
            _ => {}
        }
    }
    doc
}

/// Converts a byte offset to a 1-based line and character column.
pub fn position(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}
