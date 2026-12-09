//! YAML front matter at the very top of a Markdown file.
//!
//! Only the top-level `type` scalar is read, so this parses just that line
//! instead of depending on a YAML library. Top-level keys start at column 0;
//! nested and block-scalar content is indented, so it cannot be mistaken for
//! a top-level `type`.

/// A front matter block delimited by `---` lines.
pub struct FrontMatter {
    /// Byte length of the block, including its closing delimiter line.
    pub len: usize,
    /// The top-level `type` value, if present and non-empty.
    pub doc_type: Option<DocType>,
}

pub struct DocType {
    pub name: String,
    /// Byte offset of the start of the `type:` line.
    pub offset: usize,
}

/// Parses front matter starting on the first line: a `---` line, then lines
/// up to a closing `---` or `...` line. Returns `None` when the first line is
/// not `---` or the block is never closed.
pub fn parse(source: &str) -> Option<FrontMatter> {
    let mut lines = lines_with_offsets(source);
    let (_, first) = lines.next()?;
    if trim_eol(first) != "---" {
        return None;
    }
    let mut doc_type = None;
    for (offset, line) in lines {
        let content = trim_eol(line);
        if content == "---" || content == "..." {
            return Some(FrontMatter {
                len: offset + line.len(),
                doc_type,
            });
        }
        if doc_type.is_none() {
            doc_type = type_value(content).map(|name| DocType { name, offset });
        }
    }
    None
}

/// Replaces the front matter with spaces, keeping line breaks, so Markdown
/// parsing ignores it while byte offsets and line numbers stay unchanged:
/// each character becomes as many spaces as it has UTF-8 bytes.
pub fn mask(source: &str, front: &FrontMatter) -> String {
    let (block, rest) = source.split_at(front.len);
    let mut out = String::with_capacity(source.len());
    for c in block.chars() {
        if c == '\n' {
            out.push('\n');
        } else {
            out.extend(std::iter::repeat_n(' ', c.len_utf8()));
        }
    }
    out.push_str(rest);
    out
}

/// Lines including their `\n`, with the byte offset each starts at.
fn lines_with_offsets(source: &str) -> impl Iterator<Item = (usize, &str)> {
    source.split_inclusive('\n').scan(0, |offset, line| {
        let start = *offset;
        *offset += line.len();
        Some((start, line))
    })
}

fn trim_eol(line: &str) -> &str {
    line.trim_end_matches(['\n', '\r']).trim_end()
}

/// The value of a top-level `type: value` line: unquoted, without a trailing
/// `# comment`. `None` for other lines or an empty value.
fn type_value(line: &str) -> Option<String> {
    let value = line.strip_prefix("type:")?.trim();
    let value = if let Some(quoted) = quoted(value, '"').or_else(|| quoted(value, '\'')) {
        quoted
    } else {
        // In plain YAML scalars a comment starts at ` #`.
        value.split(" #").next().unwrap_or("").trim()
    };
    (!value.is_empty()).then(|| value.to_owned())
}

fn quoted(value: &str, quote: char) -> Option<&str> {
    let inner = value.strip_prefix(quote)?;
    let end = inner.find(quote)?;
    Some(&inner[..end])
}
