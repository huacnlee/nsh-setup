//! Text conversion between the code page 1252 and UTF-16.
//!
//! Pascal Script has strings of bytes (`AnsiString`) and strings of UTF-16
//! units (`String`). Windows converts between them with the system's code page.

/// The characters of the bytes 0x80 to 0x9F. The holes map to the C1 control
/// characters, as Windows does.
const HIGH: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

/// One byte of code page 1252 as a UTF-16 unit.
pub fn ansi_char_to_wide(b: u8) -> u16 {
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as u16,
    }
}

/// One UTF-16 unit as a byte of code page 1252, or `None` if it has none.
pub fn wide_char_to_ansi(c: u16) -> Option<u8> {
    match c {
        0..=0x7F | 0xA0..=0xFF => Some(c as u8),
        _ => HIGH.iter().position(|&h| h == c).map(|i| i as u8 + 0x80),
    }
}

/// Bytes of code page 1252 as UTF-16.
pub fn ansi_to_wide(s: &[u8]) -> Vec<u16> {
    s.iter().map(|&b| ansi_char_to_wide(b)).collect()
}

/// UTF-16 as bytes of code page 1252, with `?` for what it does not have. A
/// surrogate pair is one character.
pub fn wide_to_ansi(s: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let pair = (0xD800..0xDC00).contains(&s[i])
            && s.get(i + 1).is_some_and(|c| (0xDC00..0xE000).contains(c));
        out.push(wide_char_to_ansi(s[i]).unwrap_or(b'?'));
        i += if pair { 2 } else { 1 };
    }
    out
}

/// A Rust string as UTF-16.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// UTF-16 as a Rust string, with U+FFFD for a lone surrogate.
pub fn narrow(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_byte() {
        for b in 0..=255u8 {
            assert_eq!(wide_char_to_ansi(ansi_char_to_wide(b)), Some(b));
        }
        assert_eq!(
            wide_to_ansi(&wide("a\u{20AC}\u{4E2D}\u{1F600}")),
            b"a\x80??"
        );
    }
}
