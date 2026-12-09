//! Lexical path normalization and display relative to the working directory.

use std::path::{Component, Path, PathBuf};

/// Resolves `path` against the absolute `cwd` and returns it relative to
/// `cwd`, using `..` when it lies outside. The result is empty for the working
/// directory itself. On Windows, a path on another drive or share than `cwd`
/// has no relative form and is returned absolute.
pub fn normalize(cwd: &Path, path: &Path) -> PathBuf {
    let path = lexical(&cwd.join(path));
    if let Some(drive @ Component::Prefix(_)) = path.components().next()
        && !cwd
            .components()
            .next()
            .is_some_and(|c| same_component(&c, &drive))
    {
        return path;
    }
    let mut base = cwd.components().peekable();
    let mut rest = path.components().peekable();
    while let (Some(a), Some(b)) = (base.peek(), rest.peek()) {
        if !same_component(a, b) {
            break;
        }
        base.next();
        rest.next();
    }
    let mut out: PathBuf = base.map(|_| Component::ParentDir).collect();
    out.extend(rest);
    out
}

/// Component equality, except that Windows prefixes (drive letters, UNC
/// server and share names) compare case-insensitively, as Windows does.
fn same_component(a: &Component, b: &Component) -> bool {
    match (a, b) {
        (Component::Prefix(a), Component::Prefix(b)) => {
            a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
        }
        _ => a == b,
    }
}

/// On Windows, turns a verbatim path (`\\?\C:\…` or `\\?\UNC\server\share\…`),
/// as `fs::canonicalize` returns, into its plain form (`C:\…`,
/// `\\server\share\…`), so it reads naturally in messages and works with
/// tools such as git. A path is left verbatim when the plain form could name
/// something else: a component ending in `.` or a space, which Windows would
/// trim, or a reserved device name such as `NUL` or `con.txt`. Elsewhere,
/// returns `path` unchanged.
pub fn simplify(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::Prefix;

        let mut components = path.components();
        if let Some(Component::Prefix(prefix)) = components.next() {
            let plain = match prefix.kind() {
                Prefix::VerbatimDisk(drive) => Some(format!("{}:", char::from(drive))),
                Prefix::VerbatimUNC(server, share) => Some(format!(
                    r"\\{}\{}",
                    server.to_string_lossy(),
                    share.to_string_lossy()
                )),
                _ => None,
            };
            let rest = components.as_path();
            let unambiguous = rest.components().all(|c| match c {
                Component::RootDir => true,
                Component::Normal(name) => {
                    let name = name.to_string_lossy();
                    !name.ends_with('.') && !name.ends_with(' ') && !is_reserved_device(&name)
                }
                _ => false,
            });
            if let (Some(plain), true) = (plain, unambiguous) {
                let mut out = PathBuf::from(plain);
                out.push(rest);
                return out;
            }
        }
    }
    path
}

/// Whether a file name is a Windows reserved device name, in any case, with
/// or without an extension (`NUL`, `con.txt`, `COM1`, `lpt9.log`): in a plain
/// path it would name the device instead of the file.
#[cfg(windows)]
fn is_reserved_device(name: &str) -> bool {
    // Windows ignores the extension and spaces before it.
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return true;
    }
    let mut chars = stem.chars();
    let device: String = chars.by_ref().take(3).collect();
    let digit = chars.next();
    (device.eq_ignore_ascii_case("COM") || device.eq_ignore_ascii_case("LPT"))
        && chars.next().is_none()
        && digit.is_some_and(|d| matches!(d, '1'..='9' | '¹' | '²' | '³'))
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

/// Formats a normalized path with `/` separators, including inside a Windows
/// prefix (`\\server\share` becomes `//server/share`).
pub fn display(path: &Path) -> String {
    let mut out = String::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push('/'),
            Component::Prefix(prefix) => {
                out.push_str(&prefix.as_os_str().to_string_lossy().replace('\\', "/"));
            }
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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    fn simplified(path: &str) -> PathBuf {
        simplify(PathBuf::from(path))
    }

    #[test]
    fn simplify_turns_verbatim_disk_and_unc_paths_into_plain_ones() {
        assert_eq!(simplified(r"\\?\C:\a\b"), PathBuf::from(r"C:\a\b"));
        assert_eq!(
            simplified(r"\\?\UNC\srv\sh\a"),
            PathBuf::from(r"\\srv\sh\a")
        );
    }

    #[test]
    fn simplify_keeps_paths_verbatim_when_windows_would_trim_a_component() {
        for path in [r"\\?\C:\a.\b", r"\\?\C:\a \b"] {
            assert_eq!(simplified(path), PathBuf::from(path), "{path}");
        }
    }

    #[test]
    fn simplify_keeps_volume_and_device_namespace_paths_verbatim() {
        for path in [
            r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\a",
            r"\\?\GLOBALROOT\Device\x",
        ] {
            assert_eq!(simplified(path), PathBuf::from(path), "{path}");
        }
    }

    #[test]
    fn simplify_keeps_paths_with_reserved_device_names_verbatim() {
        for path in [r"\\?\C:\d\NUL", r"\\?\C:\d\con.txt", r"\\?\C:\d\COM1"] {
            assert_eq!(simplified(path), PathBuf::from(path), "{path}");
        }
    }

    #[test]
    fn normalize_returns_a_path_on_another_drive_absolute() {
        assert_eq!(
            normalize(Path::new(r"C:\w"), Path::new(r"D:\x")),
            PathBuf::from(r"D:\x")
        );
    }

    #[test]
    fn normalize_compares_drive_letters_case_insensitively() {
        assert_eq!(
            normalize(Path::new(r"C:\w"), Path::new(r"c:\w\a")),
            PathBuf::from("a")
        );
    }

    #[test]
    fn normalize_returns_a_path_on_another_share_absolute() {
        assert_eq!(
            normalize(Path::new(r"\\srv\sh\w"), Path::new(r"\\srv\other\x")),
            PathBuf::from(r"\\srv\other\x")
        );
    }

    #[test]
    fn display_uses_forward_slashes_including_in_prefixes() {
        assert_eq!(display(Path::new(r"\\srv\sh\a")), "//srv/sh/a");
        assert_eq!(display(Path::new(r"D:\x")), "D:/x");
        assert_eq!(display(Path::new(r"a\b")), "a/b");
    }
}
