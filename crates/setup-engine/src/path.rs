// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Paths of Windows, as text.
//!
//! These functions only look at the text, except for [`expand`].

/// Whether a character is a backslash or a slash.
pub fn is_slash(c: char) -> bool {
    matches!(c, '\\' | '/')
}

fn slash_at(bytes: &[u8], at: usize) -> bool {
    matches!(bytes.get(at), Some(b'\\' | b'/'))
}

/// Adds a backslash, unless there is a slash or the text is empty.
pub fn add_backslash(path: &str) -> String {
    match path.is_empty() || path.ends_with(is_slash) {
        true => path.to_owned(),
        false => format!("{path}\\"),
    }
}

/// The capital form that Windows compares names by.
fn upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(upper), None) => upper,
        _ => c,
    }
}

/// Whether two names are the same, except for case.
pub fn same(a: &str, b: &str) -> bool {
    a.chars().map(upper).eq(b.chars().map(upper))
}

/// Compares two names, except for case.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let units = |text: &str| -> Vec<u16> {
        text.chars()
            .map(upper)
            .collect::<String>()
            .encode_utf16()
            .collect()
    };
    units(a).cmp(&units(b))
}

/// What follows a prefix, whatever its case.
pub fn strip_prefix<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let mut rest = path.chars();
    for expected in prefix.chars() {
        if upper(rest.next()?) != upper(expected) {
            return None;
        }
    }
    Some(rest.as_str())
}

/// Whether a path starts with a text, whatever its case.
pub fn starts_with(path: &str, prefix: &str) -> bool {
    strip_prefix(path, prefix).is_some()
}

/// Whether a path ends with a text, whatever its case.
pub fn ends_with(path: &str, suffix: &str) -> bool {
    let mut rest = path.chars().rev();
    suffix
        .chars()
        .rev()
        .all(|expected| rest.next().is_some_and(|c| upper(c) == upper(expected)))
}

/// The length of the drive in a path. With `slash`, the slash counts where `x:` and `x:\` differ.
fn drive_length(path: &str, slash: bool) -> usize {
    let bytes = path.as_bytes();
    if slash_at(bytes, 0) && slash_at(bytes, 1) {
        // `\\server\share`, `\\?\C:` or `\\?\UNC\server\share`
        let mut parts = 2;
        let mut part = 0;
        let mut start = 2;
        let mut at = start;
        let mut namespace = false;
        let mut drive = false;
        while at < bytes.len() {
            if !slash_at(bytes, at) {
                at += 1;
                continue;
            }
            let name = &bytes[start..at];
            match part {
                0 => namespace = matches!(name, b"?" | b"."),
                1 if namespace => match name {
                    [_, b':'] => drive = true,
                    name if name.eq_ignore_ascii_case(b"UNC") => parts += 2,
                    _ => {}
                },
                _ => {}
            }
            part += 1;
            if part >= parts {
                if drive && slash {
                    at += 1;
                }
                break;
            }
            while slash_at(bytes, at) {
                at += 1;
            }
            start = at;
        }
        return at;
    }
    if slash_at(bytes, 0) {
        return slash.into();
    }
    // Windows allows drives that are not letters. They have one UTF-16 unit.
    let mut chars = path.char_indices();
    if chars.next().is_some_and(|(_, c)| c.len_utf16() == 1)
        && let Some((at, ':')) = chars.next()
    {
        return at + 1 + usize::from(slash && slash_at(bytes, at + 1));
    }
    0
}

/// The length of the directory in a path. With `slashes`, the slashes after it count.
fn directory_length(path: &str, slashes: bool) -> usize {
    let bytes = path.as_bytes();
    let drive = drive_length(path, true);
    let mut length = bytes.len();
    let mut found = false;
    while length > drive {
        if slash_at(bytes, length - 1) {
            if slashes {
                break;
            }
            found = true;
        } else if found {
            break;
        }
        length -= 1;
    }
    length
}

/// Whether a path starts at a slash or a drive.
pub fn is_rooted(path: &str) -> bool {
    drive_length(path, true) != 0
}

/// The directory in a path, without the slashes at its end, unless it is the root of a drive.
pub fn dir(path: &str) -> &str {
    &path[..directory_length(path, false)]
}

/// The directory in a path, with the slash at its end.
pub fn dir_with_slash(path: &str) -> &str {
    &path[..directory_length(path, true)]
}

/// The name in a path.
pub fn name(path: &str) -> &str {
    &path[directory_length(path, true)..]
}

/// The drive in a path: `x:`, `\\server\share`, or an empty text.
pub fn drive(path: &str) -> &str {
    &path[..drive_length(path, false)]
}

fn extension_at(path: &str) -> Option<usize> {
    let start = directory_length(path, true);
    path[start..].rfind('.').map(|at| start + at)
}

/// The extension in a path with its dot, or an empty text.
pub fn extension(path: &str) -> &str {
    extension_at(path).map_or("", |at| &path[at..])
}

/// Replaces the extension of a path.
pub fn change_extension(path: &str, extension: &str) -> String {
    let stem = extension_at(path).map_or(path, |at| &path[..at]);
    format!("{stem}{extension}")
}

/// Puts a directory in front of a name, unless the name starts at a root.
pub fn combine(dir: &str, name: &str) -> String {
    if dir.is_empty() || name.is_empty() || is_rooted(name) {
        return name.to_owned();
    }
    let is_drive = !dir.starts_with(is_slash) && drive_length(dir, false) == dir.len();
    match is_drive || dir.ends_with(is_slash) {
        true => format!("{dir}{name}"),
        false => format!("{dir}\\{name}"),
    }
}

/// Removes the slashes at the end.
pub fn remove_backslash(path: &str) -> &str {
    path.trim_end_matches(is_slash)
}

/// Removes the slashes at the end, but keeps the one of a root such as `C:\`.
pub fn remove_backslash_unless_root(path: &str) -> &str {
    let trimmed = path.trim_end_matches(is_slash).len();
    &path[..trimmed.max(drive_length(path, true)).min(path.len())]
}

/// Turns slashes into backslashes, and several of them into one, except at the start of the path.
pub fn normalize_slashes(path: &str) -> String {
    let path = path.replace('/', "\\");
    let mut out = String::with_capacity(path.len());
    let rest = match path.strip_prefix("\\\\") {
        Some(rest) => {
            out.push_str("\\\\");
            rest
        }
        None => &path,
    };
    let start = out.len();
    for c in rest.chars() {
        if c != '\\' || out.len() == start || !out.ends_with('\\') {
            out.push(c);
        }
    }
    out
}

/// Whether a path has characters that are never allowed, or that could lead somewhere else.
pub fn has_invalid_characters(path: &str, allow_drive_colon: bool) -> bool {
    let mut chars = path.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let invalid = match c {
            c if c < ' ' => true,
            ' ' | '.' => chars.peek().is_none_or(|&(_, next)| is_slash(next)),
            ':' => {
                !allow_drive_colon
                    || at != 1
                    || !path.starts_with(|c: char| c.is_ascii_alphabetic())
            }
            '/' | '*' | '?' | '"' | '<' | '>' | '|' => true,
            _ => false,
        };
        if invalid {
            return true;
        }
    }
    false
}

/// Whether a name is that of a device, such as `NUL`.
pub fn is_reserved_name(name: &str) -> bool {
    let name = name
        .split(['.', ':'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|device| same(name, device))
    {
        return true;
    }
    let number = strip_prefix(name, "COM").or_else(|| strip_prefix(name, "LPT"));
    let mut number = number.unwrap_or_default().chars();
    matches!(
        (number.next(), number.next()),
        (Some('1'..='9' | '¹' | '²' | '³'), None)
    )
}

/// Makes a path absolute and clean, as Windows does. Returns `None` for one that is empty or too long.
#[cfg(windows)]
pub fn expand(path: &str) -> Option<String> {
    setup_win::files::full_path(path)
}

/// Makes a path clean. The current directory is `C:\`, as this function is for tests only.
#[cfg(not(windows))]
pub fn expand(path: &str) -> Option<String> {
    if path.chars().all(|c| c == ' ') {
        return None;
    }
    let path = normalize_slashes(path);
    let path = match drive_length(&path, true) {
        0 => format!("C:\\{path}"),
        1 => format!("C:{path}"),
        2 if path.as_bytes()[1] == b':' => format!("{}\\{}", &path[..2], &path[2..]),
        _ => path,
    };
    let root = drive_length(&path, true);
    let mut parts: Vec<&str> = Vec::new();
    for part in path[root..].split('\\') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let path = format!("{}{}", &path[..root], parts.join("\\"));
    let end = path.trim_end_matches(['.', ' ']).len().max(root);
    Some(path[..end].to_owned())
}

/// Like [`expand`], but returns an empty text when that is not possible.
pub fn expand_or_empty(path: &str) -> String {
    expand(path).unwrap_or_default()
}

/// Makes a path absolute, and gives it the prefix `\\?\`, with which it may be long.
pub fn to_super(path: &str) -> Option<String> {
    let path = expand(path)?;
    if path.starts_with("\\\\?\\") {
        return Some(path);
    }
    if let Some(rest) = path.strip_prefix("\\\\.\\") {
        return Some(format!("\\\\?\\{rest}"));
    }
    if let Some(rest) = path.strip_prefix("\\\\") {
        return Some(format!("\\\\?\\UNC\\{rest}"));
    }
    Some(format!("\\\\?\\{path}"))
}

/// Removes the prefix `\\?\`, if there is one and the rest is a path that programs understand.
pub fn to_normal(path: &str) -> String {
    if let Some(rest) = strip_prefix(path, "\\\\?\\UNC\\") {
        return format!("\\\\{rest}");
    }
    if let Some(rest) = path.strip_prefix("\\\\?\\") {
        let drive = drive_length(rest, false);
        if drive != 0 && !rest.starts_with(is_slash) {
            match &rest[drive..] {
                "" => return format!("{rest}\\"),
                after if after.starts_with('\\') => return rest.to_owned(),
                _ => {}
            }
        }
    }
    path.to_owned()
}

/// Like [`to_normal`], but returns `None` when the short form would not lead to the same file.
pub fn to_usable_normal(path: &str) -> Option<String> {
    const MAX_PATH: usize = 260;
    let normal = to_normal(path);
    if normal.starts_with("\\\\?\\") || normal.encode_utf16().count() >= MAX_PATH {
        return None;
    }
    let leads_back = normal == path || to_super(&normal).is_some_and(|found| same(&found, path));
    leads_back.then_some(normal)
}

/// Puts a directory, which has a backslash at its end, in front of a name that must not lead out of it.
pub fn combine_safely(dir_with_slash: &str, file: &str) -> Option<String> {
    let mut rest = file;
    let is_reserved = loop {
        if is_reserved_name(name(rest)) {
            break true;
        }
        let parent = dir(rest);
        if parent.is_empty() || parent == rest {
            break false;
        }
        rest = parent;
    };
    let is_valid = !file.is_empty()
        && file == normalize_slashes(file)
        && !is_rooted(file)
        && !file.ends_with('\\')
        && !has_invalid_characters(file, false)
        && !is_reserved;
    let path = format!("{dir_with_slash}{file}");
    (is_valid && expand(&path).as_ref() == Some(&path)).then_some(path)
}

/// Shortens the name of a file until it fits, by leaving out folders from the left.
pub fn minimize(path: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    const LEFT_OUT: &str = r"...\";
    let (all, name) = (dir_with_slash(path), name(path));
    let mut length = drive(all).len();
    if all[length..].starts_with(is_slash) {
        length += 1;
    }
    let (mut drive, dir) = all.split_at(length);
    let mut dir = dir.to_owned();
    let mut result = path.to_owned();
    while (!dir.is_empty() || !drive.is_empty()) && !fits(&result) {
        if !dir.is_empty() {
            let rest = dir.strip_prefix(LEFT_OUT).unwrap_or(&dir);
            dir = match rest.find(is_slash) {
                Some(at) => format!("{LEFT_OUT}{}", &rest[at + 1..]),
                None => String::new(),
            };
        }
        if dir.is_empty() && !drive.is_empty() {
            drive = "";
            LEFT_OUT.clone_into(&mut dir);
        }
        result = format!("{drive}{dir}{name}");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimizes_names() {
        let cut = |length| minimize(r"C:\folder\two\three.txt", |text| text.len() <= length);
        assert_eq!(cut(99), r"C:\folder\two\three.txt");
        assert_eq!(cut(20), r"C:\...\two\three.txt");
        assert_eq!(cut(17), r"C:\...\three.txt");
        assert_eq!(cut(13), r"...\three.txt");
        assert_eq!(cut(3), "three.txt");
        assert_eq!(minimize("https://a/b", |_| false), "b");
    }

    #[test]
    fn takes_paths_apart() {
        for (path, drive_part, dir_part, slash_part, name_part, extension_part) in [
            (r"C:\a\b.txt", "C:", r"C:\a", r"C:\a\", "b.txt", ".txt"),
            (r"C:\b", "C:", r"C:\", r"C:\", "b", ""),
            (r"C:b.x", "C:", "C:", "C:", "b.x", ".x"),
            (r"a.b\c", "", "a.b", r"a.b\", "c", ""),
            ("c", "", "", "", "c", ""),
            (r"\c", "", r"\", r"\", "c", ""),
            (r"C:\a\\", "C:", r"C:\a", r"C:\a\\", "", ""),
            (r"\\s\h\f.x", r"\\s\h", r"\\s\h", r"\\s\h\", "f.x", ".x"),
            (r"\\s\h", r"\\s\h", r"\\s\h", r"\\s\h", "", ""),
            (r"\\?\C:\f", r"\\?\C:", r"\\?\C:\", r"\\?\C:\", "f", ""),
            (
                r"\\?\UNC\s\h\f",
                r"\\?\UNC\s\h",
                r"\\?\UNC\s\h",
                r"\\?\UNC\s\h\",
                "f",
                "",
            ),
        ] {
            assert_eq!(drive(path), drive_part, "{path}");
            assert_eq!(dir(path), dir_part, "{path}");
            assert_eq!(dir_with_slash(path), slash_part, "{path}");
            assert_eq!(name(path), name_part, "{path}");
            assert_eq!(extension(path), extension_part, "{path}");
        }
    }

    #[test]
    fn removes_backslashes() {
        for (path, out) in [
            (r"C:\", r"C:\"),
            (r"C:\a\\", r"C:\a"),
            (r"\", r"\"),
            (r"\\s\h\", r"\\s\h"),
            ("", ""),
            ("C:", "C:"),
        ] {
            assert_eq!(remove_backslash_unless_root(path), out);
        }
        assert_eq!(remove_backslash(r"C:\"), "C:");
    }

    #[test]
    fn compares() {
        assert!(same("ÄbC", "äBc"));
        assert!(!same("straße", "STRASSE"));
        assert!(starts_with(r"C:\Windows\x", r"c:\windows"));
        assert!(ends_with("setup.EXE", ".exe"));
        assert!(!ends_with("exe", ".exe"));
    }

    #[test]
    fn combines() {
        for (dir, name, out) in [
            (r"C:\a", "b", r"C:\a\b"),
            (r"C:\", "b", r"C:\b"),
            ("C:", "b", "C:b"),
            ("a", r"\b", r"\b"),
            ("a", "", ""),
            ("", "b", "b"),
        ] {
            assert_eq!(combine(dir, name), out);
        }
        assert_eq!(change_extension("a.b.c", ".d"), "a.b.d");
        assert_eq!(change_extension(r"a.b\c", ".d"), r"a.b\c.d");
        assert_eq!(normalize_slashes(r"\\\\s//h\\f"), r"\\\s\h\f");
    }

    #[test]
    fn converts_long_paths() {
        for (path, long) in [
            (r"C:\a", r"\\?\C:\a"),
            (r"C:\", r"\\?\C:\"),
            (r"\\s\h\f", r"\\?\UNC\s\h\f"),
        ] {
            assert_eq!(to_super(path).as_deref(), Some(long));
            assert_eq!(to_normal(long), path);
            assert_eq!(to_usable_normal(long).as_deref(), Some(path));
        }
        assert_eq!(to_normal(r"\\?\C:"), r"C:\");
        assert_eq!(to_normal(r"\\?\GLOBALROOT\x"), r"\\?\GLOBALROOT\x");
        assert_eq!(to_usable_normal(r"\\?\C:\a."), None);
    }

    #[test]
    fn refuses_names_that_lead_elsewhere() {
        assert_eq!(
            combine_safely(r"C:\d\", r"a\b").as_deref(),
            Some(r"C:\d\a\b")
        );
        for name in [
            "",
            r"..\a",
            r"\a",
            "C:a",
            r"a\",
            "a/b",
            "NUL",
            r"a\com1.txt",
            "a.",
            "a:b",
            "lpt²",
        ] {
            assert_eq!(combine_safely(r"C:\d\", name), None, "{name}");
        }
        assert!(!is_reserved_name("COM0"));
        assert!(!is_reserved_name("console"));
    }
}
