//! Lexical path normalization and display relative to the working directory.

use std::path::{Component, Path, PathBuf};

/// Resolves `path` against the absolute `cwd` and returns it relative to
/// `cwd`, using `..` when it lies outside. The result is empty for the working
/// directory itself.
pub fn normalize(cwd: &Path, path: &Path) -> PathBuf {
    let path = lexical(&cwd.join(path));
    let mut base = cwd.components().peekable();
    let mut rest = path.components().peekable();
    while base.peek().is_some() && base.peek() == rest.peek() {
        base.next();
        rest.next();
    }
    let mut out: PathBuf = base.map(|_| Component::ParentDir).collect();
    out.extend(rest);
    out
}

/// Resolves `.` and `..` components without touching the filesystem.
pub fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other),
        }
    }
    out
}

/// Formats a normalized path with `/` separators.
pub fn display(path: &Path) -> String {
    let mut out = String::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push('/'),
            other => {
                if !out.is_empty() && !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(&other.as_os_str().to_string_lossy());
            }
        }
    }
    if out.is_empty() {
        out.push('.');
    }
    out
}

/// Turns a normalized path into one usable for filesystem calls.
pub fn fs_path(path: &Path) -> &Path {
    if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    }
}

/// Returns true for `.md` and `.markdown` files.
pub fn is_markdown(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("md" | "markdown")
    )
}
