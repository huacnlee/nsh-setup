//! The arithmetic of `Variant`, as the unit `System.Variants` of Delphi has it.

use std::{cmp::Ordering, rc::Rc};

use super::{error::Error, host::CodePage, number, value::Variant};
use crate::{
    bytecode::{BinOp, CmpOp},
    text::{narrow, wide},
};

type Result<T> = std::result::Result<T, Error>;

/// `VarTypeAsText`.
fn type_name(ty: u16) -> &'static str {
    match ty {
        0 => "Empty",
        1 => "Null",
        2 => "SmallInt",
        3 => "Integer",
        4 => "Single",
        5 => "Double",
        6 => "Currency",
        7 => "Date",
        8 => "OleStr",
        9 => "Dispatch",
        0xA => "Error",
        0xB => "Boolean",
        0xD => "Unknown",
        0x10 => "ShortInt",
        0x11 => "Byte",
        0x12 => "Word",
        0x13 => "Cardinal",
        0x14 => "Int64",
        0x15 => "UInt64",
        0x100 => "String",
        0x102 => "UnicodeString",
        _ => "Array Variant",
    }
}

fn cast_error(v: &Variant, to: u16) -> Error {
    let (from, to) = (type_name(v.var_type()), type_name(to));
    Error::exception(format!(
        "Could not convert variant of type ({from}) into type ({to})"
    ))
}

fn overflow(v: &Variant, to: u16) -> Error {
    let (from, to) = (type_name(v.var_type()), type_name(to));
    let text = format!("Overflow while converting variant of type ({from}) into type ({to})");
    Error::exception(text)
}

fn invalid_op() -> Error {
    Error::exception("Invalid variant operation")
}

/// A number as arithmetic sees it.
#[derive(Clone, Copy)]
enum Number {
    /// An integer of up to 64 bits, with or without a sign.
    Int(i128),
    Real(f64),
    Currency(i64),
    Date(f64),
}

impl Number {
    fn real(self) -> f64 {
        match self {
            Number::Int(v) => v as f64,
            Number::Real(v) | Number::Date(v) => v,
            Number::Currency(v) => v as f64 / 10000.0,
        }
    }
}

/// The smallest type that holds an integer.
fn int(v: i128) -> Variant {
    if let Ok(v) = i32::try_from(v) {
        Variant::Integer(v)
    } else if let Ok(v) = i64::try_from(v) {
        Variant::Int64(v)
    } else if let Ok(v) = u64::try_from(v) {
        Variant::UInt64(v)
    } else {
        Variant::Double(v as f64)
    }
}

impl Variant {
    /// The text of a string in the Variant.
    fn text(&self, cp: CodePage) -> Option<Rc<Vec<u16>>> {
        match self {
            Variant::OleStr(s) | Variant::UnicodeString(s) => Some(s.clone()),
            Variant::AnsiString(s) => Some(Rc::new((cp.to_wide)(s))),
            _ => None,
        }
    }

    fn number(&self, to: u16, cp: CodePage) -> Result<Number> {
        Ok(match self {
            Variant::Empty => Number::Int(0),
            Variant::SmallInt(v) => Number::Int(*v as i128),
            Variant::Integer(v) | Variant::Error(v) => Number::Int(*v as i128),
            Variant::Single(v) => Number::Real(*v as f64),
            Variant::Double(v) => Number::Real(*v),
            Variant::Currency(v) => Number::Currency(*v),
            Variant::Date(v) => Number::Date(*v),
            Variant::Boolean(v) => Number::Int(-(*v as i128)),
            Variant::ShortInt(v) => Number::Int(*v as i128),
            Variant::Byte(v) => Number::Int(*v as i128),
            Variant::Word(v) => Number::Int(*v as i128),
            Variant::LongWord(v) => Number::Int(*v as i128),
            Variant::Int64(v) => Number::Int(*v as i128),
            Variant::UInt64(v) => Number::Int(*v as i128),
            Variant::OleStr(_) | Variant::UnicodeString(_) | Variant::AnsiString(_) => {
                let text = narrow(&self.text(cp).unwrap_or_default());
                match number::to_real(&text) {
                    Some(_) if number::to_i64(&text).is_some() => {
                        Number::Int(number::to_i64(&text).unwrap_or(0) as i128)
                    }
                    Some(v) => Number::Real(v),
                    None => return Err(cast_error(self, to)),
                }
            }
            Variant::Null | Variant::Dispatch(_) | Variant::Unknown(_) | Variant::Array(_) => {
                return Err(cast_error(self, to));
            }
        })
    }

    /// The integer of 32 bits, rounded.
    pub(crate) fn to_i32(&self, cp: CodePage) -> Result<i64> {
        let v = self.to_integer(3, cp)?;
        i32::try_from(v)
            .map(|v| v as i64)
            .map_err(|_| overflow(self, 3))
    }

    pub(crate) fn to_u32(&self, cp: CodePage) -> Result<i64> {
        // A condition and a Boolean read a Variant in this way.
        if let Variant::Boolean(b) = self {
            return Ok(*b as i64);
        }
        let v = self.to_integer(0x13, cp)?;
        u32::try_from(v)
            .map(|v| v as i64)
            .map_err(|_| overflow(self, 0x13))
    }

    pub(crate) fn to_i64(&self, cp: CodePage) -> Result<i64> {
        i64::try_from(self.to_integer(0x14, cp)?).map_err(|_| overflow(self, 0x14))
    }

    pub(crate) fn to_u64(&self, cp: CodePage) -> Result<u64> {
        u64::try_from(self.to_integer(0x15, cp)?).map_err(|_| overflow(self, 0x15))
    }

    fn to_integer(&self, to: u16, cp: CodePage) -> Result<i128> {
        Ok(match self.number(to, cp)? {
            Number::Int(v) => v,
            other => {
                let v = other.real().round_ties_even();
                if v.is_nan() || v.abs() >= 1e20 {
                    return Err(overflow(self, to));
                }
                v as i128
            }
        })
    }

    pub(crate) fn to_real(&self, cp: CodePage) -> Result<f64> {
        Ok(self.number(5, cp)?.real())
    }

    pub(crate) fn to_currency(&self, cp: CodePage) -> Result<i64> {
        match self.number(6, cp)? {
            Number::Currency(v) => Ok(v),
            v => Ok((v.real() * 10000.0).round_ties_even() as i64),
        }
    }

    fn to_bool(&self, cp: CodePage) -> Result<bool> {
        if let Some(s) = self.text(cp) {
            match narrow(&s).to_ascii_lowercase().as_str() {
                "true" => return Ok(true),
                "false" => return Ok(false),
                _ => {}
            }
        }
        Ok(self.number(0xB, cp)?.real() != 0.0)
    }

    /// The Variant as a string.
    pub(crate) fn to_wide(&self, cp: CodePage) -> Result<Rc<Vec<u16>>> {
        if let Some(s) = self.text(cp) {
            return Ok(s);
        }
        let s = match self {
            Variant::Empty => String::new(),
            Variant::Boolean(v) => if *v { "True" } else { "False" }.into(),
            // The shortest text which reads back as the same Single.
            Variant::Single(v) => number::from_real(v.to_string().parse().unwrap_or(*v as f64)),
            Variant::Date(v) => date_text(*v),
            _ => match self.number(8, cp)? {
                Number::Int(v) => v.to_string(),
                Number::Currency(v) => number::from_currency(v),
                v => number::from_real(v.real()),
            },
        };
        Ok(Rc::new(wide(&s)))
    }

    /// `not`.
    pub(crate) fn not(&self, cp: CodePage) -> Result<Variant> {
        Ok(match self {
            Variant::Null => Variant::Null,
            Variant::Boolean(v) => Variant::Boolean(!v),
            _ => int(!self.to_integer(3, cp)?),
        })
    }

    /// The negative value.
    pub(crate) fn neg(&self, cp: CodePage) -> Result<Variant> {
        if matches!(self, Variant::Null) {
            return Ok(Variant::Null);
        }
        Ok(match self.number(5, cp)? {
            Number::Int(v) => int(-v),
            Number::Real(v) => Variant::Double(-v),
            Number::Currency(v) => Variant::Currency(v.wrapping_neg()),
            Number::Date(v) => Variant::Date(-v),
        })
    }

    /// An arithmetic operator. `/` between integers is `div`, as the original
    /// has it.
    pub(crate) fn calc(&self, op: BinOp, other: &Variant, cp: CodePage) -> Result<Variant> {
        use BinOp::*;
        let (a, b) = (self, other);
        if matches!(
            a,
            Variant::Array(_) | Variant::Dispatch(_) | Variant::Unknown(_)
        ) || matches!(
            b,
            Variant::Array(_) | Variant::Dispatch(_) | Variant::Unknown(_)
        ) {
            return Err(invalid_op());
        }
        if matches!(a, Variant::Null) || matches!(b, Variant::Null) {
            return Ok(Variant::Null);
        }
        if op == Add
            && let (Some(x), Some(y)) = (a.text(cp), b.text(cp))
        {
            if let (Variant::AnsiString(x), Variant::AnsiString(y)) = (a, b) {
                return Ok(Variant::AnsiString(Rc::new([&x[..], &y[..]].concat())));
            }
            let s = Rc::new([&x[..], &y[..]].concat());
            return Ok(match (a, b) {
                (Variant::OleStr(_), Variant::OleStr(_)) => Variant::OleStr(s),
                _ => Variant::UnicodeString(s),
            });
        }
        if let (And | Or | Xor, Variant::Boolean(x), Variant::Boolean(y)) = (op, a, b) {
            return Ok(Variant::Boolean(match op {
                And => x & y,
                Or => x | y,
                _ => x ^ y,
            }));
        }
        let float = matches!(
            a,
            Variant::Single(_) | Variant::Double(_) | Variant::Currency(_)
        );
        if matches!(op, Mod | Shl | Shr | And | Or | Xor) || op == Div && !float {
            let (x, y) = (a.to_integer(3, cp)?, b.to_integer(3, cp)?);
            return int_calc(op, x, y);
        }
        let (x, y) = (a.number(5, cp)?, b.number(5, cp)?);
        // A string among numbers counts as a Double.
        let text = a.text(cp).is_some() || b.text(cp).is_some();
        if let (Number::Int(x), Number::Int(y), false) = (x, y, text || op == Div) {
            return Ok(int(match op {
                Add => x + y,
                Sub => x - y,
                _ => x.saturating_mul(y),
            }));
        }
        let (rx, ry) = (x.real(), y.real());
        let v = match op {
            Add => rx + ry,
            Sub => rx - ry,
            Mul => rx * ry,
            _ if ry == 0.0 => {
                let text = "Floating point division by zero";
                return Err(Error::new(super::error::ErrorCode::DivideByZero, text));
            }
            _ => rx / ry,
        };
        if !v.is_finite() {
            let text = "Floating point overflow";
            return Err(Error::new(super::error::ErrorCode::MathError, text));
        }
        Ok(match (x, y) {
            (Number::Date(_), Number::Date(_)) if op == Sub => Variant::Double(v),
            (Number::Date(_), _) | (_, Number::Date(_)) => Variant::Date(v),
            (Number::Currency(_), Number::Currency(_) | Number::Int(_))
            | (Number::Int(_), Number::Currency(_)) => {
                Variant::Currency((v * 10000.0).round_ties_even() as i64)
            }
            _ => Variant::Double(v),
        })
    }

    /// The order of two Variants, or `None` if there is none.
    fn order(&self, other: &Variant, cp: CodePage) -> Result<Option<Ordering>> {
        let (a, b) = (self, other);
        match (a, b) {
            (Variant::Null, Variant::Null) | (Variant::Empty, Variant::Empty) => {
                return Ok(Some(Ordering::Equal));
            }
            (Variant::Null, _) => return Ok(Some(Ordering::Less)),
            (_, Variant::Null) => return Ok(Some(Ordering::Greater)),
            (
                Variant::Dispatch(x) | Variant::Unknown(x),
                Variant::Dispatch(y) | Variant::Unknown(y),
            ) => return Ok((x == y).then_some(Ordering::Equal)),
            (Variant::Boolean(x), y) => return Ok(Some(x.cmp(&y.to_bool(cp)?))),
            (x, Variant::Boolean(y)) => return Ok(Some(x.to_bool(cp)?.cmp(y))),
            (Variant::Array(_), _) | (_, Variant::Array(_)) => return Err(invalid_op()),
            _ => {}
        }
        let empty = Rc::new(vec![]);
        match (a.text(cp), b.text(cp)) {
            (Some(x), Some(y)) => return Ok(Some(x.cmp(&y))),
            (Some(x), None) if matches!(b, Variant::Empty) => return Ok(Some(x.cmp(&empty))),
            (None, Some(y)) if matches!(a, Variant::Empty) => return Ok(Some(empty.cmp(&y))),
            _ => {}
        }
        Ok(match (a.number(5, cp)?, b.number(5, cp)?) {
            (Number::Int(x), Number::Int(y)) => Some(x.cmp(&y)),
            (x, y) => x.real().partial_cmp(&y.real()),
        })
    }

    pub(crate) fn compare(&self, op: CmpOp, other: &Variant, cp: CodePage) -> Result<bool> {
        let order = self.order(other, cp)?;
        if order.is_none() && !matches!(op, CmpOp::Eq | CmpOp::Ne) {
            return Err(invalid_op());
        }
        Ok(ordered(op, order))
    }
}

/// Whether an order fits a comparing operator.
pub(crate) fn ordered(op: CmpOp, order: Option<Ordering>) -> bool {
    match op {
        CmpOp::Ge => order.is_some_and(Ordering::is_ge),
        CmpOp::Le => order.is_some_and(Ordering::is_le),
        CmpOp::Gt => order == Some(Ordering::Greater),
        CmpOp::Lt => order == Some(Ordering::Less),
        CmpOp::Eq | CmpOp::In => order == Some(Ordering::Equal),
        CmpOp::Ne => order != Some(Ordering::Equal),
    }
}

fn int_calc(op: BinOp, x: i128, y: i128) -> Result<Variant> {
    if matches!(op, BinOp::Div | BinOp::Mod) && y == 0 {
        return Err(super::ops::divide_by_zero());
    }
    let small = i32::try_from(x).is_ok();
    let shift = if small { y as u32 & 31 } else { y as u32 & 63 };
    Ok(int(match op {
        BinOp::Div => x / y,
        BinOp::Mod => x % y,
        BinOp::Shl if small => ((x as i32) << shift) as i128,
        BinOp::Shl => ((x as i64) << shift) as i128,
        BinOp::Shr if small => ((x as u32 >> shift) as i32) as i128,
        BinOp::Shr => ((x as u64 >> shift) as i64) as i128,
        BinOp::And => x & y,
        BinOp::Or => x | y,
        _ => x ^ y,
    }))
}

/// `DateTimeToStr` with the settings of the United States.
fn date_text(v: f64) -> String {
    // Days since 30 December 1899. The part of a day counts forward even before
    // that date.
    let ms = (v.fract().abs() * 86_400_000.0).round() as i64;
    let days = v.trunc() as i64 + ms / 86_400_000;
    let ms = ms % 86_400_000;
    // To a calendar date, with years which begin in March.
    let z = days.clamp(-700_000, 3_000_000) + 693_899;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    let date = format!("{month}/{day}/{year}");
    if ms == 0 {
        return date;
    }
    let s = ms / 1000;
    let (h, half) = (s / 3600, if s < 43_200 { "AM" } else { "PM" });
    let hour = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{date} {hour}:{:02}:{:02} {half}", s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date_text(0.0), "12/30/1899");
        assert_eq!(date_text(36526.5), "1/1/2000 12:00:00 PM");
        assert_eq!(date_text(45351.25), "2/29/2024 6:00:00 AM");
    }

    #[test]
    fn strings_and_numbers() {
        let cp = CodePage::default();
        let s = |s: &str| Variant::UnicodeString(Rc::new(wide(s)));
        let text = |v: Variant| narrow(&v.to_wide(cp).unwrap());
        assert_eq!(text(s("1").calc(BinOp::Add, &s("2"), cp).unwrap()), "12");
        assert_eq!(
            text(s("1").calc(BinOp::Add, &Variant::Integer(2), cp).unwrap()),
            "3"
        );
        let max = Variant::Integer(i32::MAX);
        assert_eq!(
            text(max.calc(BinOp::Add, &Variant::Integer(1), cp).unwrap()),
            "2147483648"
        );
        assert_eq!(
            Variant::Null.to_i32(cp).unwrap_err().message(),
            "Could not convert variant of type (Null) into type (Integer)"
        );
        assert!(Variant::Double(0.5).to_i32(cp) == Ok(0));
        assert!(
            s("10")
                .compare(CmpOp::Gt, &Variant::Integer(9), cp)
                .unwrap()
        );
    }
}
