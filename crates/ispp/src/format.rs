//! Delphi's `SysUtils.Format`, with the two types of arguments that ISPP supports: 64-bit integers and strings.

use crate::strutil::utf16_len;

pub(crate) enum Arg<'a> {
    Int(i64),
    Str(&'a str),
}

/// As in Delphi, the message has the start of the whole format.
fn fail(kind: &str, spec: &[char]) -> String {
    let spec: String = spec.iter().take(31).collect();
    if kind == "missing" {
        format!("No argument for format '{spec}'")
    } else {
        format!("Format '{spec}' invalid or incompatible with argument")
    }
}

pub(crate) fn format(fmt: &str, args: &[Arg<'_>]) -> Result<String, String> {
    let f: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut next = 0usize;
    while i < f.len() {
        if f[i] != '%' {
            out.push(f[i]);
            i += 1;
            continue;
        }
        i += 1;
        if f.get(i) == Some(&'%') {
            out.push('%');
            i += 1;
            continue;
        }
        // "%" [index ":"] ["-"] [width] ["." prec] type. A number may also be "*", which takes an argument
        let number = |i: &mut usize, next: &mut usize| -> Result<Option<i64>, String> {
            if f.get(*i) == Some(&'*') {
                *i += 1;
                let v = match args.get(*next) {
                    Some(Arg::Int(v)) => *v,
                    Some(_) => return Err(fail("invalid", &f)),
                    None => return Err(fail("missing", &f)),
                };
                *next += 1;
                return Ok(Some(v));
            }
            let start = *i;
            let mut v = 0i64;
            while let Some(d) = f.get(*i).and_then(|c| c.to_digit(10)) {
                v = v.saturating_mul(10).saturating_add(d as i64);
                *i += 1;
            }
            Ok((*i > start).then_some(v))
        };
        let mut left = false;
        if f.get(i) == Some(&'-') {
            left = true;
            i += 1;
        }
        let mut width = number(&mut i, &mut next)?;
        if f.get(i) == Some(&':') && !left {
            next = usize::try_from(width.unwrap_or(0)).unwrap_or(usize::MAX);
            i += 1;
            if f.get(i) == Some(&'-') {
                left = true;
                i += 1;
            }
            width = number(&mut i, &mut next)?;
        }
        let mut prec = None;
        if f.get(i) == Some(&'.') {
            i += 1;
            prec = Some(number(&mut i, &mut next)?.unwrap_or(0));
        }
        // As in Delphi, one that the end of the format cuts off is left out.
        let Some(kind) = f.get(i).map(char::to_ascii_uppercase) else {
            break;
        };
        i += 1;
        if !"DUXSEFGNMP".contains(kind) {
            return Err(fail("invalid", &f));
        }
        let arg = args.get(next).ok_or_else(|| fail("missing", &f))?;
        next += 1;
        let digits = |s: String, neg: bool| {
            // As in Delphi, a precision larger than the buffer is ignored
            let p = prec.filter(|p| (0..=60).contains(p)).unwrap_or(0) as usize;
            format!("{}{s:0>p$}", if neg { "-" } else { "" })
        };
        let text = match (kind, arg) {
            ('D', Arg::Int(v)) => digits(v.unsigned_abs().to_string(), *v < 0),
            ('U', Arg::Int(v)) => digits((*v as u64).to_string(), false),
            ('X', Arg::Int(v)) => digits(format!("{v:X}"), false),
            ('S', Arg::Str(s)) => match prec {
                Some(p) => crate::strutil::copy(s, 1, p),
                None => (*s).to_owned(),
            },
            _ => return Err(fail("invalid", &f)),
        };
        let width = width.unwrap_or(0).clamp(0, 1 << 20) as usize;
        let pad = " ".repeat(width.saturating_sub(utf16_len(&text)));
        if left {
            out.push_str(&text);
            out.push_str(&pad);
        } else {
            out.push_str(&pad);
            out.push_str(&text);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Arg::*, format};

    #[test]
    fn specifiers() {
        let args = || [Int(-42), Str("abc")];
        let ok = |f| format(f, &args()).unwrap();
        assert_eq!(ok("%d|%s|100%%"), "-42|abc|100%");
        assert_eq!(ok("%1:s %0:d %s"), "abc -42 abc");
        assert_eq!(ok("[%6d][%-6s]"), "[   -42][abc   ]");
        assert_eq!(ok("%.5d %.2s"), "-00042 ab");
        assert_eq!(ok("%x"), "FFFFFFFFFFFFFFD6");
        assert_eq!(ok("%u"), "18446744073709551574");
        assert_eq!(format("%*d", &[Int(5), Int(7)]).unwrap(), "    7");
        assert_eq!(format("0x%.8x", &[Int(255)]).unwrap(), "0x000000FF");
    }

    #[test]
    fn errors() {
        assert_eq!(
            format("a %s", &[]).unwrap_err(),
            "No argument for format 'a %s'"
        );
        assert_eq!(
            format("%d", &[Str("x")]).unwrap_err(),
            "Format '%d' invalid or incompatible with argument"
        );
        assert!(format("%q", &[Int(1)]).is_err());
        assert_eq!(format("a%", &[Int(1)]).unwrap(), "a");
        assert!(format("%s", &[Int(1)]).is_err());
        assert!(format("%f", &[Int(1)]).is_err());
    }
}
