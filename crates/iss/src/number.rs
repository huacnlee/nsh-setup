// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Numbers and booleans as scripts write them.

/// The sign and magnitude of a number written the way Delphi's `Val` accepts it.
struct Literal {
    negative: bool,
    hexadecimal: bool,
    magnitude: u64,
}

impl Literal {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim_start_matches(' ');
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let prefix = ["$", "0x", "0X", "x", "X"]
            .iter()
            .find_map(|p| text.strip_prefix(p));
        let (digits, radix) = prefix.map_or((text, 10), |rest| (rest, 16));
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        let magnitude = u64::from_str_radix(digits, radix).ok()?;
        Some(Self {
            negative,
            hexadecimal: radix == 16,
            magnitude,
        })
    }
}

/// Converts text to a 32-bit integer as `StrToInt` does: decimal, or hexadecimal after `$` or `0x`.
///
/// A hexadecimal number may use all 32 bits, so `$FFFFFFFF` is -1.
#[must_use]
pub fn str_to_int(text: &str) -> Option<i32> {
    let literal = Literal::parse(text)?;
    if literal.hexadecimal {
        let value = u32::try_from(literal.magnitude).ok()?.cast_signed();
        return Some(if literal.negative {
            value.wrapping_neg()
        } else {
            value
        });
    }
    let magnitude = i64::try_from(literal.magnitude).ok()?;
    i32::try_from(if literal.negative {
        -magnitude
    } else {
        magnitude
    })
    .ok()
}

/// Converts text to a 64-bit integer as `StrToInt64` does. See [`str_to_int`].
#[must_use]
pub fn str_to_int64(text: &str) -> Option<i64> {
    let literal = Literal::parse(text)?;
    if literal.hexadecimal {
        let value = literal.magnitude.cast_signed();
        return Some(if literal.negative {
            value.wrapping_neg()
        } else {
            value
        });
    }
    let magnitude = i128::from(literal.magnitude);
    i64::try_from(if literal.negative {
        -magnitude
    } else {
        magnitude
    })
    .ok()
}

/// Converts text to the value of a `dword` registry entry: -2147483648 to 4294967295, where negative values wrap.
#[must_use]
pub fn str_to_dword(text: &str) -> Option<u32> {
    str_to_int(text).map(i32::cast_unsigned).or_else(|| {
        let literal = Literal::parse(text)?;
        if literal.negative {
            None
        } else {
            u32::try_from(literal.magnitude).ok()
        }
    })
}

/// Converts text to the value of a `qword` registry entry. The 64-bit form of [`str_to_dword`].
#[must_use]
pub fn str_to_qword(text: &str) -> Option<u64> {
    str_to_int64(text).map(i64::cast_unsigned).or_else(|| {
        let literal = Literal::parse(text)?;
        (!literal.negative).then_some(literal.magnitude)
    })
}

/// Converts a size, such as `ExtraDiskSpaceRequired`: an unsigned decimal number, or a hexadecimal one after `$`, whose
/// digits may be separated by `_`.
#[must_use]
pub fn str_to_size(text: &str) -> Option<i64> {
    let (digits, radix) = text.strip_prefix('$').map_or((text, 10), |rest| (rest, 16));
    if digits.is_empty() || digits.starts_with('_') {
        return None;
    }
    digits
        .chars()
        .filter(|&c| c != '_')
        .try_fold(0_i64, |value, c| {
            value
                .checked_mul(i64::from(radix))?
                .checked_add(i64::from(c.to_digit(radix)?))
        })
}

/// Converts `yes`, `no`, `true`, `false`, `1` or `0`.
#[must_use]
pub fn str_to_bool(text: &str) -> Option<bool> {
    if text == "0" || text.eq_ignore_ascii_case("no") || text.eq_ignore_ascii_case("false") {
        Some(false)
    } else if text == "1" || text.eq_ignore_ascii_case("yes") || text.eq_ignore_ascii_case("true") {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers() {
        assert_eq!(str_to_int("12"), Some(12));
        assert_eq!(str_to_int(" -12"), Some(-12));
        assert_eq!(str_to_int("$FFFFFFFF"), Some(-1));
        assert_eq!(str_to_int("0x10"), Some(16));
        assert_eq!(str_to_int("2147483647"), Some(i32::MAX));
        assert_eq!(str_to_int("-2147483648"), Some(i32::MIN));
        for bad in ["", "2147483648", "$100000000", "1 ", "1.0", "$", "-", "abc"] {
            assert_eq!(str_to_int(bad), None, "{bad:?}");
        }
        assert_eq!(str_to_int64("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(str_to_int64("9223372036854775808"), None);
    }

    #[test]
    fn registry_integers() {
        assert_eq!(str_to_dword("-1"), Some(u32::MAX));
        assert_eq!(str_to_dword("4294967295"), Some(u32::MAX));
        assert_eq!(str_to_dword("-$FFFFFFFF"), Some(1));
        assert_eq!(str_to_dword("4294967296"), None);
        assert_eq!(str_to_dword("-2147483649"), None);
        assert_eq!(str_to_qword("18446744073709551615"), Some(u64::MAX));
        assert_eq!(str_to_qword("18446744073709551616"), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(str_to_size("1_000"), Some(1000));
        assert_eq!(str_to_size("$ff"), Some(255));
        assert_eq!(str_to_size("9223372036854775807"), Some(i64::MAX));
        for bad in ["", "_1", "$_1", "$", "-1", "1a", "9223372036854775808"] {
            assert_eq!(str_to_size(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn booleans() {
        assert_eq!(str_to_bool("YES"), Some(true));
        assert_eq!(str_to_bool("0"), Some(false));
        assert_eq!(str_to_bool("on"), None);
    }
}
