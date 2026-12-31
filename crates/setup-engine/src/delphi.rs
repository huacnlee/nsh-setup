// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What functions of a script do with texts and numbers, as the runtime library of Delphi does it.

pub use iss::text::add_period;
pub mod date;
pub mod format;
pub mod lines;

use crate::path;

/// What [`split`] leaves out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Omit {
    /// Nothing.
    Nothing,
    /// All empty parts.
    Empty,
    /// An empty part at the end.
    LastEmpty,
}

/// Finds the first separator outside of quotes. Returns where it starts and ends.
fn find_separator(
    text: &str,
    start: usize,
    separators: &[String],
    quote: Option<char>,
) -> Option<(usize, usize)> {
    let mut quoted = false;
    for (at, character) in text[start..].char_indices() {
        if quote == Some(character) {
            quoted = !quoted;
            continue;
        }
        if quoted {
            continue;
        }
        let at = start + at;
        let found = separators
            .iter()
            .find(|separator| !separator.is_empty() && text[at..].starts_with(separator.as_str()));
        if let Some(separator) = found {
            return Some((at, at + separator.len()));
        }
    }
    None
}

/// Splits a text as `String.Split` does. A separator between two `quote` characters does not count.
/// An empty text has no parts.
pub fn split(text: &str, separators: &[String], quote: Option<char>, omit: Omit) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut start = 0;
    while let Some((at, end)) = find_separator(text, start, separators, quote) {
        if at > start || omit != Omit::Empty {
            parts.push(text[start..at].to_owned());
        }
        start = end;
    }
    if start < text.len() || omit == Omit::Nothing {
        parts.push(text[start..].to_owned());
    }
    parts
}

/// Puts quotes around a text with spaces that has none.
pub fn add_quotes(text: &str) -> String {
    let text = iss::text::trim(text);
    match text.contains(' ') && !(text.starts_with('"') && text.ends_with('"')) {
        true => format!("\"{text}\""),
        false => text.to_owned(),
    }
}

/// Decodes every `%xx` up to the first one that is malformed. Returns whether there was none.
pub fn decode_percent(text: &str) -> (String, bool) {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let digits = rest.get(1..3);
        let code = digits
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        let Some(code) = code else {
            out.push_str(rest);
            return (out, false);
        };
        out.push(char::from(code));
        rest = &rest[3..];
    }
    out.push_str(rest);
    (out, true)
}

/// The way from the directory of one file to another file.
pub fn relative_path(base: &str, dest: &str) -> String {
    let base = path::normalize_slashes(base);
    let dest = path::normalize_slashes(dest);
    let (base_drive, dest_drive) = (path::drive(&base), path::drive(&dest));
    if path::compare(base_drive, dest_drive).is_ne() {
        return dest;
    }
    fn dirs<'a>(path: &'a str, drive: &str) -> Vec<&'a str> {
        let dir = &path::dir_with_slash(path)[drive.len()..];
        dir.split_terminator('\\').collect()
    }
    let base_dirs = dirs(&base, base_drive);
    let dest_dirs = dirs(&dest, dest_drive);
    let common = base_dirs
        .iter()
        .zip(&dest_dirs)
        .take_while(|(a, b)| path::compare(a, b).is_eq())
        .count();
    let mut out = "..\\".repeat(base_dirs.len() - common);
    for dir in &dest_dirs[common..] {
        out.push_str(dir);
        out.push('\\');
    }
    out + path::name(&dest)
}

/// `CompareStr`: compares by the units of UTF-16.
pub fn compare_str(a: &str, b: &str) -> i32 {
    compare_units(a.encode_utf16(), b.encode_utf16())
}

/// `CompareText`: like [`compare_str`], but the letters A to Z have no case.
pub fn compare_text(a: &str, b: &str) -> i32 {
    let upper = |unit: u16| match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_uppercase()),
        Err(_) => unit,
    };
    compare_units(a.encode_utf16().map(upper), b.encode_utf16().map(upper))
}

fn compare_units(a: impl Iterator<Item = u16>, b: impl Iterator<Item = u16>) -> i32 {
    let (a, b): (Vec<_>, Vec<_>) = (a.collect(), b.collect());
    let difference = a.iter().zip(&b).find(|(a, b)| a != b);
    match difference {
        Some((a, b)) => i32::from(*a) - i32::from(*b),
        None => a.len() as i32 - b.len() as i32,
    }
}

/// `MulDiv` of Windows: rounds to the nearest number, and returns -1 if the result is too large.
pub fn mul_div(number: i32, numerator: i32, denominator: i32) -> i32 {
    if denominator == 0 {
        return -1;
    }
    let product = i64::from(number) * i64::from(numerator);
    let divisor = i64::from(denominator);
    let half = divisor.abs() / 2;
    let magnitude = (product.abs() + half) / divisor.abs();
    let signed = match (product < 0) != (divisor < 0) {
        true => -magnitude,
        false => magnitude,
    };
    i32::try_from(signed).unwrap_or(-1)
}

/// Splits a version such as `1.2.3.4` into its numbers. Missing ones are 0, and what follows the fourth is ignored.
pub fn parse_version(text: &str) -> Option<u64> {
    let mut rest = text;
    let mut version = 0;
    for _ in 0..4 {
        let mut number = 0;
        if !iss::text::trim(rest).is_empty() {
            let (part, tail) = rest.split_once('.').unwrap_or((rest, ""));
            number = u16::try_from(iss::number::str_to_int(iss::text::trim(part))?).ok()?;
            rest = tail;
        }
        version = version << 16 | u64::from(number);
    }
    Some(version)
}

/// Writes a packed version.
pub fn version_text(version: u64) -> String {
    let [a, b, c, d] = version_parts(version);
    format!("{a}.{b}.{c}.{d}")
}

/// The four numbers of a packed version.
pub fn version_parts(version: u64) -> [u16; 4] {
    [48, 32, 16, 0].map(|shift| (version >> shift) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let separators = [",".to_owned(), "--".to_owned()];
        let split = |text, quote, omit| split(text, &separators, quote, omit).join("|");
        assert_eq!(split("a,b--c,", None, Omit::Nothing), "a|b|c|");
        assert_eq!(split("a,,c,", None, Omit::Empty), "a|c");
        assert_eq!(split("a,,c,", None, Omit::LastEmpty), "a||c");
        assert_eq!(split("a,'b,c',d", Some('\''), Omit::Nothing), "a|'b,c'|d");
    }

    #[test]
    fn finishes_sentences() {
        assert_eq!(add_period("a"), "a.");
        assert_eq!(add_period("a!"), "a!");
        assert_eq!(add_period(""), "");
        assert_eq!(add_quotes(" a b "), "\"a b\"");
        assert_eq!(add_quotes("\"a b\""), "\"a b\"");
    }

    #[test]
    fn decodes_percent() {
        assert_eq!(decode_percent("a%20b%2"), ("a b%2".to_owned(), false));
        assert_eq!(decode_percent("%e9%41"), ("\u{e9}A".to_owned(), true));
    }

    #[test]
    fn finds_relative_paths() {
        assert_eq!(relative_path(r"C:\a\b\", r"c:\A\c\d.txt"), r"..\c\d.txt");
        assert_eq!(relative_path(r"C:\a\", r"C:\a\b.txt"), "b.txt");
        assert_eq!(relative_path(r"C:\a\", r"D:\a\b.txt"), r"D:\a\b.txt");
    }

    #[test]
    fn calculates() {
        assert_eq!(mul_div(7, 1, 2), 4);
        assert_eq!(mul_div(-7, 1, 2), -4);
        assert_eq!(mul_div(i32::MAX, 2, 1), -1);
        assert_eq!(mul_div(1, 1, 0), -1);
    }

    #[test]
    fn reads_versions() {
        assert_eq!(parse_version("1.2.3.4"), Some(0x0001_0002_0003_0004));
        assert_eq!(parse_version("1.2"), Some(0x0001_0002_0000_0000));
        assert_eq!(parse_version(""), Some(0));
        assert_eq!(parse_version("1."), Some(0x0001_0000_0000_0000));
        assert_eq!(parse_version("1..3"), None);
        assert_eq!(parse_version("65536"), None);
        assert_eq!(parse_version("x"), None);
        assert_eq!(version_text(0x0001_0002_0003_0004), "1.2.3.4");
    }

    #[test]
    fn compares() {
        assert!(compare_str("a", "B") > 0);
        assert!(compare_text("a", "B") < 0);
        assert_eq!(compare_text("abc", "ABC"), 0);
    }
}
