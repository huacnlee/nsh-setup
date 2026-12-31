// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Paths as scripts write them, on every system that the compiler runs on.
//!
//! Scripts use Windows paths. On other systems a backslash separates directories too, and a name that does not exist as
//! written is looked up without regard to case.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

const SEPARATORS: [char; 2] = ['\\', '/'];

/// The length of a drive such as `C:` at the start of a path.
fn drive_len(path: &str) -> usize {
    let mut chars = path.char_indices();
    match (chars.next(), chars.next()) {
        (Some((_, first)), Some((at, ':'))) if !SEPARATORS.contains(&first) => at + 1,
        _ => 0,
    }
}

/// Whether a path does not depend on the current directory, or on more of it than the drive.
pub(crate) fn is_rooted(path: &str) -> bool {
    path.starts_with(SEPARATORS) || drive_len(path) > 0
}

/// Appends a separator, unless the path is empty or has one.
pub(crate) fn add_separator(path: &str) -> String {
    if path.is_empty() || path.ends_with(SEPARATORS) {
        path.to_owned()
    } else {
        format!("{path}{MAIN_SEPARATOR}")
    }
}

/// Removes trailing separators, except from a root.
pub(crate) fn remove_separator(path: &str) -> &str {
    let root = if path[drive_len(path)..].starts_with(SEPARATORS) {
        drive_len(path) + 1
    } else {
        drive_len(path)
    };
    let trimmed = path.trim_end_matches(SEPARATORS);
    if trimmed.len() < root {
        &path[..root]
    } else {
        trimmed
    }
}

/// Splits a path before its last component. The directory keeps its separator.
pub(crate) fn split_name(path: &str) -> (&str, &str) {
    let drive = drive_len(path);
    match path[drive..].rfind(SEPARATORS) {
        Some(at) => path.split_at(drive + at + 1),
        None => path.split_at(drive),
    }
}

/// The last component.
pub(crate) fn name(path: &str) -> &str {
    split_name(path).1
}

/// The directory, with its separator.
pub(crate) fn directory(path: &str) -> &str {
    split_name(path).0
}

/// The path with the system's separators.
fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.replace('\\', "/")
    }
}

/// Makes a path absolute, and resolves `.` and `..` in it.
pub(crate) fn expand(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = native(path);
    if cfg!(windows) {
        return std::path::absolute(&path).map_or(path, |p| p.to_string_lossy().into_owned());
    }
    let ends_with_separator = path.ends_with('/');
    let full = std::env::current_dir().unwrap_or_default().join(&path);
    let mut result = PathBuf::new();
    for part in full.components() {
        match part {
            std::path::Component::ParentDir => {
                result.pop();
            }
            std::path::Component::CurDir => {}
            part => result.push(part),
        }
    }
    let mut result = result.to_string_lossy().into_owned();
    if ends_with_separator && !result.ends_with('/') {
        result.push('/');
    }
    result
}

/// Joins a name with backslashes to a directory that ends with a separator.
pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}{}", native(name))
    }
}

/// The file or directory that a path means on this system.
pub(crate) fn on_disk(path: &str) -> PathBuf {
    let native = PathBuf::from(native(path));
    if cfg!(windows) || native.exists() {
        return native;
    }
    let mut result = PathBuf::new();
    for part in native.components() {
        let next = result.join(part);
        if next.exists() || !matches!(part, std::path::Component::Normal(_)) {
            result = next;
            continue;
        }
        let wanted = part.as_os_str().to_string_lossy().to_lowercase();
        let dir = if result.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &result
        };
        let found = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted);
        result = found.map_or(next, |entry| result.join(entry.file_name()));
    }
    result
}

/// Whether two paths are the same but for case and the kind of separator.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_rooted_paths() {
        assert!(
            ["C:\\a", "c:a", "\\a", "\\\\server\\share", "/a"]
                .iter()
                .all(|p| is_rooted(p))
        );
        assert!(
            !["a\\b", "", "compiler:a", "..\\a"]
                .iter()
                .any(|p| is_rooted(p))
        );
    }

    #[test]
    fn splits_paths() {
        assert_eq!(split_name("a\\b/c.exe"), ("a\\b/", "c.exe"));
        assert_eq!(split_name("C:c.exe"), ("C:", "c.exe"));
        assert_eq!(split_name("c.exe"), ("", "c.exe"));
        assert_eq!(split_name("a\\"), ("a\\", ""));
    }

    #[test]
    fn removes_separators_but_not_roots() {
        assert_eq!(remove_separator("C:\\"), "C:\\");
        assert_eq!(remove_separator("C:\\a\\"), "C:\\a");
        assert_eq!(remove_separator("/"), "/");
        assert_eq!(remove_separator("C:"), "C:");
        assert_eq!(remove_separator(""), "");
    }

    #[cfg(unix)]
    #[test]
    fn finds_files_in_another_case() {
        let dir = std::env::temp_dir().join(format!("iss-path-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        std::fs::write(dir.join("Sub/File.TXT"), "x").unwrap();
        let written = format!("{}\\sub\\file.txt", dir.display());
        assert_eq!(std::fs::read(on_disk(&written)).unwrap(), b"x");
        assert!(!on_disk(&format!("{}\\sub\\other", dir.display())).exists());
        assert_eq!(expand("/a/./b\\..\\c\\"), "/a/c/");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
