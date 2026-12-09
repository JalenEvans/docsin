//! Doc types by path: the `[types]` table of `docsin.toml`, then the
//! conventional defaults (such as `README.md` as a readme).
//!
//! A doc's front matter `type:` takes precedence over both; see `check`.

use anyhow::{Context, bail};
use globset::{Glob, GlobBuilder, GlobMatcher};

use crate::config::{self, Config, Strict};
use crate::templates::Templates;

/// The `[types]` value that makes matching docs untyped.
pub const NONE: &str = "none";

/// Conventional files and their types, used unless `conventions = false`.
const CONVENTIONS: [(&str, &str); 5] = [
    ("README.md", "readme"),
    ("CONTRIBUTING.md", "contributing"),
    ("ARCHITECTURE.md", "architecture"),
    ("docs/adr/*.md", "adr"),
    ("doc/adr/*.md", "adr"),
];

pub struct TypeMap {
    /// From `[types]`, in file order; `None` for `none`.
    mapped: Vec<(GlobMatcher, Option<String>)>,
    /// The conventional defaults, empty when disabled.
    defaults: Vec<(GlobMatcher, String)>,
    /// Which types are checked against their full template.
    strict: Strict,
}

impl TypeMap {
    /// Compiles `config`'s `[types]` and the defaults, and takes its `strict`
    /// setting. An invalid pattern, or a mapped or strict type with no
    /// built-in or project template, is an error.
    pub fn new(config: &Config, templates: &Templates) -> anyhow::Result<Self> {
        if let Strict::Types(types) = &config.strict
            && let Some(unknown) = types
                .iter()
                .find(|t| *t == NONE || templates.get(t).is_none())
        {
            bail!(
                "no template for type `{unknown}`, listed in `strict` of {}",
                config::FILE_NAME
            );
        }
        let mut mapped = Vec::new();
        for (pattern, doc_type) in &config.types {
            let matcher = matcher(pattern).with_context(|| {
                format!(
                    "invalid pattern `{pattern}` in [types] of {}",
                    config::FILE_NAME
                )
            })?;
            if doc_type == NONE {
                mapped.push((matcher, None));
                continue;
            }
            if templates.get(doc_type).is_none() {
                bail!(
                    "no template for type `{doc_type}`, mapped from `{pattern}` in [types] of {}",
                    config::FILE_NAME
                );
            }
            mapped.push((matcher, Some(doc_type.clone())));
        }
        let mut defaults = Vec::new();
        if config.conventions {
            for (pattern, doc_type) in CONVENTIONS {
                defaults.push((matcher(pattern)?, doc_type.to_owned()));
            }
        }
        Ok(Self {
            mapped,
            defaults,
            strict: config.strict.clone(),
        })
    }

    /// Whether docs of `doc_type` are checked against its full template.
    pub fn is_strict(&self, doc_type: &str) -> bool {
        self.strict.applies_to(doc_type)
    }

    /// The type for the doc at `path` (relative to the boundary, with `/`
    /// separators): the last matching `[types]` pattern's, or else a
    /// conventional default's. A `none` match leaves the doc untyped.
    /// Also says whether the type came from a conventional default.
    pub fn type_for(&self, path: &str) -> Option<(&str, Source)> {
        if let Some((_, doc_type)) = self.mapped.iter().rev().find(|(m, _)| m.is_match(path)) {
            return doc_type.as_deref().map(|t| (t, Source::Mapped));
        }
        self.defaults
            .iter()
            .find(|(m, _)| m.is_match(path))
            .map(|(_, doc_type)| (doc_type.as_str(), Source::Convention))
    }
}

/// Where a doc's type came from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    FrontMatter,
    /// The `[types]` table.
    Mapped,
    /// A conventional default, such as `README.md` as a readme.
    Convention,
}

/// An anchored, case-sensitive glob over `/`-separated paths: `*` stays
/// within one directory, `**` crosses any number (including none).
fn matcher(pattern: &str) -> anyhow::Result<GlobMatcher> {
    let glob: Glob = GlobBuilder::new(pattern).literal_separator(true).build()?;
    Ok(glob.compile_matcher())
}
