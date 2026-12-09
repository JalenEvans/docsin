//! Extracts links and headings from Markdown source.

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// A link or image destination and the byte offset of its opening
/// `[`, `!` or `<`.
pub struct Link {
    pub dest: String,
    pub offset: usize,
}

/// Links and the visible text of each heading, in document order.
#[derive(Default)]
pub struct Document {
    pub links: Vec<Link>,
    pub headings: Vec<String>,
}

pub fn parse(source: &str) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let mut doc = Document::default();
    let mut heading: Option<String> = None;
    // Image alt text contributes nothing to a heading's anchor.
    let mut image_depth = 0usize;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match &event {
            Event::Start(Tag::Image { .. }) => image_depth += 1,
            Event::End(TagEnd::Image) => image_depth -= 1,
            _ => {}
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
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::End(TagEnd::Heading(_)) => doc.headings.extend(heading.take()),
            Event::Text(text) | Event::Code(text) => {
                if let Some(heading) = heading.as_mut().filter(|_| image_depth == 0) {
                    heading.push_str(&text);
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
