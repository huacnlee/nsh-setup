// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! Constant values and the arithmetic with them while compiling, after `PreCalc` in
//! `uPSCompiler.pas`.

use super::{
    messages::Error,
    types::{Env, TypeId},
};
use crate::{
    base::BaseType::{self, *},
    text::{ansi_to_wide, wide_to_ansi},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Data {
    /// Integers, enumerations and characters, cut to the width of the type.
    Int(i64),
    Real(f64),
    Ansi(Vec<u8>),
    Wide(Vec<u16>),
    /// The bits of a set.
    Set(Vec<u8>),
    /// A type, as the right side of `is` and `as` has it.
    Type(TypeId),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Value {
    pub ty: TypeId,
    pub data: Data,
}

/// The binary operators, with the ones for comparing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Bin {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    Mod,
    Shl,
    Shr,
    And,
    Or,
    Xor,
    As,
    Ge,
    Le,
    Gt,
    Lt,
    Eq,
    Ne,
    Is,
    In,
}

impl Value {
    pub(crate) fn int(ty: TypeId, v: i64) -> Self {
        Value {
            ty,
            data: Data::Int(v),
        }
    }

    /// `GetInt64` and the like. The caller cuts the value to a width.
    pub(crate) fn as_int(&self) -> Option<i64> {
        match self.data {
            Data::Int(v) => Some(v),
            _ => None,
        }
    }

    pub(crate) fn as_real(&self, base: BaseType) -> Option<f64> {
        match self.data {
            Data::Int(v) if base == U64 => Some(v as u64 as f64),
            Data::Int(v) if base != Enum => Some(v as f64),
            Data::Real(v) => Some(v),
            _ => None,
        }
    }

    pub(crate) fn as_wide(&self, base: BaseType) -> Option<Vec<u16>> {
        Some(match &self.data {
            Data::Int(v) if base == Char => ansi_to_wide(&[*v as u8]),
            Data::Int(v) if base == WideChar => vec![*v as u16],
            Data::Ansi(s) => ansi_to_wide(s),
            Data::Wide(s) => s.clone(),
            _ => return None,
        })
    }

    pub(crate) fn as_ansi(&self, base: BaseType) -> Option<Vec<u8>> {
        Some(match &self.data {
            Data::Int(v) if base == Char => vec![*v as u8],
            Data::Int(v) if base == WideChar => wide_to_ansi(&[*v as u16]),
            Data::Ansi(s) => s.clone(),
            Data::Wide(s) => wide_to_ansi(s),
            _ => return None,
        })
    }
}

/// Rounds to the precision which a real type has.
pub(crate) fn round_real(base: BaseType, v: f64) -> f64 {
    match base {
        Single => v as f32 as f64,
        Currency => (v * 10000.0).round_ties_even() / 10000.0,
        _ => v,
    }
}

/// Integer arithmetic. The operands are cut to the width of the left type, as
/// the original reads the right one by the kind of the left one. `None` for a
/// division by zero.
pub(crate) fn int_op(base: BaseType, op: Bin, a: i64, b: i64) -> Option<i64> {
    // The type which the processor calculates in.
    let wide = match base {
        U8 | U16 | U32 | Enum => U32,
        S8 | S16 | S32 => S32,
        other => other,
    };
    let b = wide.truncate(b);
    let shift = if matches!(wide, U64 | S64) {
        b as u32 & 63
    } else {
        b as u32 & 31
    };
    let r = match op {
        Bin::Add => a.wrapping_add(b),
        Bin::Sub => a.wrapping_sub(b),
        Bin::Mul => a.wrapping_mul(b),
        Bin::Div | Bin::IntDiv | Bin::Mod if b == 0 => return None,
        Bin::Div | Bin::IntDiv if wide == U64 => (a as u64 / b as u64) as i64,
        Bin::Div | Bin::IntDiv => a.wrapping_div(b),
        Bin::Mod if wide == U64 => (a as u64 % b as u64) as i64,
        Bin::Mod => a.wrapping_rem(b),
        Bin::Shl => a.wrapping_shl(shift),
        // `shr` fills with zeros, in the width calculated in.
        Bin::Shr if matches!(wide, U64 | S64) => ((a as u64) >> shift) as i64,
        Bin::Shr => ((a as u32) >> shift) as i64,
        Bin::And => a & b,
        Bin::Or => a | b,
        Bin::Xor => a ^ b,
        _ => return None,
    };
    Some(base.truncate(r))
}

fn compare<T: PartialOrd>(op: Bin, a: &T, b: &T) -> Option<bool> {
    Some(match op {
        Bin::Ge => a >= b,
        Bin::Le => a <= b,
        Bin::Gt => a > b,
        Bin::Lt => a < b,
        Bin::Eq => a == b,
        Bin::Ne => a != b,
        _ => return None,
    })
}

fn set_op(op: Bin, a: &[u8], b: &[u8]) -> Option<Result<Vec<u8>, bool>> {
    let zip = |f: fn(u8, u8) -> u8| Some(Ok(a.iter().zip(b).map(|(x, y)| f(*x, *y)).collect()));
    let subset = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(x, y)| x & y == *x);
    match op {
        Bin::Add => zip(|x, y| x | y),
        Bin::Sub => zip(|x, y| x & !y),
        Bin::Mul => zip(|x, y| x & y),
        Bin::Le => Some(Err(subset(a, b))),
        Bin::Ge => Some(Err(subset(b, a))),
        Bin::Eq => Some(Err(a == b)),
        Bin::Ne => Some(Err(a != b)),
        _ => None,
    }
}

/// `PreCalc`: calculates `a op b`.
pub(crate) fn calculate(env: &mut Env, a: &Value, b: &Value, op: Bin) -> Result<Value, Error> {
    let mut a = a.clone();
    let mut ba = env.base(a.ty);
    let bb = env.base(b.ty);
    let mismatch = Error::TypeMismatch;
    if bb.is_real()
        && ba.is_int()
        && let Some(v) = a.as_real(ba)
    {
        a = Value {
            ty: b.ty,
            data: Data::Real(round_real(bb, v)),
        };
        ba = bb;
    }
    if op == Bin::Add
        && matches!(ba, Char | String)
        && matches!(bb, WideChar | WideString | UnicodeString)
        && b.as_wide(bb).is_some_and(|s| s.iter().any(|&c| c > 127))
    {
        a = Value {
            ty: env.base_type(UnicodeString),
            data: Data::Wide(a.as_wide(ba).unwrap_or_default()),
        };
        ba = UnicodeString;
    }
    let bool_type = env.bool_type;
    let boolean = |v: bool| Ok(Value::int(bool_type, v as i64));
    let comparing = matches!(
        op,
        Bin::Ge | Bin::Le | Bin::Gt | Bin::Lt | Bin::Eq | Bin::Ne
    );

    if op == Bin::In {
        return match (&b.data, a.as_int()) {
            (Data::Set(bits), Some(v)) if env.set_elem(b.ty) == Some(a.ty) => boolean(
                bits.get(v as usize / 8)
                    .is_some_and(|x| x >> (v & 7) & 1 != 0),
            ),
            _ => Err(mismatch),
        };
    }
    if ba.is_int() || ba == Enum {
        let (x, y) = (
            a.as_int().ok_or(Error::TypeMismatch)?,
            b.as_int().ok_or(mismatch)?,
        );
        let allowed = ba != Enum
            || matches!(
                op,
                Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Eq | Bin::Ne
            );
        if !allowed || matches!(op, Bin::As | Bin::Is) {
            return Err(Error::TypeMismatch);
        }
        if comparing {
            let r = match ba {
                U64 => compare(op, &(x as u64), &(y as u64)),
                S64 => compare(op, &x, &y),
                U8 | U16 | U32 => compare(op, &x, &(y as u32 as i64)),
                _ => compare(op, &(x as i32), &(y as i32)),
            };
            return boolean(r.ok_or(Error::TypeMismatch)?);
        }
        let v = int_op(ba, op, x, y).ok_or(Error::DivideByZero)?;
        return Ok(Value::int(a.ty, v));
    }
    if ba.is_real() {
        let (x, y) = (
            a.as_real(ba).ok_or(Error::TypeMismatch)?,
            b.as_real(bb).ok_or(mismatch)?,
        );
        if comparing {
            return boolean(compare(op, &x, &y).ok_or(Error::TypeMismatch)?);
        }
        let v = match op {
            Bin::Add => x + y,
            Bin::Sub => x - y,
            Bin::Mul => x * y,
            Bin::Div | Bin::IntDiv if y == 0.0 => return Err(Error::DivideByZero),
            Bin::Div | Bin::IntDiv => x / y,
            _ => return Err(Error::TypeMismatch),
        };
        return Ok(Value {
            ty: a.ty,
            data: Data::Real(round_real(ba, v)),
        });
    }
    if let (Data::Set(x), Data::Set(y)) = (&a.data, &b.data) {
        if a.ty != b.ty {
            return Err(mismatch);
        }
        return match set_op(op, x, y).ok_or(mismatch)? {
            Ok(bits) => Ok(Value {
                ty: a.ty,
                data: Data::Set(bits),
            }),
            Err(v) => boolean(v),
        };
    }
    match ba {
        Char | String => {
            let (x, y) = (
                a.as_ansi(ba).ok_or(Error::TypeMismatch)?,
                b.as_ansi(bb).ok_or(mismatch)?,
            );
            if comparing {
                return boolean(compare(op, &x, &y).ok_or(Error::TypeMismatch)?);
            }
            if op != Bin::Add {
                return Err(Error::TypeMismatch);
            }
            let ty = if ba == Char {
                env.base_type(String)
            } else {
                a.ty
            };
            Ok(Value {
                ty,
                data: Data::Ansi([x, y].concat()),
            })
        }
        WideChar | WideString | UnicodeString => {
            let (x, y) = (
                a.as_wide(ba).ok_or(Error::TypeMismatch)?,
                b.as_wide(bb).ok_or(mismatch)?,
            );
            if comparing {
                return boolean(compare(op, &x, &y).ok_or(Error::TypeMismatch)?);
            }
            if op != Bin::Add {
                return Err(Error::TypeMismatch);
            }
            let ty = if ba == WideChar {
                env.base_type(UnicodeString)
            } else {
                a.ty
            };
            Ok(Value {
                ty,
                data: Data::Wide([x, y].concat()),
            })
        }
        _ => Err(mismatch),
    }
}
