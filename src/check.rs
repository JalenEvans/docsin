//! Per-file checks: the `missing-target`, `missing-anchor` and
//! `missing-symbol` link checks, staleness of code references against
//! `docsin.lock`, and template structure checks for typed docs.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Context;
use percent_encoding::percent_decode_str;

use crate::frontmatter::{self, FrontMatter};
use crate::lang::{self, Language, SymbolIndex};
use crate::lock::{self, Mode};
use crate::markdown::{self, Document, Link};
use crate::templates::Templates;
use crate::types::{self, Source, TypeMap};
use crate::{paths, slug, structure};

/// A code reference suffix selecting a symbol's body; it resolves like the
/// symbol itself.
const BODY_SUFFIX: &str = "?body";

pub struct Finding {
    /// The file's path relative to the working directory, as printed.
    pub path: String,
    /// The file's path relative to the boundary, as stored in the baseline.
    pub boundary_path: String,
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    /// Printed text; any paths in it are relative to the working directory.
    pub message: String,
    /// The same text with paths relative to the boundary, so it does not
    /// depend on where `docsin` runs. Baseline entries match on it.
    pub boundary_message: String,
}

/// A finding's message, whose embedded paths are rendered relative to either
/// the working directory or the boundary.
#[derive(Default)]
struct Message(Vec<Part>);

enum Part {
    Text(String),
    /// A normalized path relative to the working directory.
    Path(PathBuf),
    /// A path as in `Path`, quoted for a POSIX shell when needed, for use in
    /// a suggested command.
    ShellPath(PathBuf),
}

impl Message {
    fn text(mut self, text: impl Into<String>) -> Self {
        self.0.push(Part::Text(text.into()));
        self
    }

    fn path(mut self, path: PathBuf) -> Self {
        self.0.push(Part::Path(path));
        self
    }

    fn shell_path(mut self, path: PathBuf) -> Self {
        self.0.push(Part::ShellPath(path));
        self
    }

    fn render(&self, path: impl Fn(&Path) -> String) -> String {
        self.0
            .iter()
            .map(|part| match part {
                Part::Text(text) => text.clone(),
                Part::Path(p) => path(p),
                Part::ShellPath(p) => {
                    // A leading `-` would be read as an option.
                    let rendered = path(p);
                    if rendered.starts_with('-') {
                        shell_quote(&format!("./{rendered}"))
                    } else {
                        shell_quote(&rendered)
                    }
                }
            })
            .collect()
    }
}

pub struct Checker {
    cwd: PathBuf,
    boundary: PathBuf,
    templates: Templates,
    types: TypeMap,
    /// Entry names per directory, or `None` when it cannot be listed.
    listings: HashMap<PathBuf, Option<HashSet<OsString>>>,
    /// Heading slugs per normalized Markdown path.
    slugs: HashMap<PathBuf, HashSet<String>>,
    /// Text and symbols per normalized source path.
    symbols: HashMap<PathBuf, (String, SymbolIndex)>,
    /// Accepted fingerprints by doc, target, symbol and mode, when a lock
    /// is in use; then resolved code references are checked against it.
    lock: Option<HashMap<LockKey, String>>,
    /// Every resolved code reference, as a lock entry.
    references: Vec<lock::Entry>,
    /// Every typed doc checked: boundary-relative path, type and its source.
    typed: Vec<(String, String, Source)>,
}

type LockKey = (String, String, String, Mode);

/// Where a followed link points, with its fragment if any.
enum LinkTarget<'d> {
    /// Another file (normalized, relative to the working directory), which
    /// may not exist.
    File(PathBuf, Option<&'d str>),
    /// The linking doc itself (`#fragment`).
    SameFile(Option<&'d str>),
    /// A path that cannot name a file, such as one containing `\`.
    Nowhere,
}

impl Checker {
    /// `types` assigns types to docs without a front matter `type`; `lock`
    /// holds the accepted references when staleness is checked.
    pub fn new(
        cwd: PathBuf,
        boundary: PathBuf,
        templates: Templates,
        types: TypeMap,
        lock: Option<Vec<lock::Entry>>,
    ) -> Self {
        let lock = lock.map(|entries| {
            entries
                .into_iter()
                .map(|e| ((e.doc, e.target, e.symbol, e.mode), e.fingerprint))
                .collect()
        });
        Self {
            cwd,
            boundary,
            templates,
            types,
            listings: HashMap::new(),
            slugs: HashMap::new(),
            symbols: HashMap::new(),
            lock,
            references: Vec::new(),
            typed: Vec::new(),
        }
    }

    /// Checks every link in `path`, whose printed form is `shown`, and, when
    /// it has a type (from front matter, `[types]` or a conventional default),
    /// its structure against that type's template.
    pub fn check_file(&mut self, shown: &str, path: &Path) -> anyhow::Result<Vec<Finding>> {
        let (source, front) = read(path)?;
        let doc = markdown::parse(&source);
        self.slugs
            .entry(path.to_path_buf())
            .or_insert_with(|| heading_slugs(&doc));

        let mut issues = Vec::new();
        for link in &doc.links {
            if let Some((rule, message)) = self.check_link(path, link)? {
                issues.push((link.offset, rule, message));
            }
        }
        let boundary_path = self.boundary_display(path);
        // Front matter `type:` first, then `[types]` and the conventional
        // defaults; those were validated when loaded, so only front matter
        // can name a type without a template.
        // `type: none` makes a doc untyped, as in `[types]`. Docs outside the
        // boundary get no type from paths, which are relative to it.
        let doc_type = match front.and_then(|front| front.doc_type) {
            Some(doc_type) if doc_type.name == types::NONE => None,
            Some(doc_type) => Some((doc_type.name, doc_type.offset, Source::FrontMatter)),
            None if outside(&boundary_path) => None,
            None => self
                .types
                .type_for(&boundary_path)
                .map(|(name, source)| (name.to_owned(), 0, source)),
        };
        if let Some((name, _, source)) = &doc_type {
            self.typed
                .push((boundary_path.clone(), name.clone(), *source));
        }
        if let Some((name, offset, _)) = doc_type {
            match self.templates.for_check(&name, self.types.is_strict(&name)) {
                Some(template) => {
                    for issue in structure::check(template, &doc, source.len()) {
                        let message = Message::default().text(issue.message);
                        issues.push((issue.offset, issue.rule, message));
                    }
                }
                None => issues.push((
                    offset,
                    "unknown-type",
                    Message::default().text(format!("no template for type `{name}`")),
                )),
            }
        }

        Ok(issues
            .into_iter()
            .map(|(offset, rule, message)| {
                let (line, column) = markdown::position(&source, offset);
                Finding {
                    path: shown.to_owned(),
                    boundary_path: boundary_path.clone(),
                    line,
                    column,
                    rule,
                    message: message.render(paths::display),
                    boundary_message: message.render(|p| self.boundary_display(p)),
                }
            })
            .collect())
    }

    /// Displays a normalized (cwd-relative) path relative to the boundary.
    fn boundary_display(&self, path: &Path) -> String {
        paths::display(&paths::normalize(&self.boundary, &self.cwd.join(path)))
    }

    /// The files the relative links in the doc at `path` point to, relative
    /// to the boundary, whether or not they exist. Links within the doc
    /// itself are left out.
    pub fn link_targets(&self, path: &Path) -> anyhow::Result<Vec<String>> {
        let (source, _) = read(path)?;
        Ok(markdown::parse(&source)
            .links
            .iter()
            .filter_map(|link| match self.split_link(path, &link.dest)? {
                LinkTarget::File(target, _) => Some(self.boundary_display(&target)),
                LinkTarget::SameFile(_) | LinkTarget::Nowhere => None,
            })
            .collect())
    }

    /// Where a link from `file` to `dest` points, or `None` for links this
    /// tool does not follow (URI schemes, `//host` and empty destinations).
    fn split_link<'d>(&self, file: &Path, dest: &'d str) -> Option<LinkTarget<'d>> {
        if dest.is_empty() || dest.starts_with("//") || has_scheme(dest) {
            return None;
        }
        let (before_fragment, fragment) = match dest.split_once('#') {
            Some((before, fragment)) => (before, Some(fragment)),
            None => (dest, None),
        };
        let path_part = before_fragment
            .split_once('?')
            .map_or(before_fragment, |(path, _)| path);
        if path_part.is_empty() {
            return Some(LinkTarget::SameFile(fragment));
        }
        let decoded = percent_decode_str(path_part).decode_utf8_lossy();
        // Link paths use `/`. A `\` is a literal character, which no file
        // name can contain on Windows, where it would otherwise be read as a
        // separator; such a link resolves nowhere on any platform.
        if decoded.contains('\\') {
            return Some(LinkTarget::Nowhere);
        }
        let joined = match decoded.strip_prefix('/') {
            Some(from_root) => PathBuf::from(from_root),
            None => file.parent().unwrap_or(Path::new("")).join(&*decoded),
        };
        Some(LinkTarget::File(
            paths::normalize(&self.cwd, &joined),
            fragment,
        ))
    }

    fn check_link(
        &mut self,
        file: &Path,
        link: &Link,
    ) -> anyhow::Result<Option<(&'static str, Message)>> {
        let dest = link.dest.as_str();
        let (target, fragment) = match self.split_link(file, dest) {
            None => return Ok(None),
            Some(LinkTarget::SameFile(fragment)) => (file.to_path_buf(), fragment),
            Some(LinkTarget::File(target, fragment)) if self.exists(&target) => (target, fragment),
            Some(LinkTarget::File(..) | LinkTarget::Nowhere) => {
                return Ok(Some((
                    "missing-target",
                    Message::default().text(format!("link target `{dest}` does not exist")),
                )));
            }
        };

        let Some(fragment) = fragment.filter(|f| !f.is_empty()) else {
            return Ok(None);
        };
        if !paths::fs_path(&target).is_file() {
            return Ok(None);
        }
        if let Some(language) = lang::for_path(&target) {
            return self.check_code_reference(file, target, fragment, language);
        }
        if !paths::is_markdown(&target) {
            return Ok(None);
        }
        let slugs = self.slugs_of(&target)?;
        let decoded = percent_decode_str(fragment).decode_utf8_lossy();
        if slugs.contains(fragment) || slugs.contains(decoded.as_ref()) {
            return Ok(None);
        }
        Ok(Some((
            "missing-anchor",
            Message::default()
                .text(format!("anchor `#{fragment}` not found in `"))
                .path(target)
                .text("`"),
        )))
    }

    /// Checks existence component by component against the actual directory
    /// entries, so the check stays case-sensitive on case-insensitive
    /// filesystems.
    fn exists(&mut self, path: &Path) -> bool {
        let mut current = PathBuf::new();
        for component in path.components() {
            if let Component::Normal(name) = component {
                let dir = paths::fs_path(&current).to_path_buf();
                let listing = self.listings.entry(dir).or_insert_with_key(|dir| {
                    let entries = fs::read_dir(dir).ok()?;
                    Some(entries.filter_map(|e| Some(e.ok()?.file_name())).collect())
                });
                if !listing.as_ref().is_some_and(|names| names.contains(name)) {
                    return false;
                }
            }
            current.push(component);
        }
        true
    }

    /// Checks a code reference from `file` to the existing source file
    /// `target`: the fragment is a symbol path, optionally followed by
    /// `?body`. A resolved reference is recorded for `docsin accept` and,
    /// when a lock was loaded, compared with it.
    fn check_code_reference(
        &mut self,
        file: &Path,
        target: PathBuf,
        fragment: &str,
        language: &dyn Language,
    ) -> anyhow::Result<Option<(&'static str, Message)>> {
        let (symbol, mode) = match fragment.strip_suffix(BODY_SUFFIX) {
            Some(symbol) => (symbol, Mode::Body),
            None => (fragment, Mode::Signature),
        };
        let decoded = percent_decode_str(symbol).decode_utf8_lossy();
        let (source, index) = self.symbols_of(&target, language)?;
        let fingerprint = lock::fingerprint(source, index, symbol, mode)
            .or_else(|| lock::fingerprint(source, index, &decoded, mode));
        let Some(fingerprint) = fingerprint else {
            return Ok(Some((
                "missing-symbol",
                Message::default()
                    .text(format!("symbol `{fragment}` not found in `"))
                    .path(target)
                    .text("`"),
            )));
        };

        let reference = lock::Entry {
            doc: self.boundary_display(file),
            target: self.boundary_display(&target),
            symbol: symbol.to_owned(),
            mode,
            fingerprint,
        };
        let finding = self.lock.as_ref().and_then(|lock| {
            let key = (
                reference.doc.clone(),
                reference.target.clone(),
                reference.symbol.clone(),
                reference.mode,
            );
            match lock.get(&key) {
                None => Some((
                    "unlocked-reference",
                    Message::default()
                        .text(format!("`{symbol}` in `"))
                        .path(target.clone())
                        .text(format!("` is not in {}; review `", lock::FILE_NAME))
                        .path(file.to_path_buf())
                        .text("`, then run `docsin accept ")
                        .shell_path(file.to_path_buf())
                        .text("`"),
                )),
                Some(accepted) if *accepted != reference.fingerprint => Some((
                    "stale-reference",
                    Message::default()
                        .text(format!("`{symbol}` in `"))
                        .path(target.clone())
                        .text("` changed since it was accepted; review `")
                        .path(file.to_path_buf())
                        .text("` against it, then run `docsin accept ")
                        .shell_path(file.to_path_buf())
                        .text("`"),
                )),
                Some(_) => None,
            }
        });
        self.references.push(reference);
        Ok(finding)
    }

    /// The resolved code references seen so far, for `docsin accept`, and
    /// the typed docs checked (path, type, source).
    pub fn into_results(self) -> (Vec<lock::Entry>, Vec<(String, String, Source)>) {
        (self.references, self.typed)
    }

    /// The text and symbols of the source file at `path`, indexed once per
    /// run.
    fn symbols_of(
        &mut self,
        path: &Path,
        language: &dyn Language,
    ) -> anyhow::Result<&(String, SymbolIndex)> {
        if !self.symbols.contains_key(path) {
            let shown = paths::display(path);
            let bytes =
                fs::read(paths::fs_path(path)).with_context(|| format!("cannot read `{shown}`"))?;
            let source = String::from_utf8(bytes)
                .with_context(|| format!("`{shown}` is not valid UTF-8"))?;
            let index = lang::index(language, &source)
                .with_context(|| format!("cannot index {} file `{shown}`", language.name()))?;
            self.symbols.insert(path.to_path_buf(), (source, index));
        }
        Ok(&self.symbols[path])
    }

    fn slugs_of(&mut self, path: &Path) -> anyhow::Result<&HashSet<String>> {
        if !self.slugs.contains_key(path) {
            let doc = markdown::parse(&read(path)?.0);
            self.slugs.insert(path.to_path_buf(), heading_slugs(&doc));
        }
        Ok(&self.slugs[path])
    }
}

/// `text` as one POSIX shell word: unchanged when it only has characters
/// from `[A-Za-z0-9._/-]`, otherwise in single quotes, with each `'` written
/// as `'\''`.
fn shell_quote(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'));
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// Whether a boundary-relative path (as displayed) lies outside the
/// boundary: absolute, or starting with `..`.
fn outside(path: &str) -> bool {
    let path = Path::new(path);
    path.has_root()
        || matches!(
            path.components().next(),
            Some(Component::ParentDir | Component::Prefix(_))
        )
}

fn heading_slugs(doc: &Document) -> HashSet<String> {
    slug::unique_slugs(doc.headings.iter().map(|h| h.text.as_str()))
}

/// Reads a Markdown file, dropping a leading byte order mark so it neither
/// hides a first-line heading nor shifts first-line columns. Front matter is
/// returned separately and blanked out of the source, keeping offsets.
fn read(path: &Path) -> anyhow::Result<(String, Option<FrontMatter>)> {
    let bytes = fs::read(paths::fs_path(path))
        .with_context(|| format!("cannot read `{}`", paths::display(path)))?;
    let source = String::from_utf8(bytes)
        .with_context(|| format!("`{}` is not valid UTF-8", paths::display(path)))?;
    let source = match source.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => source,
    };
    Ok(match frontmatter::parse(&source) {
        Some(front) => (frontmatter::mask(&source, &front), Some(front)),
        None => (source, None),
    })
}

/// Returns true when `dest` starts with a URI scheme such as `https:`.
fn has_scheme(dest: &str) -> bool {
    let Some((scheme, _)) = dest.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}
