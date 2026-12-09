//! `docsin.lock`: fingerprints of the code that docs reference, accepted by
//! `docsin accept`, so `check` can report references whose code changed.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::atomic;
use crate::lang::SymbolIndex;

pub const FILE_NAME: &str = "docsin.lock";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockFile {
    version: u32,
    references: Vec<Entry>,
}

/// What part of a symbol a reference covers: its declaration without the
/// body (`#Type.Member`), or all of it (`#Type.Member?body`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    // Declared in name order, so entries sort by the mode's name.
    Body,
    Signature,
}

/// One accepted code reference.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The referencing doc, relative to the boundary with `/` separators.
    pub doc: String,
    /// The referenced source file, relative to the boundary.
    pub target: String,
    /// The symbol path as written, without `?body`.
    pub symbol: String,
    pub mode: Mode,
    /// SHA-256 of the covered code's tokens, as 64 lowercase hex digits.
    pub fingerprint: String,
}

/// Reads the lock in `dir`; `None` when there is none. Any malformed lock is
/// an error.
pub fn load(dir: &Path) -> anyhow::Result<Option<Vec<Entry>>> {
    let path = dir.join(FILE_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("cannot read `{}`", path.display())),
    };
    parse(&text, &path.display().to_string()).map(Some)
}

/// Parses lock text read from `source` (named in errors). Any malformed lock
/// is an error.
pub fn parse(text: &str, source: &str) -> anyhow::Result<Vec<Entry>> {
    let invalid = || format!("invalid `{source}`");
    // Check the version before the schema, which may differ between versions.
    let value: serde_json::Value = serde_json::from_str(text).with_context(invalid)?;
    let version = value.get("version");
    if let Some(version) = version.filter(|v| v.as_u64() != Some(VERSION.into())) {
        bail!("unsupported lock version {version} in `{source}` (expected {VERSION})");
    }
    let lock: LockFile = serde_json::from_value(value).with_context(invalid)?;
    if let Some(entry) = lock
        .references
        .iter()
        .find(|e| !is_fingerprint(&e.fingerprint))
    {
        bail!(
            "invalid `{source}`: fingerprint `{}` is not 64 lowercase hex digits",
            entry.fingerprint
        );
    }
    Ok(lock.references)
}

/// Writes `text` (from [`render`]) as the lock in `dir`, replacing any
/// existing lock atomically.
pub fn write(dir: &Path, text: &str) -> anyhow::Result<()> {
    let path = dir.join(FILE_NAME);
    atomic::write(&path, text.as_bytes())
        .with_context(|| format!("cannot write `{}`", path.display()))
}

/// The lock file's content for `entries`, sorted by doc, target, symbol and
/// mode and without duplicates.
pub fn render(mut entries: Vec<Entry>) -> anyhow::Result<String> {
    entries.sort();
    entries.dedup();
    let lock = LockFile {
        version: VERSION,
        references: entries,
    };
    let mut text = serde_json::to_string_pretty(&lock).context("cannot encode the lock")?;
    text.push('\n');
    Ok(text)
}

/// The fingerprint of every symbol `path` names in `index`, or `None` when
/// it names none. Each symbol's covered code (its signature, or with `Body`
/// its whole declaration) is encoded as its length-prefixed tokens, so
/// comments, whitespace, formatting and line endings do not count. Overloads'
/// encodings are sorted, so their order in the file does not count either,
/// and length-prefixed before hashing, so the combination is unambiguous.
pub fn fingerprint(source: &str, index: &SymbolIndex, path: &str, mode: Mode) -> Option<String> {
    let mut encoded: Vec<String> = index
        .resolve(path)
        .map(|symbol| {
            let range = match mode {
                Mode::Signature => symbol.signature.clone(),
                Mode::Body => symbol.span.clone(),
            };
            index.encode_tokens(source, range)
        })
        .collect();
    if encoded.is_empty() {
        return None;
    }
    encoded.sort();
    let mut hasher = Sha256::new();
    for text in &encoded {
        hasher.update(format!("{}:", text.len()).as_bytes());
        hasher.update(text.as_bytes());
    }
    let digest = hasher.finalize();
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn is_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
