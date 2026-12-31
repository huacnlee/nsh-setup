// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The lines of text files.

/// Reads text in UTF-8. Returns `None` for bytes in another encoding.
pub fn decode_utf8(data: &[u8]) -> Option<String> {
    match data.strip_prefix(b"\xef\xbb\xbf") {
        Some(data) => Some(String::from_utf8_lossy(data).into_owned()),
        None => std::str::from_utf8(data).ok().map(str::to_owned),
    }
}

/// Splits a text at each CR, LF and CR LF. There is no line after the last break.
pub fn split(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        lines.push(&rest[..end]);
        rest = &rest[end..];
        rest = rest
            .strip_prefix("\r\n")
            .unwrap_or_else(|| rest.get(1..).unwrap_or_default());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines() {
        assert_eq!(split("a\r\nb\rc\n\nd"), ["a", "b", "c", "", "d"]);
        assert_eq!(split("a\n"), ["a"]);
        assert!(split("").is_empty());
    }

    #[test]
    fn recognizes_utf8() {
        assert_eq!(
            decode_utf8(b"\xef\xbb\xbf\xc3\xa9").as_deref(),
            Some("\u{e9}")
        );
        assert_eq!(decode_utf8(b"\xe9"), None);
    }
}
