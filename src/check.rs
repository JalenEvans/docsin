//! The `missing-target` and `missing-anchor` link checks.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Context;
use percent_encoding::percent_decode_str;

use crate::markdown::{self, Link};
use crate::paths;
use crate::slug;

pub struct Finding {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    pub message: String,
}

pub struct Checker {
    cwd: PathBuf,
    /// Entry names per directory, or `None` when it cannot be listed.
    listings: HashMap<PathBuf, Option<HashSet<OsString>>>,
    /// Heading slugs per normalized Markdown path.
    slugs: HashMap<PathBuf, HashSet<String>>,
}

impl Checker {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            listings: HashMap::new(),
            slugs: HashMap::new(),
        }
    }

    /// Checks every link in `path`, whose printed form is `shown`.
    pub fn check_file(&mut self, shown: &str, path: &Path) -> anyhow::Result<Vec<Finding>> {
        let source = read(path)?;
        let doc = markdown::parse(&source);
        self.slugs
            .entry(path.to_path_buf())
            .or_insert_with(|| slug::unique_slugs(doc.headings.iter().map(String::as_str)));

        let mut findings = Vec::new();
        for link in &doc.links {
            if let Some((rule, message)) = self.check_link(path, link)? {
                let (line, column) = markdown::position(&source, link.offset);
                findings.push(Finding {
                    path: shown.to_owned(),
                    line,
                    column,
                    rule,
                    message,
                });
            }
        }
        Ok(findings)
    }

    fn check_link(
        &mut self,
        file: &Path,
        link: &Link,
    ) -> anyhow::Result<Option<(&'static str, String)>> {
        let dest = link.dest.as_str();
        if dest.is_empty() || dest.starts_with("//") || has_scheme(dest) {
            return Ok(None);
        }
        let (before_fragment, fragment) = match dest.split_once('#') {
            Some((before, fragment)) => (before, Some(fragment)),
            None => (dest, None),
        };
        let path_part = before_fragment
            .split_once('?')
            .map_or(before_fragment, |(path, _)| path);

        let target = if path_part.is_empty() {
            file.to_path_buf()
        } else {
            let decoded = percent_decode_str(path_part).decode_utf8_lossy();
            let joined = match decoded.strip_prefix('/') {
                Some(from_root) => PathBuf::from(from_root),
                None => file.parent().unwrap_or(Path::new("")).join(&*decoded),
            };
            let target = paths::normalize(&self.cwd, &joined);
            if !self.exists(&target) {
                return Ok(Some((
                    "missing-target",
                    format!("link target `{dest}` does not exist"),
                )));
            }
            target
        };

        let Some(fragment) = fragment.filter(|f| !f.is_empty()) else {
            return Ok(None);
        };
        if !paths::is_markdown(&target) || !paths::fs_path(&target).is_file() {
            return Ok(None);
        }
        let slugs = self.slugs_of(&target)?;
        let decoded = percent_decode_str(fragment).decode_utf8_lossy();
        if slugs.contains(fragment) || slugs.contains(decoded.as_ref()) {
            return Ok(None);
        }
        Ok(Some((
            "missing-anchor",
            format!(
                "anchor `#{fragment}` not found in `{}`",
                paths::display(&target)
            ),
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

    fn slugs_of(&mut self, path: &Path) -> anyhow::Result<&HashSet<String>> {
        if !self.slugs.contains_key(path) {
            let doc = markdown::parse(&read(path)?);
            let slugs = slug::unique_slugs(doc.headings.iter().map(String::as_str));
            self.slugs.insert(path.to_path_buf(), slugs);
        }
        Ok(&self.slugs[path])
    }
}

/// Reads a Markdown file, dropping a leading byte order mark so it neither
/// hides a first-line heading nor shifts first-line columns.
fn read(path: &Path) -> anyhow::Result<String> {
    let bytes = fs::read(paths::fs_path(path))
        .with_context(|| format!("cannot read `{}`", paths::display(path)))?;
    let source = String::from_utf8(bytes)
        .with_context(|| format!("`{}` is not valid UTF-8", paths::display(path)))?;
    Ok(match source.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => source,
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
