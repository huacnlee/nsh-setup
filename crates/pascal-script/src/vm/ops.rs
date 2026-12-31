// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! Conversions, arithmetic and comparisons, after `SetVariantValue`, `DoCalc` and `DoBooleanCalc`
//! in `uPSRuntime.pas`.

use std::{
    cell::{Cell, OnceCell},
    rc::Rc,
};

use super::{
    error::{Error, ErrorCode},
    host::CodePage,
    value::{AnyValue, ObjectRef, ProcRef, Value, Variant as Var, VariantArray},
    variant::ordered,
};
use crate::{
    base::BaseType,
    bytecode::{BinOp, CmpOp, Const, ConstData, Program, Type as Ty, TypeId},
};

type Result<T> = std::result::Result<T, Error>;

/// The most elements of an array and units of a string.
pub(crate) const MAX_ELEMENTS: usize = 1 << 26;
const MAX_STRING: usize = 1 << 29;

pub(crate) fn divide_by_zero() -> Error {
    Error::new(ErrorCode::DivideByZero, "Division by zero")
}

/// The result of a calculation with reals, which the processor would refuse if
/// it is no number.
pub(crate) fn real(v: f64) -> Result<f64> {
    if v.is_nan() {
        Err(Error::new(
            ErrorCode::MathError,
            "Invalid floating point operation",
        ))
    } else if v.is_infinite() {
        Err(Error::new(ErrorCode::MathError, "Floating point overflow"))
    } else {
        Ok(v)
    }
}

/// `items` copies of a value.
pub(crate) fn repeated<T: Clone>(value: T, count: usize) -> Result<Vec<T>> {
    let mut v = Vec::new();
    resize(&mut v, count, value)?;
    Ok(v)
}

/// Changes the length of a list, or fails if there is no room for it.
pub(crate) fn resize<T: Clone>(v: &mut Vec<T>, len: usize, value: T) -> Result<()> {
    let limit = if size_of::<T>() > 2 {
        MAX_ELEMENTS
    } else {
        MAX_STRING
    };
    if len > limit || v.try_reserve(len.saturating_sub(v.len())).is_err() {
        return Err(Error::out_of_memory());
    }
    v.resize(len, value);
    Ok(())
}

/// Joins two lists, or fails if the result is too long.
fn append<T: Clone>(a: &mut Rc<Vec<T>>, b: &[T]) -> Result<()> {
    if a.len() + b.len() > MAX_STRING {
        return Err(Error::out_of_memory());
    }
    Rc::make_mut(a).extend_from_slice(b);
    Ok(())
}

/// A program with what the operations need.
#[derive(Debug)]
pub(crate) struct Runtime {
    pub program: Rc<Program>,
    pub code_page: Cell<CodePage>,
    defaults: Vec<OnceCell<Value>>,
}

impl Runtime {
    pub(crate) fn new(program: Program, code_page: CodePage) -> Self {
        let defaults = program.types.iter().map(|_| OnceCell::new()).collect();
        Runtime {
            program: Rc::new(program),
            code_page: Cell::new(code_page),
            defaults,
        }
    }

    pub(crate) fn ty(&self, ty: TypeId) -> &Ty {
        &self.program.types[ty as usize]
    }

    pub(crate) fn base(&self, ty: TypeId) -> BaseType {
        self.ty(ty).base()
    }

    /// The value which a variable has at first.
    pub(crate) fn default(&self, ty: TypeId) -> Result<Value> {
        if let Some(v) = self.defaults[ty as usize].get() {
            return Ok(v.clone());
        }
        let v = match self.ty(ty) {
            Ty::Single | Ty::Double | Ty::Extended => Value::Real(0.0),
            Ty::Currency => Value::Currency(0),
            Ty::AnsiString | Ty::PChar => Value::Ansi(Rc::default()),
            Ty::WideString | Ty::UnicodeString => Value::Wide(Rc::default()),
            Ty::Variant => Value::Variant(Var::Empty),
            Ty::Record(fields) => Value::record(
                fields
                    .iter()
                    .map(|&f| self.default(f))
                    .collect::<Result<_>>()?,
            ),
            Ty::StaticArray { elem, len, .. } => {
                let elem = self.default(*elem)?;
                Value::StaticArray(Rc::new(repeated(elem, *len as usize)?))
            }
            Ty::Array(_) => Value::Array(None),
            Ty::Set { bits } => Value::Set(Rc::new(repeated(0u8, bits.div_ceil(8) as usize)?)),
            Ty::ProcPtr => Value::Proc(ProcRef::Nil),
            Ty::Class(_) => Value::Object(ObjectRef::NIL),
            Ty::Interface { .. } => Value::Interface(None),
            Ty::Any => Value::None,
            _ => Value::Int(0),
        };
        Ok(self.defaults[ty as usize].get_or_init(|| v).clone())
    }

    pub(crate) fn constant(&self, c: &Const) -> Result<Value> {
        let base = self.base(c.ty);
        Ok(match &c.data {
            ConstData::Int(v) if base == BaseType::Currency => Value::Currency(*v),
            ConstData::Int(v) => Value::Int(base.truncate(*v)),
            ConstData::Real(v) if base == BaseType::Single => Value::Real(*v as f32 as f64),
            ConstData::Real(v) => Value::Real(*v),
            ConstData::Bytes(b) if base == BaseType::Set => Value::Set(Rc::new(b.clone())),
            ConstData::Bytes(b) => Value::ansi(b.clone()),
            ConstData::Wide(s) => Value::Wide(Rc::new(s.clone())),
            ConstData::Default => self.default(c.ty)?,
            ConstData::Proc(p) => Value::Proc(ProcRef::Script(*p)),
        })
    }

    // Reading a value as another type

    /// `PSGetUInt`, `PSGetInt`, `PSGetInt64` or `PSGetUInt64`, by the type
    /// wanted.
    fn int(&self, v: &Value, from: BaseType, to: BaseType) -> Result<i64> {
        use BaseType::*;
        let cp = self.code_page.get();
        let i = match v {
            Value::Int(i) => *i,
            Value::Variant(v) => match to {
                S64 => v.to_i64(cp)?,
                U64 => v.to_u64(cp)? as i64,
                S8 | S16 | S32 => v.to_i32(cp)?,
                _ => match v {
                    Var::AnsiString(s) if s.len() == 1 => s[0] as i64,
                    Var::OleStr(s) if s.len() == 1 => s[0] as i64,
                    Var::AnsiString(_) | Var::OleStr(_) => {
                        return Err(Error::bad_value());
                    }
                    v => v.to_u32(cp)?,
                },
            },
            Value::Any(a) if from == Pointer => return self.int(&a.value, a.base, to),
            _ => return Err(Error::bad_value()),
        };
        Ok(to.truncate(i))
    }

    /// `PSGetReal`.
    pub(crate) fn real(&self, v: &Value, from: BaseType) -> Result<f64> {
        Ok(match v {
            Value::Int(_) if matches!(from, BaseType::Char | BaseType::WideChar) => {
                return Err(Error::bad_value());
            }
            Value::Int(i) if from == BaseType::U64 => *i as u64 as f64,
            Value::Int(i) => *i as f64,
            Value::Real(r) => *r,
            Value::Currency(c) => *c as f64 / 10000.0,
            Value::Variant(v) => v.to_real(self.code_page.get())?,
            Value::Any(a) => return self.real(&a.value, a.base),
            _ => return Err(Error::bad_value()),
        })
    }

    /// `PSGetCurrency`.
    fn currency(&self, v: &Value, from: BaseType) -> Result<i64> {
        Ok(match v {
            Value::Currency(c) => *c,
            Value::Variant(v) => v.to_currency(self.code_page.get())?,
            Value::Any(a) => return self.currency(&a.value, a.base),
            _ => (self.real(v, from)? * 10000.0).round_ties_even() as i64,
        })
    }

    /// `PSGetAnsiString`.
    pub(crate) fn ansi(&self, v: &Value, from: BaseType) -> Result<Rc<Vec<u8>>> {
        use BaseType::*;
        let to_ansi = self.code_page.get().to_ansi;
        Ok(match v {
            Value::Ansi(s) => s.clone(),
            Value::Wide(s) => Rc::new(to_ansi(s)),
            Value::Int(c) if matches!(from, U8 | Char) => Rc::new(vec![*c as u8]),
            Value::Int(c) if from == WideChar => Rc::new(to_ansi(&[*c as u16])),
            Value::Variant(Var::AnsiString(s)) => s.clone(),
            Value::Variant(v) => Rc::new(to_ansi(&v.to_wide(self.code_page.get())?)),
            Value::Any(a) => return self.ansi(&a.value, a.base),
            _ => return Err(Error::bad_value()),
        })
    }

    /// `PSGetUnicodeString`.
    pub(crate) fn wide(&self, v: &Value, from: BaseType) -> Result<Rc<Vec<u16>>> {
        use BaseType::*;
        let to_wide = self.code_page.get().to_wide;
        Ok(match v {
            Value::Wide(s) => s.clone(),
            Value::Ansi(s) => Rc::new(to_wide(s)),
            Value::Int(c) if matches!(from, U8 | U16 | WideChar) => Rc::new(vec![*c as u16]),
            Value::Int(c) if from == Char => Rc::new(to_wide(&[*c as u8])),
            Value::Variant(v) => v.to_wide(self.code_page.get())?,
            Value::Any(a) => return self.wide(&a.value, a.base),
            _ => return Err(Error::bad_value()),
        })
    }

    /// `IntPIFVariantToVariant`.
    pub(crate) fn variant(&self, v: &Value, from: BaseType, ty: Option<TypeId>) -> Result<Var> {
        use BaseType::*;
        let ty = ty.map(|t| self.ty(t));
        let items = |items: &[Value], elem: Option<TypeId>| {
            let base = elem.map_or(Pointer, |e| self.base(e));
            let list: Result<Vec<_>> = items.iter().map(|v| self.variant(v, base, elem)).collect();
            VariantArray::new(0, list?)
                .map(Var::Array)
                .ok_or_else(Error::out_of_memory)
        };
        let elem = match ty {
            Some(Ty::Array(e) | Ty::StaticArray { elem: e, .. }) => Some(*e),
            _ => None,
        };
        Ok(match v {
            Value::Variant(v) => v.clone(),
            Value::Array(None) => items(&[], elem)?,
            Value::Array(Some(a)) => items(&a.borrow(), elem)?,
            Value::StaticArray(a) => items(a, elem)?,
            Value::Int(i) => match from {
                U8 if ty == Some(&Ty::Boolean) => Var::Boolean(*i != 0),
                U8 => Var::Byte(*i as u8),
                S8 => Var::ShortInt(*i as i8),
                U16 => Var::Word(*i as u16),
                S16 => Var::SmallInt(*i as i16),
                U32 => Var::LongWord(*i as u32),
                S64 => Var::Int64(*i),
                U64 => Var::UInt64(*i as u64),
                Char => Var::AnsiString(Rc::new(vec![*i as u8])),
                WideChar => Var::OleStr(Rc::new(vec![*i as u16])),
                _ => Var::Integer(*i as i32),
            },
            Value::Real(r) if from == Single => Var::Single(*r as f32),
            Value::Real(r) => Var::Double(*r),
            Value::Currency(c) => Var::Currency(*c),
            Value::Ansi(s) => Var::AnsiString(s.clone()),
            Value::Wide(s) if from == WideString => Var::OleStr(s.clone()),
            Value::Wide(s) => Var::UnicodeString(s.clone()),
            Value::Any(a) => return self.variant(&a.value, a.base, None),
            Value::Interface(i) if is_dispatch(ty) => Var::Dispatch(i.clone()),
            _ => return Err(Error::mismatch()),
        })
    }

    /// `SetVariantValue`: a value of one type as another one. Interfaces of
    /// objects need the host and are not done here.
    pub(crate) fn convert(&self, v: Value, from: TypeId, to: TypeId) -> Result<Value> {
        if from == to {
            return Ok(v);
        }
        self.convert_from(v, self.base(from), Some(from), to)
    }

    fn convert_from(
        &self,
        v: Value,
        from: BaseType,
        from_ty: Option<TypeId>,
        to: TypeId,
    ) -> Result<Value> {
        use BaseType::*;
        // An element of `array of const` counts as what is in it.
        if let Value::Any(a) = &v
            && self.base(to) != Pointer
        {
            return self.convert_from(a.value.clone(), a.base, None, to);
        }
        let native = if self.program.is_64bit {
            [S64, U64]
        } else {
            [S32, U32]
        };
        let base = self.base(to);
        Ok(match base {
            Pointer => match v {
                Value::Any(_) => v,
                value => Value::Any(Rc::new(AnyValue { base: from, value })),
            },
            U8 | S8 | U16 | S16 | U32 | S32 | S64 | U64 | Char | WideChar => {
                if let (Value::Object(o), true) = (&v, native.contains(&base)) {
                    return Ok(Value::Int(base.truncate(o.0 as i64)));
                }
                // The 32-bit integers do not take a string for a character.
                let via = if base == U32 { S64 } else { base };
                Value::Int(base.truncate(self.int(&v, from, via)?))
            }
            Single => Value::Real(self.real(&v, from)? as f32 as f64),
            Double | Extended => Value::Real(self.real(&v, from)?),
            Currency => Value::Currency(self.currency(&v, from)?),
            String | PChar => Value::Ansi(self.ansi(&v, from)?),
            WideString | UnicodeString => Value::Wide(self.wide(&v, from)?),
            Variant => Value::Variant(self.variant(&v, from, from_ty)?),
            ProcPtr => match v {
                Value::Proc(_) => v,
                Value::Int(0) if from == U32 => Value::Proc(ProcRef::Nil),
                Value::Int(p) if from == U32 && (p as usize) < self.program.procs.len() => {
                    Value::Proc(ProcRef::Script(p as u32))
                }
                _ => return Err(Error::bad_value()),
            },
            Class => match v {
                Value::Object(_) => v,
                Value::Int(i) if native.contains(&from) => {
                    let bits = if self.program.is_64bit {
                        i as u64
                    } else {
                        i as u32 as u64
                    };
                    Value::Object(ObjectRef(bits))
                }
                _ => return Err(Error::mismatch()),
            },
            Interface => match v {
                Value::Interface(_) => v,
                Value::Variant(v) if is_dispatch(Some(self.ty(to))) => match v {
                    Var::Empty => Value::Interface(None),
                    Var::Dispatch(i) | Var::Unknown(i) => Value::Interface(i),
                    _ => return Err(Error::exception("Invalid variant type conversion")),
                },
                _ => return Err(Error::mismatch()),
            },
            Array => self.to_array(v, from_ty, to)?,
            // Records, sets and static arrays only fit their own type.
            _ => return Err(Error::mismatch()),
        })
    }

    fn to_array(&self, v: Value, from: Option<TypeId>, to: TypeId) -> Result<Value> {
        let Ty::Array(elem) = *self.ty(to) else {
            return Err(Error::mismatch());
        };
        match v {
            Value::StaticArray(items) => match from.map(|f| self.ty(f)) {
                Some(Ty::StaticArray { elem: e, .. }) if *e == elem => {
                    Ok(Value::array(items.to_vec()))
                }
                _ => Err(Error::mismatch()),
            },
            Value::Variant(Var::Array(a)) => {
                let items: Result<Vec<_>> = a
                    .items
                    .iter()
                    .map(|v| {
                        let v = Value::Variant(v.clone());
                        match self.base(elem) {
                            BaseType::Variant => Ok(v),
                            _ => self.convert_from(v, BaseType::Variant, None, elem),
                        }
                    })
                    .collect();
                Ok(Value::array(items?))
            }
            Value::Array(_) => {
                use BaseType::*;
                let base = self.base(elem);
                let same = match from.map(|f| self.ty(f)) {
                    Some(Ty::Array(e)) => {
                        self.base(*e) == base && !matches!(base, Record | Set | StaticArray | Array)
                    }
                    _ => false,
                };
                if same { Ok(v) } else { Err(Error::mismatch()) }
            }
            _ => Err(Error::mismatch()),
        }
    }

    /// Makes a value from the host fit its type, whatever kind it is.
    pub(crate) fn fit(&self, v: Value, to: TypeId) -> Result<Value> {
        use BaseType::*;
        let base = self.base(to);
        match (&v, self.ty(to)) {
            (Value::Int(i), _) if base.is_int() || matches!(base, Char | WideChar) => {
                return Ok(Value::Int(base.truncate(*i)));
            }
            (Value::Int(i), Ty::Variant) if i32::try_from(*i).is_err() => {
                return Ok(Value::Variant(Var::Int64(*i)));
            }
            (Value::Record(items), Ty::Record(fields)) if items.len() == fields.len() => {
                let items = items
                    .iter()
                    .zip(fields)
                    .map(|(v, &t)| self.fit(v.clone(), t));
                return Ok(Value::record(items.collect::<Result<_>>()?));
            }
            (Value::StaticArray(items), Ty::StaticArray { elem, len, .. })
                if items.len() == *len as usize =>
            {
                let items = items.iter().map(|v| self.fit(v.clone(), *elem));
                return Ok(Value::StaticArray(Rc::new(items.collect::<Result<_>>()?)));
            }
            (Value::Array(None), Ty::Array(_)) => return Ok(v),
            (Value::Array(Some(items)), Ty::Array(elem)) => {
                let len = items.borrow().len();
                for i in 0..len {
                    let old = std::mem::take(&mut items.borrow_mut()[i]);
                    let new = self.fit(old, *elem)?;
                    items.borrow_mut()[i] = new;
                }
                return Ok(v);
            }
            (Value::Set(s), Ty::Set { bits }) if s.len() == bits.div_ceil(8) as usize => {
                return Ok(v);
            }
            _ => {}
        }
        let from = match &v {
            Value::Int(_) => S32,
            Value::Real(_) => Double,
            Value::Currency(_) => Currency,
            Value::Ansi(_) => String,
            Value::Wide(_) => UnicodeString,
            Value::Variant(_) => Variant,
            Value::Proc(_) => ProcPtr,
            Value::Object(_) => Class,
            Value::Interface(_) => Interface,
            _ => Pointer,
        };
        self.convert_from(v, from, None, to)
    }

    // Operators

    /// `DoCalc`.
    pub(crate) fn calc(
        &self,
        op: BinOp,
        a: Value,
        ta: TypeId,
        b: Value,
        tb: TypeId,
    ) -> Result<Value> {
        use BaseType::*;
        let (left, right) = (self.base(ta), self.base(tb));
        let (b, right) = match b {
            Value::Any(b) => (b.value.clone(), b.base),
            b => (b, right),
        };
        if let (Value::Variant(a), Value::Variant(b)) = (&a, &b)
            && left == Variant
        {
            return Ok(Value::Variant(a.calc(op, b, self.code_page.get())?));
        }
        match a {
            Value::Variant(a) => {
                let b = self.variant(&b, right, (right == self.base(tb)).then_some(tb))?;
                Ok(Value::Variant(a.calc(op, &b, self.code_page.get())?))
            }
            Value::Int(x) => self.int_calc(op, x, left, &b, right),
            Value::Real(x) => {
                let y = self.real(&b, right)?;
                let v = real_calc(op, x, y)?;
                Ok(Value::Real(if left == Single {
                    real(v as f32 as f64)?
                } else {
                    v
                }))
            }
            Value::Currency(x) => {
                if let (Value::Currency(y), BinOp::Add | BinOp::Sub) = (&b, op) {
                    let v = if op == BinOp::Add {
                        x.wrapping_add(*y)
                    } else {
                        x.wrapping_sub(*y)
                    };
                    return Ok(Value::Currency(v));
                }
                let v = real_calc(op, x as f64 / 10000.0, self.real(&b, right)?)?;
                Ok(Value::Currency((v * 10000.0).round_ties_even() as i64))
            }
            Value::Ansi(mut s) if op == BinOp::Add => {
                append(&mut s, &self.ansi(&b, right)?)?;
                Ok(Value::Ansi(s))
            }
            Value::Wide(mut s) if op == BinOp::Add => {
                append(&mut s, &self.wide(&b, right)?)?;
                Ok(Value::Wide(s))
            }
            Value::Set(mut x) => {
                let Value::Set(y) = b else {
                    return Err(Error::mismatch());
                };
                if ta != tb || x.len() != y.len() {
                    return Err(Error::mismatch());
                }
                for (x, y) in Rc::make_mut(&mut x).iter_mut().zip(y.iter()) {
                    match op {
                        BinOp::Add => *x |= y,
                        BinOp::Sub => *x &= !y,
                        BinOp::Mul => *x &= y,
                        _ => return Err(Error::mismatch()),
                    }
                }
                Ok(Value::Set(x))
            }
            _ => Err(Error::mismatch()),
        }
    }

    fn int_calc(
        &self,
        op: BinOp,
        x: i64,
        left: BaseType,
        b: &Value,
        right: BaseType,
    ) -> Result<Value> {
        use BaseType::*;
        use BinOp::*;
        let wide = matches!(left, S64 | U64);
        if matches!(left, Char | WideChar) && !matches!(op, Add | Sub) {
            return Err(Error::mismatch());
        }
        let arithmetic = matches!(op, Add | Sub | Mul | Div | Mod);
        if let (Value::Variant(b), S32 | U32, true) = (b, left, arithmetic) {
            // The integer becomes a Variant, and the result an integer again.
            let a = self.variant(&Value::Int(x), left, None)?;
            let v = Value::Variant(a.calc(op, b, self.code_page.get())?);
            let via = if left == U32 { S64 } else { S32 };
            return Ok(Value::Int(left.truncate(self.int(&v, Variant, via)?)));
        }
        // Integers of 32 bits calculate with 64 if the right side has them.
        let big = matches!(left, S32 | U32) && matches!(right, S64 | U64) && arithmetic;
        let as_type = match left {
            S64 | U64 => left,
            _ if big => right,
            S8 | S16 | S32 => S32,
            _ => U32,
        };
        let y = self.int(b, right, as_type)?;
        if matches!(op, Div | Mod) {
            if y == 0 {
                return Err(divide_by_zero());
            }
            let unsigned = matches!(as_type, U32 | U64);
            let v = if unsigned {
                let (x, y) = (as_type.truncate(x) as u64, y as u64);
                (if op == Div { x / y } else { x % y }) as i64
            } else {
                let min = if as_type == S64 {
                    i64::MIN
                } else {
                    i32::MIN as i64
                };
                if y == -1 && x == min {
                    return Err(Error::exception("Integer overflow"));
                }
                if op == Div { x / y } else { x % y }
            };
            return Ok(Value::Int(left.truncate(v)));
        }
        let v = match op {
            Add => x.wrapping_add(y),
            Sub => x.wrapping_sub(y),
            Mul => x.wrapping_mul(y),
            // The processor takes the lower bits of the count, and small integers
            // are 32 bits wide while they are shifted.
            Shl if wide => x << (y & 63),
            Shl => ((x as u32) << (y & 31)) as i64,
            Shr if wide => (x as u64 >> (y & 63)) as i64,
            Shr => (x as u32 >> (y & 31)) as i64,
            And => x & y,
            Or => x | y,
            _ => x ^ y,
        };
        Ok(Value::Int(left.truncate(v)))
    }

    /// `DoMinus`.
    pub(crate) fn neg(&self, v: Value, ty: TypeId) -> Result<Value> {
        Ok(match v {
            Value::Int(i) if self.base(ty).is_int() => {
                Value::Int(self.base(ty).truncate(i.wrapping_neg()))
            }
            Value::Real(r) => Value::Real(-r),
            Value::Currency(c) => Value::Currency(c.wrapping_neg()),
            Value::Variant(v) => {
                Value::Variant(v.neg(self.code_page.get()).map_err(|_| Error::mismatch())?)
            }
            _ => return Err(Error::mismatch()),
        })
    }

    /// `DoIntegerNot`.
    pub(crate) fn int_not(&self, v: Value, ty: TypeId) -> Result<Value> {
        Ok(match v {
            Value::Int(i) if self.base(ty).is_int() => Value::Int(self.base(ty).truncate(!i)),
            Value::Variant(v) => {
                Value::Variant(v.not(self.code_page.get()).map_err(|_| Error::mismatch())?)
            }
            _ => return Err(Error::mismatch()),
        })
    }

    /// `DoBooleanNot`.
    pub(crate) fn bool_not(&self, v: Value) -> Result<Value> {
        Ok(match v {
            Value::Int(i) => Value::Int((i == 0) as i64),
            Value::Variant(v) => {
                let zero = v.compare(CmpOp::Eq, &Var::Integer(0), self.code_page.get());
                Value::Variant(Var::Boolean(zero.map_err(|_| Error::mismatch())?))
            }
            _ => return Err(Error::mismatch()),
        })
    }

    /// `DoBooleanCalc`.
    pub(crate) fn compare(
        &self,
        op: CmpOp,
        a: Value,
        ta: TypeId,
        b: Value,
        tb: TypeId,
    ) -> Result<bool> {
        use BaseType::*;
        let left = self.base(ta);
        if op == CmpOp::In {
            return self.is_in(a, ta, b, tb);
        }
        if let (Value::Any(b), S32) = (&b, left) {
            return self.compare_int(op, &a, left, &b.value, b.base);
        }
        let right = self.base(tb);
        let equality = matches!(op, CmpOp::Eq | CmpOp::Ne);
        let same = |same: bool| {
            if equality {
                Ok(same == (op == CmpOp::Eq))
            } else {
                Err(Error::mismatch())
            }
        };
        match (&a, &b) {
            (Value::Object(x), Value::Object(y)) => same(x == y),
            (Value::Interface(x), Value::Interface(y)) => same(x == y),
            (Value::Proc(x), Value::Proc(y)) => same(x == y),
            (Value::Variant(x), _) => {
                let y = self.variant(&b, right, Some(tb))?;
                x.compare(op, &y, self.code_page.get())
            }
            (Value::Int(_), _) => self.compare_int(op, &a, left, &b, right),
            (Value::Real(x), _) => Ok(ordered(op, x.partial_cmp(&self.real(&b, right)?))),
            (Value::Currency(x), _) => Ok(ordered(op, Some(x.cmp(&self.currency(&b, right)?)))),
            (Value::Ansi(x), _) => Ok(ordered(op, Some(x.cmp(&self.ansi(&b, right)?)))),
            (Value::Wide(x), _) => Ok(ordered(op, Some(x.cmp(&self.wide(&b, right)?)))),
            (Value::Set(x), Value::Set(y)) if ta == tb => {
                let within = |x: &[u8], y: &[u8]| x.iter().zip(y).all(|(x, y)| x & !y == 0);
                match op {
                    CmpOp::Ge => Ok(within(y, x)),
                    CmpOp::Le => Ok(within(x, y)),
                    _ => same(x == y),
                }
            }
            (Value::Record(_), Value::Record(_)) if ta == tb && equality => same(equal(&a, &b)),
            _ => Err(Error::mismatch()),
        }
    }

    fn compare_int(
        &self,
        op: CmpOp,
        a: &Value,
        left: BaseType,
        b: &Value,
        right: BaseType,
    ) -> Result<bool> {
        use BaseType::*;
        let Value::Int(x) = *a else {
            return Err(Error::mismatch());
        };
        let order = match left {
            U8 | Char if left == Char || matches!(right, String | PChar) => {
                [x as u8][..].cmp(&self.ansi(b, right)?)
            }
            WideChar => [x as u16][..].cmp(&self.wide(b, right)?),
            U64 => (x as u64).cmp(&(self.int(b, right, U64)? as u64)),
            S64 => x.cmp(&self.int(b, right, S64)?),
            S32 => match b {
                Value::Real(_) | Value::Currency(_) => {
                    let order = (x as f64).partial_cmp(&self.real(b, right)?);
                    return Ok(ordered(op, order));
                }
                Value::Variant(b) => {
                    return Var::Integer(x as i32).compare(op, b, self.code_page.get());
                }
                _ if matches!(right, S64 | U64) => x.cmp(&self.int(b, right, S64)?),
                _ => x.cmp(&self.int(b, right, S32)?),
            },
            S8 | S16 => x.cmp(&self.int(b, right, S32)?),
            _ => x.cmp(&self.int(b, right, U32)?),
        };
        Ok(ordered(op, Some(order)))
    }

    fn is_in(&self, a: Value, ta: TypeId, b: Value, tb: TypeId) -> Result<bool> {
        let left = self.base(ta);
        match (b, self.ty(tb)) {
            (Value::Set(set), Ty::Set { bits }) => {
                let member = self.int(&a, left, BaseType::U32)?;
                if member >= *bits as i64 {
                    // The compiler allows a WideChar with a set of AnsiChar.
                    if left == BaseType::WideChar {
                        return Ok(false);
                    }
                    return Err(Error::new(ErrorCode::OutOfRecordRange, ""));
                }
                let byte = set.get(member as usize / 8).copied().unwrap_or(0);
                Ok(byte & 1 << (member & 7) != 0)
            }
            (Value::Array(items), Ty::Array(elem)) if self.base(*elem) == BaseType::Variant => {
                let a = self.variant(&a, left, Some(ta))?;
                let Some(items) = items else { return Ok(false) };
                for item in items.borrow().iter() {
                    if let Value::Variant(v) = item
                        && v.compare(CmpOp::Eq, &a, self.code_page.get())?
                    {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            _ => Err(Error::mismatch()),
        }
    }
}

fn is_dispatch(ty: Option<&Ty>) -> bool {
    matches!(ty, Some(Ty::Interface { name, .. }) if name.eq_ignore_ascii_case("IDispatch"))
}

fn real_calc(op: BinOp, x: f64, y: f64) -> Result<f64> {
    real(match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div if y == 0.0 && x != 0.0 => {
            let text = "Floating point division by zero";
            return Err(Error::new(ErrorCode::DivideByZero, text));
        }
        BinOp::Div => x / y,
        _ => return Err(Error::mismatch()),
    })
}

/// Whether two records are the same.
fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) | (Value::Currency(x), Value::Currency(y)) => x == y,
        (Value::Real(x), Value::Real(y)) => x.to_bits() == y.to_bits(),
        (Value::Ansi(x), Value::Ansi(y)) | (Value::Set(x), Value::Set(y)) => x == y,
        (Value::Wide(x), Value::Wide(y)) => x == y,
        (Value::Record(x), Value::Record(y)) | (Value::StaticArray(x), Value::StaticArray(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(x, y)| equal(x, y))
        }
        (Value::Array(None), Value::Array(None)) => true,
        (Value::Array(Some(x)), Value::Array(Some(y))) => Rc::ptr_eq(x, y),
        (Value::Proc(x), Value::Proc(y)) => x == y,
        (Value::Object(x), Value::Object(y)) => x == y,
        (Value::Interface(x), Value::Interface(y)) => x == y,
        (Value::Variant(x), Value::Variant(y)) => {
            x.var_type() == y.var_type() && x.compare(CmpOp::Eq, y, CodePage::default()) == Ok(true)
        }
        _ => false,
    }
}
