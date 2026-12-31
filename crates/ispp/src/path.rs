// Portions ported from Inno Setup (PathFunc.pas, Compiler.SetupCompiler.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! String functions for paths in Windows form, and conversion to native paths.
//!
//! Paths inside the preprocessor and in scripts are always in Windows form (with `\` as the separator), as in the
//! original. On Unix, `/home/me` is written `\home\me`, and [`to_native`] turns it back before the file system is used.

use std::{
    io,
    path::{Path, PathBuf},
};

fn slash(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Length in bytes of the drive part. With `significant`, it includes a root slash that has a meaning.
fn drive_len(p: &str, significant: bool) -> usize {
    let b = p.as_bytes();
    let is = |i: usize| b.get(i).is_some_and(|&c| slash(c as char));
    if is(0) && is(1) {
        let (mut namespace, mut drive, mut max, mut cur) = (false, false, 2, 0);
        let mut start = 2;
        let mut i = 2;
        while i < b.len() {
            if !is(i) {
                i += 1;
                continue;
            }
            let comp = &b[start..i];
            if cur == 0 && matches!(comp, b"?" | b".") {
                namespace = true;
            } else if cur == 1 && namespace {
                if comp.len() == 2 {
                    drive = comp[1] == b':';
                } else if comp.eq_ignore_ascii_case(b"UNC") {
                    max += 2;
                }
            }
            cur += 1;
            if cur >= max {
                if drive && significant {
                    i += 1;
                }
                break;
            }
            while is(i) {
                i += 1;
            }
            start = i;
        }
        return i;
    }
    if is(0) {
        return usize::from(significant);
    }
    let mut chars = p.char_indices();
    chars.next();
    if let Some((i, ':')) = chars.next() {
        return if significant && is(i + 1) {
            i + 2
        } else {
            i + 1
        };
    }
    0
}

fn path_part_len(p: &str, include_slashes: bool) -> usize {
    let drive = drive_len(p, true);
    let b = p.as_bytes();
    let mut found = false;
    let mut n = b.len();
    while n > drive {
        if slash(b[n - 1] as char) {
            if include_slashes {
                break;
            }
            found = true;
        } else if found {
            break;
        }
        n -= 1;
    }
    n
}

pub(crate) fn extract_path(p: &str) -> &str {
    &p[..path_part_len(p, true)]
}

pub(crate) fn extract_dir(p: &str) -> &str {
    &p[..path_part_len(p, false)]
}

pub(crate) fn extract_name(p: &str) -> &str {
    &p[path_part_len(p, true)..]
}

pub(crate) fn extract_ext(p: &str) -> &str {
    let name = extract_name(p);
    name.rfind('.').map_or("", |i| &name[i..])
}

pub(crate) fn is_rooted(p: &str) -> bool {
    let mut c = p.chars();
    c.next().is_some_and(slash) || c.next() == Some(':')
}

pub(crate) fn combine(dir: &str, file: &str) -> String {
    if dir.is_empty() || file.is_empty() || is_rooted(file) {
        return file.to_owned();
    }
    let drive_only = drive_len(dir, false) == dir.len() && dir.ends_with(':');
    if drive_only || dir.ends_with(slash) {
        format!("{dir}{file}")
    } else {
        format!("{dir}\\{file}")
    }
}

pub(crate) fn add_backslash(p: &str) -> String {
    if p.is_empty() || p.ends_with(slash) {
        p.to_owned()
    } else {
        format!("{p}\\")
    }
}

pub(crate) fn remove_backslash_unless_root(p: &str) -> &str {
    let drive = drive_len(p, true);
    let mut n = p.len();
    while n > drive && slash(p.as_bytes()[n - 1] as char) {
        n -= 1;
    }
    &p[..n]
}

/// Expands a Windows path to an absolute one: resolves it against `current_dir`, handles `.` and `..`,
/// merges repeated separators and turns all of them into `\`. An empty path is returned as is.
pub fn expand(path: &str, current_dir: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let path = path.replace('/', "\\");
    let full = if path.starts_with('\\') {
        let cur_drive = &current_dir[..drive_len(current_dir, false)];
        if path.starts_with("\\\\") || cur_drive.is_empty() {
            path
        } else {
            format!("{cur_drive}{path}")
        }
    } else if is_rooted(&path) {
        // "x:file" is relative to the current directory of that drive. Only that of the current drive is known; others start at the root
        let d = drive_len(&path, false);
        if drive_len(&path, true) > d {
            path
        } else if current_dir
            .get(..d)
            .is_some_and(|c| c.eq_ignore_ascii_case(&path[..d]))
        {
            format!("{}\\{}", current_dir, &path[d..])
        } else {
            format!("{}\\{}", &path[..d], &path[d..])
        }
    } else {
        format!("{current_dir}\\{path}")
    };
    let d = drive_len(&full, false);
    let mut parts: Vec<&str> = Vec::new();
    let tail = &full[d..];
    for part in tail.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let mut out = full[..d].to_owned();
    if !tail.is_empty() {
        out.push('\\');
        out.push_str(&parts.join("\\"));
        if !parts.is_empty() && tail.ends_with('\\') {
            out.push('\\');
        }
    }
    out
}

/// Writes a native path in Windows form.
pub fn from_native(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}

/// Converts a Windows path to a native one.
///
/// On Unix, `\` becomes `/`. A directory or file name that does not exist is matched again without regard to case.
/// A path with a drive or UNC prefix has no counterpart on Unix, so it is an error rather than a guess.
pub fn to_native(path: &str) -> io::Result<PathBuf> {
    if cfg!(windows) {
        return Ok(PathBuf::from(path));
    }
    let b = path.as_bytes();
    let unc = b.len() >= 2 && slash(b[0] as char) && slash(b[1] as char);
    if unc || (is_rooted(path) && !path.starts_with(slash)) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Windows drive and network paths are not available on this system: {path}"),
        ));
    }
    let direct = PathBuf::from(path.replace('\\', "/"));
    if direct.symlink_metadata().is_ok() {
        return Ok(direct);
    }
    let mut cur = PathBuf::from(if path.starts_with(slash) { "/" } else { "" });
    let mut missing = false;
    for part in path.split(slash).filter(|p| !p.is_empty()) {
        let next = cur.join(part);
        if missing || matches!(part, "." | "..") || next.symlink_metadata().is_ok() {
            cur = next;
            continue;
        }
        let dir = if cur.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &cur
        };
        let mut found: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name())
            .filter(|n| crate::strutil::same_path(&n.to_string_lossy(), part))
            .collect();
        found.sort();
        match found.into_iter().next() {
            Some(n) => cur.push(n),
            None => {
                missing = true;
                cur = next;
            }
        }
    }
    Ok(cur)
}

/// Expands the `compiler:` or `userdocs:` prefix of a file name, or puts `dir` before a relative name
/// (ported from `TSetupCompiler.PrependDirName`).
pub(crate) fn prepend_dir_name(
    host: &dyn crate::host::Host,
    compiler_path: &str,
    name: &str,
    dir: &str,
) -> Result<String, String> {
    use crate::consts::{UNKNOWN_FILENAME_PREFIX, msg};
    let name = crate::strutil::cut_nul(name);
    let rooted = is_rooted(name);
    let Some((prefix, rest)) = name.split_once(':').filter(|_| !rooted) else {
        let keep = name.is_empty() || dir.is_empty() || rooted;
        return Ok(if keep {
            name.to_owned()
        } else {
            format!("{dir}{name}")
        });
    };
    match prefix {
        "builtin" => Ok(name.to_owned()),
        "compiler" => Ok(format!("{compiler_path}{rest}")),
        "userdocs" => match host.user_docs_dir().filter(|d| !d.is_empty()) {
            Some(d) => Ok(format!("{}{rest}", add_backslash(&host.expand_path(&d)))),
            None => Err("Failed to get shell folder path (0x0005)".to_owned()),
        },
        p => Err(msg!(UNKNOWN_FILENAME_PREFIX, p)),
    }
}

/// Matches a DOS wildcard, case-insensitively. `name` and `pattern` are file names without a directory.
pub(crate) fn wildcard_match(name: &str, pattern: &str) -> bool {
    fn go(n: &[char], p: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|i| go(&n[i..], rest)),
            Some(('?', rest)) => match n.split_first() {
                Some((_, tail)) => go(tail, rest),
                None => go(n, rest),
            },
            Some((c, rest)) => n.first() == Some(c) && go(&n[1..], rest),
        }
    }
    let mut p = crate::strutil::fold(pattern, true);
    p.dedup_by(|a, b| *a == '*' && *b == '*');
    let n = crate::strutil::fold(name, true);
    if go(&n, &p) {
        return true;
    }
    // "abc.*" also matches "abc" without an extension; "*." only matches names without one
    let no_ext = !name.contains('.');
    no_ext && (p.strip_suffix(&['.', '*']).or(p.strip_suffix(&['.']))).is_some_and(|p| go(&n, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(extract_path(r"c:\dir\f.txt"), r"c:\dir\");
        assert_eq!(extract_dir(r"c:\dir\f.txt"), r"c:\dir");
        assert_eq!(extract_dir(r"c:\f.txt"), r"c:\");
        assert_eq!(extract_dir(r"\f.txt"), r"\");
        assert_eq!(extract_name(r"c:\dir/f.txt"), "f.txt");
        assert_eq!(extract_name("abc:def"), "abc:def");
        assert_eq!(extract_dir(r"\\srv\share"), r"\\srv\share");
        assert_eq!(extract_path(r"\\?\C:\x"), r"\\?\C:\");
        assert_eq!(extract_ext(r"a.b\c"), "");
        assert_eq!(extract_ext("x.tar.gz"), ".gz");
        assert_eq!(remove_backslash_unless_root(r"c:\"), r"c:\");
        assert_eq!(remove_backslash_unless_root(r"c:\a\\"), r"c:\a");
        assert_eq!(combine("c:", "a"), "c:a");
        assert_eq!(combine(r"c:\d", "a"), r"c:\d\a");
        assert_eq!(combine(r"c:\d", r"\a"), r"\a");
    }

    #[test]
    fn expansion() {
        assert_eq!(expand(r"a\..\b/c", r"\home\me"), r"\home\me\b\c");
        assert_eq!(expand(r"..\..\..\x", r"\home\me"), r"\x");
        assert_eq!(expand(r"\x\\y\", r"C:\cur"), r"C:\x\y\");
        assert_eq!(expand(r"C:\a\.\b", r"\"), r"C:\a\b");
        assert_eq!(expand(r"\\srv\sh\..\f", r"\"), r"\\srv\sh\f");
        assert_eq!(expand("", r"\"), "");
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("Default.ISL", "*.isl"));
        assert!(wildcard_match("noext", "*.*"));
        assert!(wildcard_match("noext", "*."));
        assert!(!wildcard_match("a.b", "*."));
        assert!(wildcard_match("ab", "a??"));
        assert!(!wildcard_match("abcd", "a?"));
        assert!(!wildcard_match("a.txt", "*.isl"));
    }

    #[cfg(unix)]
    #[test]
    fn native_paths() {
        let dir = std::env::temp_dir().join(format!("ispp-path-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        std::fs::write(dir.join("Sub/File.TXT"), "").unwrap();
        let w = from_native(&dir);
        assert!(w.starts_with('\\') && !w.contains('/'));
        assert!(to_native(&format!(r"{w}\sub\file.txt")).unwrap().is_file());
        std::fs::write(to_native(&format!(r"{w}\sub\new.txt")).unwrap(), "").unwrap();
        assert!(dir.join("Sub/new.txt").is_file());
        assert!(to_native(r"C:\x").is_err());
        assert!(to_native(r"\\srv\x").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
