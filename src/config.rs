//! The optional `docsin.toml` at the ignore boundary.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::Context;
use serde::Deserialize;

pub const FILE_NAME: &str = "docsin.toml";

pub struct Config {
    /// Gitignore-style patterns, rooted at the config file's directory.
    pub exclude: Vec<String>,
    /// Doc types by glob pattern over boundary-relative paths, in file order
    /// (a later matching pattern wins). A type of `none` means untyped.
    pub types: Vec<(String, String)>,
    /// Whether conventional files (such as `README.md`) get a type by default.
    pub conventions: bool,
    /// Which built-in types are checked against their full template instead
    /// of their flexible core.
    pub strict: Strict,
}

/// The `strict` setting: `true` or `false` for every built-in type, or a
/// list of the types to check strictly.
#[derive(Clone, Deserialize)]
#[serde(
    untagged,
    expecting = "`strict` must be true, false, or a list of doc type names"
)]
pub enum Strict {
    All(bool),
    Types(Vec<String>),
}

impl Default for Strict {
    fn default() -> Self {
        Strict::All(false)
    }
}

impl Strict {
    /// Whether `doc_type` is checked against its full template.
    pub fn applies_to(&self, doc_type: &str) -> bool {
        match self {
            Strict::All(all) => *all,
            Strict::Types(types) => types.iter().any(|t| t == doc_type),
        }
    }
}

/// The file as validated by serde: unknown keys and wrong value types are
/// errors. TOML tables carry no order here, so `[types]`'s order is read
/// separately.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    types: BTreeMap<String, String>,
    #[serde(default = "enabled")]
    conventions: bool,
    #[serde(default)]
    strict: Strict,
}

fn enabled() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            exclude: Vec::new(),
            types: Vec::new(),
            conventions: true,
            strict: Strict::default(),
        }
    }
}

/// Reads `docsin.toml` in `dir`; a missing file is an empty config.
pub fn load(dir: &Path) -> anyhow::Result<Config> {
    let path = dir.join(FILE_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Config::default()),
        Err(err) => return Err(err).with_context(|| format!("cannot read `{}`", path.display())),
    };
    let invalid = || format!("invalid `{}`", path.display());
    let mut raw: Raw = toml::from_str(&text).with_context(invalid)?;
    let document: toml_edit::DocumentMut = text.parse().with_context(invalid)?;
    let order: Vec<String> = document
        .get("types")
        .and_then(toml_edit::Item::as_table_like)
        .map(|table| table.iter().map(|(key, _)| key.to_owned()).collect())
        .unwrap_or_default();
    let types = order
        .into_iter()
        .filter_map(|pattern: String| {
            let doc_type = raw.types.remove(&pattern)?;
            Some((pattern, doc_type))
        })
        .collect();
    Ok(Config {
        exclude: raw.exclude,
        types,
        conventions: raw.conventions,
        strict: raw.strict,
    })
}
