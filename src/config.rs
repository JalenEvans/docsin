//! The optional `docsin.toml` at the ignore boundary.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::Context;
use serde::Deserialize;

pub const FILE_NAME: &str = "docsin.toml";

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Gitignore-style patterns, rooted at the config file's directory.
    #[serde(default)]
    pub exclude: Vec<String>,
}

/// Reads `docsin.toml` in `dir`; a missing file is an empty config.
pub fn load(dir: &Path) -> anyhow::Result<Config> {
    let path = dir.join(FILE_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Config::default()),
        Err(err) => return Err(err).with_context(|| format!("cannot read `{}`", path.display())),
    };
    toml::from_str(&text).with_context(|| format!("invalid `{}`", path.display()))
}
