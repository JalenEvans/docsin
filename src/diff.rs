//! `--dry-run`: show what a command would write as a unified diff.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::Context;
use similar::TextDiff;

use crate::paths;

/// A unified diff (3 lines of context) from the current content of the file
/// at `path` to `new`, with headers naming the file relative to `cwd`
/// (`/dev/null` on the old side when it does not exist). Empty when nothing
/// would change. Reads the file; writes nothing.
pub fn against_file(cwd: &Path, path: &Path, new: &str) -> anyhow::Result<String> {
    let shown = paths::display(&paths::normalize(cwd, path));
    let old = match fs::read_to_string(path) {
        Ok(old) => Some(old),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => return Err(err).with_context(|| format!("cannot read `{shown}`")),
    };
    if old.as_deref() == Some(new) {
        return Ok(String::new());
    }
    let old_name = if old.is_some() {
        shown.as_str()
    } else {
        "/dev/null"
    };
    Ok(TextDiff::from_lines(old.as_deref().unwrap_or(""), new)
        .unified_diff()
        .context_radius(3)
        .header(old_name, &shown)
        .to_string())
}
