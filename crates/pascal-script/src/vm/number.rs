//! Numbers as text, as the runtime library of Delphi writes and reads them.

/// `IntToStr`-like conversions back: spaces, a sign, `$`, `0x` or `x` for
/// hexadecimal, and digits. `None` if there is anything else or the number does
/// not fit into 64 bits.
fn parse(s: &str) -> Option<(bool, bool, u64)> {
    let s = s.trim_start_matches(' ');
    let (negative, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let hex = ["$", "0x", "0X", "x", "X"]
        .iter()
        .find_map(|p| s.strip_prefix(p));
    let digits = hex.unwrap_or(s);
    let radix = if hex.is_some() { 16 } else { 10 };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    Some((
        negative,
        hex.is_some(),
        u64::from_str_radix(digits, radix).ok()?,
    ))
}

fn signed(s: &str, bits: u32) -> Option<i64> {
    let (negative, hex, v) = parse(s)?;
    let mask = u64::MAX >> (64 - bits);
    let max = mask >> 1;
    // Hexadecimal digits may fill up the whole width.
    if v > if hex { mask } else { max + negative as u64 } {
        return None;
    }
    let v = if negative { v.wrapping_neg() } else { v };
    let shift = 64 - bits;
    Some(((v << shift) as i64) >> shift)
}

/// `StrToInt`.
pub(crate) fn to_i32(s: &str) -> Option<i64> {
    signed(s, 32)
}

/// `StrToInt64`.
pub(crate) fn to_i64(s: &str) -> Option<i64> {
    signed(s, 64)
}

/// `StrToUInt64`.
pub(crate) fn to_u64(s: &str) -> Option<u64> {
    let (negative, _, v) = parse(s)?;
    (!negative || v == 0).then_some(v)
}

/// `StrToFloat`, with a point.
pub(crate) fn to_real(s: &str) -> Option<f64> {
    let s = s.trim_matches(|c: char| c <= ' ');
    // Rust also reads `inf`, `nan` and the like.
    if !s
        .chars()
        .all(|c| matches!(c, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
    {
        return None;
    }
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

/// `FloatToStr`: 15 digits.
pub(crate) fn from_real(v: f64) -> String {
    if v.is_nan() {
        return "NAN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "INF" } else { "-INF" }.into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let s = format!("{:.14e}", v.abs());
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let mut out = String::new();
    if v < 0.0 {
        out.push('-');
    }
    if !(-4..15).contains(&exponent) {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push_str(&format!("E{exponent}"));
    } else if exponent < 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat(-exponent as usize - 1));
        out.push_str(digits);
    } else {
        let whole = exponent as usize + 1;
        if digits.len() > whole {
            out.push_str(&digits[..whole]);
            out.push('.');
            out.push_str(&digits[whole..]);
        } else {
            out.push_str(digits);
            out.push_str(&"0".repeat(whole - digits.len()));
        }
    }
    out
}

/// A `Currency` as text: up to four digits after the point.
pub(crate) fn from_currency(v: i64) -> String {
    let (whole, part) = (v.unsigned_abs() / 10000, v.unsigned_abs() % 10000);
    let sign = if v < 0 { "-" } else { "" };
    if part == 0 {
        return format!("{sign}{whole}");
    }
    format!(
        "{sign}{whole}.{}",
        format!("{part:04}").trim_end_matches('0')
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_as_text() {
        for (v, s) in [
            (0.1, "0.1"),
            (-1.5, "-1.5"),
            (100.0, "100"),
            (1e14, "100000000000000"),
            (1e15, "1E15"),
            (0.0001, "0.0001"),
            (0.00001, "1E-5"),
            (1.0 / 3.0, "0.333333333333333"),
            (1.25e20, "1.25E20"),
        ] {
            assert_eq!(from_real(v), s);
        }
    }

    #[test]
    fn integers_from_text() {
        assert_eq!(to_i32(" -12"), Some(-12));
        assert_eq!(to_i32("$FFFFFFFF"), Some(-1));
        assert_eq!(to_i32("0x10"), Some(16));
        assert_eq!(to_i32("-2147483648"), Some(i32::MIN as i64));
        for bad in ["", "1 ", "2147483648", "a", "+-1", "-"] {
            assert_eq!(to_i32(bad), None, "{bad}");
        }
        assert_eq!(to_i64("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(to_u64("18446744073709551615"), Some(u64::MAX));
        assert_eq!(to_real(" 1.5e3 "), Some(1500.0));
        assert_eq!(to_real("inf"), None);
        assert_eq!(from_currency(-15000), "-1.5");
    }
}
