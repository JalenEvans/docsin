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

#[allow(dead_code)] // Kinds and spans are for checks that read symbol content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    /// A class, struct, interface, record, enum, delegate or similar.
    Type,
    Method,
    Constructor,
    Property,
    Field,
    Event,
    EnumMember,
}

#[allow(dead_code)] // Kinds and spans are for checks that read symbol content.
#[derive(Debug)]
pub struct Symbol {
    /// Every dotted path that names this symbol, such as `Svc.Submit` and
    /// `Shop.Orders.Svc.Submit`. Matched exactly and case-sensitively.
    pub paths: Vec<String>,
    pub kind: SymbolKind,
    /// The whole declaration.
    pub span: Range<usize>,
    /// The declaration up to its body, or all of it when it has none.
    pub signature: Range<usize>,
    /// The body (block, accessors or expression body), if any.
    pub body: Option<Range<usize>>,
}

/// The symbols in one file, plus where its comments are.
#[derive(Debug, Default)]
pub struct SymbolIndex {
    pub symbols: Vec<Symbol>,
    /// Byte ranges of every comment, so content checks can skip them.
    #[allow(dead_code)] // Read by checks that compare symbol content.
    pub comments: Vec<Range<usize>>,
}

impl SymbolIndex {
    /// Symbols named by `path`; several when it names overloads.
    pub fn resolve<'a>(&'a self, path: &'a str) -> impl Iterator<Item = &'a Symbol> + 'a {
        self.symbols
            .iter()
            .filter(move |symbol| symbol.paths.iter().any(|p| p == path))
    }
}
