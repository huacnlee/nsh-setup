// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! `Format`.

use std::{iter::Peekable, str::Chars};

/// An argument of [`format`].
#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    /// A number of 32 bits.
    Integer(i32),
    /// A number of 64 bits.
    Int64(i64),
    /// A real number.
    Real(f64),
    /// A `Currency`, in units of 1/10000.
    Currency(i64),
    /// A text or a character.
    Text(String),
    /// Something that no placeholder takes.
    Other,
}

/// How numbers are written in the user's country.
#[derive(Clone, Debug)]
pub struct Separators {
    /// Between the digits before and after the point.
    pub decimal: String,
    /// Between groups of three digits.
    pub thousand: String,
    /// The sign for money.
    pub currency: String,
    /// Where the sign goes: before the amount, after it, and the same with a space between.
    pub currency_format: u32,
    /// Where the minus and the sign of a negative amount go, as `NegCurrFormat` counts it.
    pub negative_currency_format: u32,
    /// How many digits an amount has after the point.
    pub currency_decimals: usize,
}

impl Default for Separators {
    fn default() -> Self {
        Self {
            decimal: ".".to_owned(),
            thousand: ",".to_owned(),
            currency: "$".to_owned(),
            currency_format: 0,
            negative_currency_format: 0,
            currency_decimals: 2,
        }
    }
}

/// The most digits that a real number has.
const DIGITS: usize = 18;

/// The digits of a number, without zeros at the end. The point is before the digit `point`.
struct Decimal {
    digits: Vec<u8>,
    point: i32,
    negative: bool,
}

impl Decimal {
    fn new(digits: Vec<u8>, point: i32, negative: bool) -> Self {
        let length = digits
            .iter()
            .rposition(|&digit| digit != b'0')
            .map_or(0, |last| last + 1);
        Self {
            negative: negative && length > 0,
            point: if length > 0 { point } else { 0 },
            digits: digits[..length].to_vec(),
        }
    }

    fn from_real(value: f64) -> Self {
        let text = format!("{:.*e}", DIGITS - 1, value.abs());
        let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        Self::new(
            mantissa.bytes().filter(u8::is_ascii_digit).collect(),
            exponent.parse::<i32>().unwrap_or_default() + 1,
            value < 0.0,
        )
    }

    fn from_currency(value: i64) -> Self {
        let digits = value.unsigned_abs().to_string().into_bytes();
        let point = digits.len() as i32 - 4;
        Self::new(digits, point, value < 0)
    }

    /// Keeps so many digits, and rounds the last one half up.
    fn round(self, keep: i32) -> Self {
        let Ok(keep) = usize::try_from(keep) else {
            return Self::new(Vec::new(), 0, false);
        };
        if keep >= self.digits.len() {
            return self;
        }
        let mut digits = self.digits[..keep].to_vec();
        let mut point = self.point;
        if self.digits[keep] >= b'5' {
            while digits.last() == Some(&b'9') {
                digits.pop();
            }
            match digits.last_mut() {
                Some(last) => *last += 1,
                None => {
                    digits.push(b'1');
                    point += 1;
                }
            }
        }
        Self::new(digits, point, self.negative)
    }

    fn digit(&self, at: i32) -> char {
        usize::try_from(at)
            .ok()
            .and_then(|at| self.digits.get(at))
            .map_or('0', |&digit| digit.into())
    }

    fn fixed(&self, decimals: usize, separators: &Separators, has_groups: bool) -> String {
        let mut out = String::new();
        for at in 0..self.point {
            if has_groups && at > 0 && (self.point - at) % 3 == 0 {
                out.push_str(&separators.thousand);
            }
            out.push(self.digit(at));
        }
        if out.is_empty() {
            out.push('0');
        }
        if decimals > 0 {
            out.push_str(&separators.decimal);
            out.extend((0..decimals as i32).map(|at| self.digit(self.point + at)));
        }
        out
    }

    fn mantissa(&self, precision: usize, separators: &Separators) -> String {
        let mut out = String::from(self.digit(0));
        if precision > 1 {
            out.push_str(&separators.decimal);
            out.extend((1..precision as i32).map(|at| self.digit(at)));
        }
        out
    }

    fn exponent(&self) -> i32 {
        match self.digits.is_empty() {
            true => 0,
            false => self.point - 1,
        }
    }

    fn general(&self, precision: usize, separators: &Separators) -> String {
        if self.digits.is_empty() {
            return "0".to_owned();
        }
        if self.point > precision as i32 || self.point < -3 {
            let mantissa = self.mantissa(self.digits.len(), separators);
            let exponent = self.exponent();
            let sign = if exponent < 0 { "-" } else { "" };
            return format!("{mantissa}E{sign}{:03}", exponent.abs());
        }
        let decimals = (self.digits.len() as i32 - self.point).max(0) as usize;
        self.fixed(decimals, separators, false)
    }
}

fn real(decimal: Decimal, kind: char, precision: Option<usize>, separators: &Separators) -> String {
    let (negative, text) = if matches!(kind, 'E' | 'G') {
        let precision = precision.filter(|&p| p <= DIGITS).unwrap_or(15).max(1);
        let decimal = decimal.round(precision as i32);
        let text = match kind {
            'E' => {
                let exponent = decimal.exponent();
                let sign = if exponent < 0 { '-' } else { '+' };
                let mantissa = decimal.mantissa(precision, separators);
                format!("{mantissa}E{sign}{:03}", exponent.abs())
            }
            _ => decimal.general(precision, separators),
        };
        (decimal.negative, text)
    } else {
        let default = match kind {
            'M' => separators.currency_decimals,
            _ => 2,
        };
        let decimals = precision.unwrap_or(default).min(DIGITS);
        let point = decimal.point;
        let decimal = decimal.round(point + decimals as i32);
        if decimal.point > DIGITS as i32 {
            // There is no room for all digits.
            (decimal.negative, decimal.general(DIGITS, separators))
        } else {
            let text = decimal.fixed(decimals, separators, kind != 'F');
            if kind == 'M' {
                return money(decimal.negative, &text, separators);
            }
            (decimal.negative, text)
        }
    };
    match negative {
        true => format!("-{text}"),
        false => text,
    }
}

fn money(negative: bool, amount: &str, separators: &Separators) -> String {
    let pattern = match negative {
        false => match separators.currency_format {
            0 => "$1",
            1 => "1$",
            2 => "$ 1",
            _ => "1 $",
        },
        true => match separators.negative_currency_format {
            0 => "($1)",
            1 => "-$1",
            2 => "$-1",
            3 => "$1-",
            4 => "(1$)",
            5 => "-1$",
            6 => "1-$",
            7 => "1$-",
            8 => "-1 $",
            9 => "-$ 1",
            10 => "1 $-",
            11 => "$ 1-",
            12 => "$ -1",
            13 => "1- $",
            14 => "($ 1)",
            _ => "(1 $)",
        },
    };
    let mut out = String::new();
    for character in pattern.chars() {
        match character {
            '$' => out.push_str(&separators.currency),
            '1' => out.push_str(amount),
            character => out.push(character),
        }
    }
    out
}

fn integer(argument: &Argument, kind: char, precision: Option<usize>) -> Option<String> {
    let (negative, digits) = match (argument, kind) {
        (Argument::Integer(value), 'D') => (*value < 0, value.unsigned_abs().to_string()),
        (Argument::Int64(value), 'D') => (*value < 0, value.unsigned_abs().to_string()),
        (Argument::Integer(value), 'U') => (false, (*value as u32).to_string()),
        (Argument::Int64(value), 'U') => (false, (*value as u64).to_string()),
        (Argument::Integer(value), 'X') => (false, format!("{value:X}")),
        (Argument::Int64(value), 'X') => (false, format!("{value:X}")),
        _ => return None,
    };
    // A precision above 16 has no effect.
    let least = precision.filter(|&p| p <= 16).unwrap_or_default();
    let zeros = "0".repeat(least.saturating_sub(digits.len()));
    let sign = if negative { "-" } else { "" };
    Some(format!("{sign}{zeros}{digits}"))
}

enum Failure {
    Invalid,
    Missing,
}

/// The text that is left, and the arguments.
struct Reader<'a> {
    characters: Peekable<Chars<'a>>,
    arguments: &'a [Argument],
    next: usize,
}

impl<'a> Reader<'a> {
    fn argument(&mut self) -> Result<&'a Argument, Failure> {
        let argument = self.arguments.get(self.next).ok_or(Failure::Missing)?;
        self.next += 1;
        Ok(argument)
    }

    /// Reads a number, or takes it from an argument for `*`.
    fn number(&mut self) -> Result<Option<i32>, Failure> {
        if self.characters.next_if_eq(&'*').is_some() {
            return match self.argument()? {
                Argument::Integer(value) => Ok(Some(*value)),
                _ => Err(Failure::Invalid),
            };
        }
        let mut value = None;
        while let Some(digit) = self.characters.next_if(char::is_ascii_digit) {
            let digit = digit.to_digit(10).unwrap_or_default() as i32;
            let number: i32 = value.unwrap_or_default();
            value = Some(number.saturating_mul(10).saturating_add(digit));
        }
        Ok(value)
    }

    /// Reads what follows a `%`, and returns the text for it.
    fn placeholder(&mut self, separators: &Separators) -> Result<String, Failure> {
        let mut is_left = self.characters.next_if_eq(&'-').is_some();
        let mut width = self.number()?;
        if !is_left && self.characters.next_if_eq(&':').is_some() {
            // The number of an argument.
            self.next = usize::try_from(width.unwrap_or_default()).map_err(|_| Failure::Invalid)?;
            is_left = self.characters.next_if_eq(&'-').is_some();
            width = self.number()?;
        }
        let precision = match self.characters.next_if_eq(&'.') {
            Some(_) => usize::try_from(self.number()?.unwrap_or_default()).ok(),
            None => None,
        };
        let kind = self.characters.next().ok_or(Failure::Invalid)?;
        let kind = kind.to_ascii_uppercase();
        if !"DUEFGNMPSX".contains(kind) {
            return Err(Failure::Invalid);
        }
        let argument = self.argument()?;
        let text = match (argument, kind) {
            (Argument::Text(text), 'S') => match precision {
                Some(length) => text.chars().take(length).collect(),
                None => text.clone(),
            },
            (Argument::Real(value), 'E' | 'F' | 'G' | 'N' | 'M') => match value {
                value if value.is_nan() => "NAN".to_owned(),
                value if value.is_infinite() => match *value > 0.0 {
                    true => "INF".to_owned(),
                    false => "-INF".to_owned(),
                },
                value => real(Decimal::from_real(*value), kind, precision, separators),
            },
            (Argument::Currency(value), 'E' | 'F' | 'G' | 'N' | 'M') => {
                real(Decimal::from_currency(*value), kind, precision, separators)
            }
            _ => integer(argument, kind, precision).ok_or(Failure::Invalid)?,
        };
        let width = usize::try_from(width.unwrap_or_default()).unwrap_or_default();
        Ok(match is_left {
            true => format!("{text:<width$}"),
            false => format!("{text:>width$}"),
        })
    }
}

/// Puts arguments into the placeholders of a text. An error is the message of the exception.
pub fn format(
    text: &str,
    arguments: &[Argument],
    separators: &Separators,
) -> Result<String, String> {
    let mut reader = Reader {
        characters: text.chars().peekable(),
        arguments,
        next: 0,
    };
    let mut out = String::with_capacity(text.len());
    while let Some(character) = reader.characters.next() {
        if character != '%' || reader.characters.next_if_eq(&'%').is_some() {
            out.push(character);
            continue;
        }
        let placeholder = reader.placeholder(separators).map_err(|failure| {
            // Messages only have the start of the text.
            let start: String = text.chars().take(31).collect();
            match failure {
                Failure::Invalid => {
                    format!("Format '{start}' invalid or incompatible with argument")
                }
                Failure::Missing => format!("No argument for format '{start}'"),
            }
        })?;
        out.push_str(&placeholder);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        use Argument::{Currency, Int64, Integer, Real, Text};
        let format = |text, argument| format(text, &[argument], &Separators::default());
        for (text, argument, expected) in [
            ("%d%%", Integer(-5), "-5%"),
            ("[%5d]", Integer(42), "[   42]"),
            ("[%-5d]", Integer(42), "[42   ]"),
            ("%.4d", Integer(-42), "-0042"),
            ("%u", Integer(-1), "4294967295"),
            ("%x", Integer(-1), "FFFFFFFF"),
            ("%.4x", Int64(255), "00FF"),
            ("%.2s", Text("abc".to_owned()), "ab"),
            ("%0:s%0:s", Text("a".to_owned()), "aa"),
            ("%f", Real(1234.565), "1234.57"),
            ("%f", Real(0.005), "0.01"),
            ("%.3f", Real(-0.0004), "0.000"),
            ("%.1f", Real(9.96), "10.0"),
            ("%.0f", Real(0.4), "0"),
            ("%.3f", Real(0.05), "0.050"),
            ("%n", Real(1234567.891), "1,234,567.89"),
            ("%m", Real(-3.5), "($3.50)"),
            ("%m", Currency(35_000), "$3.50"),
            ("%.3e", Real(1234.5), "1.23E+003"),
            ("%g", Real(0.5), "0.5"),
            ("%g", Real(1e20), "1E020"),
            ("%g", Real(100.0), "100"),
            ("%g", Real(0.00001), "1E-005"),
            ("%g", Real(0.0), "0"),
        ] {
            assert_eq!(format(text, argument), Ok(expected.to_owned()), "{text}");
        }
        assert_eq!(
            format("%s", Integer(1)),
            Err("Format '%s' invalid or incompatible with argument".to_owned())
        );
        assert_eq!(
            format("%d%d", Integer(1)),
            Err("No argument for format '%d%d'".to_owned())
        );
    }
}
