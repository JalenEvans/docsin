//! Replacing files without leaving partial content behind.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Writes `contents` to `path` via a temporary file in the same directory
/// that is then renamed over it, so readers see the old or the new content,
/// never a mix. An existing file's permissions are kept.
///
/// The temporary file is hidden and docsin-specific (`.<name>.docsin-<pid>.tmp`)
/// and is created fresh: if a file of that name already exists, this fails
/// without touching it. A temporary file this call created is removed on
/// failure.
pub fn write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temp = temp_path(path);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = file
        .write_all(contents)
        .and_then(|()| file.sync_all())
        .and_then(|()| keep_permissions(path, &temp));
    drop(file);
    let result = result.and_then(|()| rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Renames `from` over `to`. On Windows, replacing a file that another
/// process (an editor, indexer or virus scanner) briefly holds open fails
/// with "access denied", so that error is retried a few times.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    for attempt in 1..=5 {
        match fs::rename(from, to) {
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
            }
            result => return result,
        }
    }
    fs::rename(from, to)
}

/// Creates `path` with `contents`, failing with `AlreadyExists` (and touching
/// nothing) if it exists, even if another process creates it at the same
/// moment. If writing fails, the partly written file is removed.
pub fn create_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let result = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

/// Gives `temp` the permissions of `path`, if `path` exists.
fn keep_permissions(path: &Path, temp: &Path) -> io::Result<()> {
    match fs::metadata(path) {
        Ok(meta) => fs::set_permissions(temp, meta.permissions()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// `.<name>.docsin-<pid>.tmp` next to `path`.
fn temp_path(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".docsin-{}.tmp", std::process::id()));
    path.with_file_name(name)
}
