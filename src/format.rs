//! `docsin fmt`: Markdown formatting by rumdl's fixable rules.
//!
//! Only rumdl's library fix loop runs; its external code-block tools are
//! never invoked (they live in rumdl's CLI, not in this path).

use std::path::Path;

use anyhow::{Context, anyhow, bail};
use rumdl_lib::config::{Config, MarkdownFlavor, SourcedConfig, default_registry};
use rumdl_lib::document_run::DocumentRun;
use rumdl_lib::rule::Rule;
use rumdl_lib::rules::{all_rules, filter_rules, filter_rules_for_file};

use crate::frontmatter;

/// rumdl's configuration file, read only at the boundary.
const CONFIG_FILE: &str = ".rumdl.toml";
/// The fix passes rumdl itself allows a formatter run.
const MAX_ITERATIONS: usize = 100;

pub struct Formatter {
    config: Config,
    /// The config and enabled rules per Markdown flavor, built on first use.
    /// Some rules take settings from the flavor when built (MD007 enforces
    /// four-space nesting for MkDocs), so a file whose `per-file-flavor`
    /// differs from the global flavor needs rules built for its own.
    by_flavor: Vec<FlavorRules>,
}

struct FlavorRules {
    flavor: MarkdownFlavor,
    config: Config,
    rules: Vec<Box<dyn Rule>>,
}

/// Where a document is, for rumdl.
pub struct DocumentPath<'a> {
    /// Relative to the boundary (rumdl's project root) with `/` separators,
    /// for matching per-file settings such as `per-file-ignores`.
    pub relative: &'a Path,
    /// Absolute, for rules that read the filesystem.
    pub absolute: &'a Path,
}

impl Formatter {
    /// Uses `.rumdl.toml` in `boundary` if present, otherwise rumdl's
    /// defaults. Nothing else is read: no user-level config, and no search
    /// from the working directory. Validation warnings go to stderr.
    pub fn load(boundary: &Path) -> anyhow::Result<Self> {
        let (config, warnings) = load_config(boundary)?;
        let path = boundary.join(CONFIG_FILE);
        for warning in warnings {
            eprintln!("warning: `{}`: {warning}", path.display());
        }
        Ok(Self {
            config,
            by_flavor: Vec::new(),
        })
    }
}

/// Whether `boundary` has a `.rumdl.toml`, and if so its validation warnings;
/// an invalid one is an error. Prints nothing.
pub fn check_config(boundary: &Path) -> anyhow::Result<Option<Vec<String>>> {
    if !boundary.join(CONFIG_FILE).is_file() {
        return Ok(None);
    }
    load_config(boundary).map(|(_, warnings)| Some(warnings))
}

/// `.rumdl.toml` in `boundary`, or rumdl's defaults, with any validation
/// warnings.
fn load_config(boundary: &Path) -> anyhow::Result<(Config, Vec<String>)> {
    let path = boundary.join(CONFIG_FILE);
    let explicit = if path.is_file() {
        let path = path
            .to_str()
            .ok_or_else(|| anyhow!("`{}` is not a UTF-8 path", path.display()))?;
        Some(path.to_owned())
    } else {
        None
    };
    let invalid = || format!("invalid `{}`", path.display());
    let sourced = SourcedConfig::load_with_discovery(explicit.as_deref(), None, true)
        .with_context(invalid)?;
    let (config, warnings) = sourced
        .validate_into(default_registry())
        .with_context(invalid)?;
    Ok((config, warnings.into_iter().map(|w| w.message).collect()))
}

impl Formatter {
    /// The formatted form of `source`, the content of the file at `path`.
    /// Per-file rumdl settings (`per-file-ignores`, `per-file-flavor`) apply.
    /// Front matter is kept exactly as written. Fails if rumdl's fixes do not
    /// settle on a result.
    pub fn format(&mut self, source: &str, path: &DocumentPath) -> anyhow::Result<String> {
        let flavor = self.config.get_flavor_for_file(path.relative);
        let index = match self.by_flavor.iter().position(|set| set.flavor == flavor) {
            Some(index) => index,
            None => {
                let mut config = self.config.clone();
                config.global.flavor = flavor;
                let rules = filter_rules(&all_rules(&config), &config.global);
                self.by_flavor.push(FlavorRules {
                    flavor,
                    config,
                    rules,
                });
                self.by_flavor.len() - 1
            }
        };
        let FlavorRules { config, rules, .. } = &self.by_flavor[index];
        // Like rumdl's CLI, drop per-file-ignored rules before fixing, so rule
        // ordering matches; the fix loop also skips them by `config_path`.
        let rules = filter_rules_for_file(rules, config, path.relative);
        let (fixed, result) = DocumentRun::new(source, &rules, config)
            .config_path(Some(path.relative))
            .source_file(Some(path.absolute))
            .fix_for_formatter(MAX_ITERATIONS)
            .map_err(|err| anyhow!("formatting failed: {err}"))?;
        if !result.converged {
            if result.conflict_cycle.is_empty() {
                bail!(
                    "formatting did not settle after {} passes",
                    result.iterations
                );
            }
            let mut cycle = result.conflict_cycle.clone();
            cycle.extend(result.conflict_cycle.first().cloned());
            bail!(
                "formatting rules keep undoing each other ({})",
                cycle.join(" -> ")
            );
        }
        Ok(keep_front_matter(source, fixed))
    }
}

/// Restores `original`'s front matter in `formatted` if formatting changed
/// it. When the formatted text no longer starts with front matter at all,
/// the document is left as it was. A leading byte order mark is kept with
/// the text after it.
fn keep_front_matter(original: &str, formatted: String) -> String {
    let (bom, text) = match original.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", original),
    };
    let Some(front) = frontmatter::parse(text) else {
        return formatted;
    };
    let block = &text[..front.len];
    let formatted_text = formatted.strip_prefix(bom).unwrap_or(&formatted);
    match frontmatter::parse(formatted_text) {
        Some(new) if &formatted_text[..new.len] == block => formatted,
        Some(new) => format!("{bom}{block}{}", &formatted_text[new.len..]),
        None => original.to_owned(),
    }
}
