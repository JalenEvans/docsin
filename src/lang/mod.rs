//! Source languages that docs can reference symbols in, such as
//! `[x](Svc.cs#Svc.Submit)`.
//!
//! Each language parses a file into a [`SymbolIndex`]; the registry picks the
//! language by file extension. Adding a language means implementing
//! [`Language`] and listing it in [`LANGUAGES`].

mod csharp;

use std::ops::Range;
use std::path::Path;

/// A source language whose files can be the target of code references.
pub trait Language: Sync {
    /// A human-readable name, such as `C#`.
    fn name(&self) -> &'static str;

    /// File extensions without the dot, such as `["cs"]`. Matched exactly.
    fn extensions(&self) -> &'static [&'static str];

    /// Indexes the addressable symbols in `source`. Byte offsets in the result
    /// refer to `source`. Syntax errors must not hide symbols that parse.
    fn index(&self, source: &str) -> anyhow::Result<SymbolIndex>;
}

/// Every supported language.
static LANGUAGES: &[&dyn Language] = &[&csharp::CSharp];

/// The language for files with `path`'s extension, if any.
pub fn for_path(path: &Path) -> Option<&'static dyn Language> {
    let ext = path.extension()?.to_str()?;
    LANGUAGES
        .iter()
        .copied()
        .find(|lang| lang.extensions().contains(&ext))
}

/// Indexes `source` with `language`. A leading byte order mark is blanked to
/// spaces of the same byte length, so parsers never see it and offsets still
/// refer to the file's bytes.
pub fn index(language: &dyn Language, source: &str) -> anyhow::Result<SymbolIndex> {
    match source.strip_prefix('\u{feff}') {
        Some(rest) => language.index(&format!("{}{rest}", " ".repeat('\u{feff}'.len_utf8()))),
        None => language.index(source),
    }
}

#[derive(Debug)]
pub struct Symbol {
    /// Every dotted path that names this symbol, such as `Svc.Submit` and
    /// `Shop.Orders.Svc.Submit`. Matched exactly and case-sensitively.
    pub paths: Vec<String>,
    /// The whole declaration.
    pub span: Range<usize>,
    /// The declaration up to its body, or all of it when it has none.
    pub signature: Range<usize>,
}

/// The symbols in one file, plus where its tokens are.
#[derive(Debug, Default)]
pub struct SymbolIndex {
    pub symbols: Vec<Symbol>,
    /// Byte ranges of every token that is not a comment, in source order.
    /// Content comparisons use these, so whitespace, formatting and
    /// comments never count.
    pub tokens: Vec<Range<usize>>,
}

impl SymbolIndex {
    /// Symbols named by `path`; several when it names overloads.
    pub fn resolve<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Symbol> + 'a {
        self.symbols
            .iter()
            .filter(move |symbol| symbol.paths.iter().any(|p| p == path))
    }

    /// The tokens inside `range` of `source` (the indexed text), each as
    /// `{byte length}:{text}` with line endings normalized to `\n`, so the
    /// encoding is unambiguous and independent of CRLF or LF checkouts.
    pub fn encode_tokens(&self, source: &str, range: Range<usize>) -> String {
        let first = self.tokens.partition_point(|t| t.start < range.start);
        let mut out = String::new();
        for token in self.tokens[first..]
            .iter()
            .take_while(|t| t.end <= range.end)
        {
            let text = source[token.clone()]
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            out.push_str(&format!("{}:{text}", text.len()));
        }
        out
    }
}
