// Portions ported from Inno Setup (Shared.CommonFunc.pas, Shared.FileClass.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! String functions with the semantics of the Delphi RTL: lengths and indices count UTF-16 code units, case folding
//! only covers ASCII, and `Trim` removes every character up to the space.

use std::cmp::Ordering;

pub(crate) fn to_utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

pub(crate) fn from_utf16(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

pub(crate) fn utf16_len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

fn blank(c: char) -> bool {
    c <= ' '
}

pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(blank)
}

pub(crate) fn trim_left(s: &str) -> &str {
    s.trim_start_matches(blank)
}

pub(crate) fn trim_right(s: &str) -> &str {
    s.trim_end_matches(blank)
}

/// Treats a string like a `PChar`: cuts it at the first NUL.
pub(crate) fn cut_nul(s: &str) -> &str {
    s.split('\0').next().unwrap_or("")
}

pub(crate) fn same_text(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// `CompareText`: case-insensitive for ASCII, by UTF-16 value for the rest.
pub(crate) fn compare_text(a: &str, b: &str) -> Ordering {
    let up = |c: u16| if (97..=122).contains(&c) { c - 32 } else { c };
    a.encode_utf16().map(up).cmp(b.encode_utf16().map(up))
}

/// The simple upper-case folding of `CompareStringOrdinal` (per character, never changes the length).
pub(crate) fn fold_char(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

pub(crate) fn fold(s: &str, ignore_case: bool) -> Vec<char> {
    if ignore_case {
        s.chars().map(fold_char).collect()
    } else {
        s.chars().collect()
    }
}

/// Whether two paths or file names are the same (ordinal, case-insensitive).
pub(crate) fn same_path(a: &str, b: &str) -> bool {
    a == b || a.chars().map(fold_char).eq(b.chars().map(fold_char))
}

/// `Copy`, counted from 1 in UTF-16 units, with the arguments limited to the valid range.
pub(crate) fn copy(s: &str, index: i64, count: i64) -> String {
    let start = (index.max(1) - 1) as usize;
    let count = count.max(0) as usize;
    if s.is_ascii() {
        let start = start.min(s.len());
        let end = start.saturating_add(count).min(s.len());
        return s[start..end].to_owned();
    }
    let w: Vec<u16> = s.encode_utf16().skip(start).take(count).collect();
    from_utf16(&w)
}

/// `Pos`, counted from 1 in UTF-16 units. 0 if not found or if the substring is empty.
pub(crate) fn pos(sub: &str, s: &str) -> i64 {
    if sub.is_empty() {
        return 0;
    }
    s.find(sub).map_or(0, |i| utf16_len(&s[..i]) as i64 + 1)
}

pub(crate) fn rpos(sub: &str, s: &str) -> i64 {
    if sub.is_empty() {
        return 0;
    }
    s.rfind(sub).map_or(0, |i| utf16_len(&s[..i]) as i64 + 1)
}

/// `TryStrToInt64` / `Val`: allows leading spaces, a sign, and the hexadecimal prefixes `$`, `x` and `0x`.
pub(crate) fn parse_i64(s: &str) -> Option<i64> {
    let s = s.trim_start_matches(' ');
    let (neg, s) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let hex = s
        .strip_prefix(['$', 'x', 'X'])
        .or_else(|| s.strip_prefix("0x"))
        .or_else(|| s.strip_prefix("0X"));
    if let Some(h) = hex {
        if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u64::from_str_radix(h, 16).ok()? as i64;
        return Some(if neg { v.wrapping_neg() } else { v });
    }
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v = s.parse::<u64>().ok()?;
    if neg {
        (v <= 1 << 63).then(|| (v as i64).wrapping_neg())
    } else {
        i64::try_from(v).ok()
    }
}

/// Adds a period if the sentence does not end with punctuation (`AddPeriod`).
pub(crate) fn add_period(s: &str) -> String {
    let terminated = s.chars().next_back().is_none_or(|c| {
        matches!(c as u32,
            0..=0x1F | 0x21 | 0x2E | 0x3F | 0x0589 | 0x061F | 0x06D4 | 0x0964..=0x0965
            | 0x0E00..=0x0EFF | 0x104A..=0x104B | 0x1362 | 0x1367 | 0x17D4..=0x17D5 | 0x17DA
            | 0x3002 | 0xFF01 | 0xFF0E | 0xFF1F)
    });
    if terminated {
        s.to_owned()
    } else {
        format!("{s}.")
    }
}

/// The lines of `TTextFileReader`: CR, LF and CRLF each end a line, and one at the end adds no empty line.
pub(crate) fn split_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find(['\r', '\n']) {
            Some(i) => {
                out.push(rest[..i].to_owned());
                let crlf = rest[i..].starts_with("\r\n");
                rest = &rest[i + if crlf { 2 } else { 1 }..];
            }
            None => {
                out.push(rest.to_owned());
                break;
            }
        }
    }
    out
}

const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

pub(crate) fn decode_cp1252(data: &[u8]) -> String {
    data.iter()
        .map(|&b| match b {
            0x80..=0x9F => char::from_u32(CP1252_HIGH[(b - 0x80) as usize] as u32).unwrap_or('?'),
            _ => b as char,
        })
        .collect()
}

pub(crate) fn encode_cp1252(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c as u32 {
            v @ (0..=0x7F | 0xA0..=0xFF) => v as u8,
            v => CP1252_HIGH
                .iter()
                .position(|&h| h as u32 == v)
                .map_or(b'?', |i| i as u8 + 0x80),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_follow_val() {
        assert_eq!(parse_i64("  -12"), Some(-12));
        assert_eq!(parse_i64("0x8000000000000000"), Some(i64::MIN));
        assert_eq!(parse_i64("$ff"), Some(255));
        assert_eq!(parse_i64("-9223372036854775808"), Some(i64::MIN));
        for bad in [
            "",
            "9223372036854775808",
            "12AB",
            "1 ",
            "0x",
            "0x10000000000000000",
            "+-1",
        ] {
            assert_eq!(parse_i64(bad), None, "{bad}");
        }
    }

    #[test]
    fn utf16_semantics() {
        assert_eq!(utf16_len("a😀b"), 4);
        assert_eq!(copy("a😀b", 4, 9), "b");
        assert_eq!(pos("b", "a😀b"), 4);
        assert_eq!(rpos("a", "abca"), 4);
        assert_eq!(copy("hello", 2, i64::MAX), "ello");
        assert_eq!(copy("hello", 9, 1), "");
        assert_eq!(compare_text("ABC", "abc"), Ordering::Equal);
        assert_ne!(compare_text("É", "é"), Ordering::Equal);
    }

    #[test]
    fn lines_and_period() {
        assert_eq!(split_lines("a\r\nb\rc\n\nd\n"), ["a", "b", "c", "", "d"]);
        assert_eq!(add_period("x"), "x.");
        assert_eq!(add_period("x?"), "x?");
        assert_eq!(add_period("é。"), "é。");
        assert_eq!(add_period(""), "");
    }

    #[test]
    fn cp1252_round_trip() {
        assert_eq!(encode_cp1252("é€ж"), [0xE9, 0x80, b'?']);
        assert_eq!(decode_cp1252(&[0xE9, 0x80]), "é€");
    }
}
