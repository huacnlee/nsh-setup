// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! The functions of the language itself, after `DefProc` and the functions around it in
//! `uPSRuntime.pas`.

use std::rc::Rc;

use super::{
    Vm,
    error::{Error, ErrorCode, code_from, error_text},
    host::Host,
    number,
    ops::{self, Runtime, real, repeated},
    value::{Place, Value, Variant},
};
use crate::{
    base::BaseType,
    builtins::Builtin,
    bytecode::{Type, TypeId},
    text::narrow,
};

type Result<T> = std::result::Result<T, Error>;

/// Which kind of string a function works with.
enum Text {
    Ansi(Rc<Vec<u8>>),
    Wide(Rc<Vec<u16>>),
}

/// The part of a string which `Copy` and `Delete` mean, for an index from 1.
fn range(len: usize, from: i64, count: i64) -> std::ops::Range<usize> {
    // `Copy` counts from the first character if the index is below 1.
    let start = (from.max(1) - 1).min(len as i64);
    let end = start.saturating_add(count.max(0)).min(len as i64);
    start as usize..end as usize
}

/// `Pos`: the index from 1, or 0.
fn find<T: PartialEq>(part: &[T], s: &[T]) -> i64 {
    if part.is_empty() {
        return 0;
    }
    s.windows(part.len())
        .position(|w| w == part)
        .map_or(0, |i| i as i64 + 1)
}

fn trim<T: Copy + PartialOrd>(s: &[T], space: T) -> &[T] {
    let start = s.iter().position(|c| *c > space).unwrap_or(s.len());
    let end = s.iter().rposition(|c| *c > space).map_or(start, |i| i + 1);
    &s[start..end]
}

/// The upper or lower case of each unit which has one of the same length.
fn change_case(s: &[u16], upper: bool) -> Vec<u16> {
    let mut out = String::with_capacity(s.len());
    let mut units = Vec::with_capacity(s.len());
    for c in char::decode_utf16(s.iter().copied()) {
        match c {
            Ok(c) => {
                out.clear();
                if upper {
                    out.extend(c.to_uppercase())
                } else {
                    out.extend(c.to_lowercase())
                }
                let single = out.chars().count() == 1 && c != 'ß';
                let c = out.chars().next().filter(|_| single).unwrap_or(c);
                units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            }
            Err(e) => units.push(e.unpaired_surrogate()),
        }
    }
    units
}

/// The size of a value in the memory of the original (`RealSize`).
fn size_of(rt: &Runtime, ty: TypeId) -> i64 {
    let pointer = if rt.program.is_64bit { 8 } else { 4 };
    match rt.ty(ty) {
        Type::U8 | Type::S8 | Type::Boolean | Type::AnsiChar => 1,
        Type::U16 | Type::S16 | Type::WideChar => 2,
        Type::U32 | Type::S32 | Type::Single => 4,
        Type::S64 | Type::U64 | Type::Double | Type::Currency => 8,
        Type::Extended => {
            if rt.program.is_64bit {
                8
            } else {
                10
            }
        }
        Type::AnsiString
        | Type::PChar
        | Type::WideString
        | Type::UnicodeString
        | Type::Array(_)
        | Type::Class(_)
        | Type::Interface { .. } => pointer,
        Type::Variant => 8 + 2 * pointer,
        Type::ProcPtr | Type::Any => 3 * pointer,
        Type::Record(fields) => fields.iter().map(|&f| size_of(rt, f)).sum(),
        Type::StaticArray { elem, len, .. } => size_of(rt, *elem).saturating_mul(*len as i64),
        Type::Set { bits } => bits.div_ceil(8) as i64,
    }
}

fn could_not_call() -> Error {
    Error::new(ErrorCode::CouldNotCallProc, "")
}

fn out_of_string() -> Error {
    Error::custom("Out of string range")
}

/// The arguments with their types.
struct Args<'a> {
    rt: &'a Runtime,
    values: Vec<Value>,
    types: &'a [TypeId],
}

impl Args<'_> {
    fn base(&self, i: usize) -> BaseType {
        self.rt.base(self.types[i])
    }

    /// The value itself. An element of `array of const` is not possible here.
    fn value(&self, i: usize) -> &Value {
        &self.values[i]
    }

    fn int(&self, i: usize) -> Result<i64> {
        match &self.values[i] {
            Value::Int(v) => Ok(*v),
            _ => Err(Error::mismatch()),
        }
    }

    fn real(&self, i: usize) -> Result<f64> {
        self.rt.real(&self.values[i], self.base(i))
    }

    fn ansi(&self, i: usize) -> Result<Rc<Vec<u8>>> {
        self.rt.ansi(&self.values[i], self.base(i))
    }

    fn wide(&self, i: usize) -> Result<Rc<Vec<u16>>> {
        self.rt.wide(&self.values[i], self.base(i))
    }

    fn string(&self, i: usize) -> Result<String> {
        Ok(narrow(&self.wide(i)?))
    }

    fn variant(&self, i: usize) -> Result<&Variant> {
        match &self.values[i] {
            Value::Variant(v) => Ok(v),
            _ => Err(Error::mismatch()),
        }
    }

    fn place(&self, i: usize) -> Result<Place> {
        match &self.values[i] {
            Value::Ref(p) => Ok((**p).clone()),
            _ => Err(could_not_call()),
        }
    }

    /// `IsUnicodeStringArgument`, or a WideString: a Variant counts as Unicode
    /// unless it holds an AnsiString.
    fn is_wide(&self, i: usize) -> bool {
        match self.base(i) {
            BaseType::UnicodeString | BaseType::WideString => true,
            BaseType::Variant => !matches!(&self.values[i], Value::Variant(Variant::AnsiString(_))),
            _ => false,
        }
    }

    fn text(&self, i: usize) -> Result<Text> {
        Ok(if self.is_wide(i) {
            Text::Wide(self.wide(i)?)
        } else {
            Text::Ansi(self.ansi(i)?)
        })
    }

    /// Calls the function for the kind of the first argument.
    fn map_text(
        &self,
        ansi: impl FnOnce(&[u8]) -> Result<Vec<u8>>,
        wide: impl FnOnce(&[u16]) -> Result<Vec<u16>>,
    ) -> Result<Value> {
        Ok(match self.text(0)? {
            Text::Ansi(s) => Value::Ansi(Rc::new(ansi(&s)?)),
            Text::Wide(s) => Value::Wide(Rc::new(wide(&s)?)),
        })
    }

    fn invalid_number(&self, kind: &str) -> Error {
        let text = self.string(0).unwrap_or_default();
        Error::exception(format!("'{text}' is not a valid {kind} value"))
    }
}

fn pad<T: Copy>(s: &[T], len: i64, fill: T, left: bool) -> Result<Vec<T>> {
    let count = usize::try_from(len).unwrap_or(0).saturating_sub(s.len());
    let mut out = repeated(fill, count)?;
    if left {
        out.extend_from_slice(s);
    } else {
        out.splice(0..0, s.iter().copied());
    }
    Ok(out)
}

/// Changes one unit of a string.
fn set_unit<T: Clone>(s: &mut Rc<Vec<T>>, index: i64, c: T) -> Result<()> {
    let i = usize::try_from(index - 1).map_err(|_| out_of_string())?;
    if i >= s.len() {
        return Err(out_of_string());
    }
    Rc::make_mut(s)[i] = c;
    Ok(())
}

fn unit<T: Copy>(s: &[T], index: i64) -> Result<T> {
    let i = usize::try_from(index - 1).map_err(|_| out_of_string())?;
    s.get(i).copied().ok_or_else(out_of_string)
}

/// The index of an element of an array in a Variant.
fn variant_index(v: &Variant, index: i64) -> Result<usize> {
    let Variant::Array(a) = v else {
        return Err(Error::exception("Variant is not an array"));
    };
    let i = usize::try_from(index - a.low as i64)
        .ok()
        .filter(|&i| i < a.items.len());
    i.ok_or_else(|| Error::exception("Variant or safe array index out of bounds"))
}

impl Vm {
    /// Calls a function of the language. A result of `None` stands for the
    /// default value of its type.
    pub(super) fn builtin(
        &mut self,
        rt: &Rc<Runtime>,
        host: &mut dyn Host,
        builtin: Builtin,
        values: Vec<Value>,
        types: &[TypeId],
    ) -> Result<Value> {
        use Builtin::*;
        let a = Args { rt, values, types };
        Ok(match builtin {
            Assigned => {
                let is = match a.value(0) {
                    Value::Int(v) => *v != 0,
                    Value::Ansi(s) => !s.is_empty(),
                    Value::Wide(s) => !s.is_empty(),
                    Value::Array(v) => v.is_some(),
                    Value::Object(o) => !o.is_nil(),
                    Value::Interface(i) => i.is_some(),
                    Value::Proc(p) => *p != super::ProcRef::Nil,
                    _ => return Err(could_not_call()),
                };
                is.into()
            }
            // The original asks events which Inno Setup does not set.
            NotificationVariantSet | NotificationVariantGet => return Err(could_not_call()),

            IntToStr | Int64ToStr => Value::string(&a.int(0)?.to_string()),
            UIntToStr | UInt64ToStr => Value::string(&(a.int(0)? as u64).to_string()),
            StrToInt => match number::to_i32(&a.string(0)?) {
                Some(v) => v.into(),
                None => return Err(a.invalid_number("integer")),
            },
            StrToIntDef => number::to_i32(&a.string(0)?).unwrap_or(a.int(1)?).into(),
            StrToInt64 => match number::to_i64(&a.string(0)?) {
                Some(v) => v.into(),
                None => return Err(a.invalid_number("integer")),
            },
            StrToInt64Def => number::to_i64(&a.string(0)?).unwrap_or(a.int(1)?).into(),
            StrToUInt64 => match number::to_u64(&a.string(0)?) {
                Some(v) => v.into(),
                None => return Err(a.invalid_number("integer")),
            },
            StrToUInt64Def => number::to_u64(&a.string(0)?)
                .map_or(a.int(1)?, |v| v as i64)
                .into(),
            StrToFloat => match number::to_real(&a.string(0)?) {
                Some(v) => v.into(),
                None => return Err(a.invalid_number("floating point")),
            },
            FloatToStr => Value::string(&number::from_real(a.real(0)?)),

            Copy => {
                let (from, count) = (a.int(1)?, a.int(2)?);
                a.map_text(
                    |s| Ok(s[range(s.len(), from, count)].to_vec()),
                    |s| Ok(s[range(s.len(), from, count)].to_vec()),
                )?
            }
            Pos => {
                let wide = a.is_wide(0) || a.is_wide(1) || a.base(1) == BaseType::WideChar;
                if wide {
                    find(&a.wide(0)?, &a.wide(1)?).into()
                } else {
                    find(&a.ansi(0)?, &a.ansi(1)?).into()
                }
            }
            Delete => {
                let (from, count) = (a.int(1)?, a.int(2)?);
                if from >= 1 {
                    self.with_mut(&a.place(0)?, |s| {
                        match s {
                            Value::Ansi(s) => {
                                let r = range(s.len(), from, count);
                                Rc::make_mut(s).drain(r);
                            }
                            Value::Wide(s) => {
                                let r = range(s.len(), from, count);
                                Rc::make_mut(s).drain(r);
                            }
                            _ => return Err(could_not_call()),
                        }
                        Ok(())
                    })?;
                }
                Value::None
            }
            Insert => {
                let at = |len: usize, i: i64| (i.max(1) - 1).min(len as i64) as usize;
                let index = a.int(2)?;
                let place = a.place(1)?;
                let is_wide = self.with(&place, |v| Ok(matches!(v, Value::Wide(_))))?;
                let text = match is_wide {
                    true => Text::Wide(a.wide(0)?),
                    false => Text::Ansi(a.ansi(0)?),
                };
                self.with_mut(&place, |s| {
                    match (s, text) {
                        (Value::Ansi(s), Text::Ansi(t)) => {
                            let i = at(s.len(), index);
                            Rc::make_mut(s).splice(i..i, t.iter().copied());
                        }
                        (Value::Wide(s), Text::Wide(t)) => {
                            let i = at(s.len(), index);
                            Rc::make_mut(s).splice(i..i, t.iter().copied());
                        }
                        _ => return Err(could_not_call()),
                    }
                    Ok(())
                })?;
                Value::None
            }
            StrGet | WStrGet => {
                let index = a.int(1)?;
                let get = |s: &Value| match s {
                    Value::Ansi(s) => Ok(unit(s, index)?.into()),
                    Value::Wide(s) => Ok(unit(s, index)?.into()),
                    _ => Err(could_not_call()),
                };
                match a.value(0) {
                    Value::Ref(p) => self.with(p, get)?,
                    // The string is the result of a function.
                    s => get(s)?,
                }
            }
            StrSet | WStrSet => {
                let index = a.int(1)?;
                let place = a.place(2)?;
                let is_wide = self.with(&place, |v| Ok(matches!(v, Value::Wide(_))))?;
                let (c, base) = (a.value(0), a.base(0));
                let unit = match c {
                    Value::Int(c) if !is_wide && base == BaseType::WideChar => {
                        (rt.code_page.get().to_ansi)(&[*c as u16])
                            .first()
                            .map_or(0, |b| *b as i64)
                    }
                    Value::Int(c) if is_wide && base == BaseType::Char => {
                        (rt.code_page.get().to_wide)(&[*c as u8])
                            .first()
                            .map_or(0, |b| *b as i64)
                    }
                    Value::Int(c) => *c,
                    // A string of one character stands for the character.
                    _ if is_wide => match a.wide(0)?[..] {
                        [c] => c as i64,
                        _ => return Err(Error::bad_value()),
                    },
                    _ => match a.ansi(0)?[..] {
                        [c] => c as i64,
                        _ => return Err(Error::bad_value()),
                    },
                };
                self.with_mut(&place, |s| match s {
                    Value::Ansi(s) => set_unit(s, index, unit as u8),
                    Value::Wide(s) => set_unit(s, index, unit as u16),
                    _ => Err(could_not_call()),
                })?;
                Value::None
            }
            AnsiUpperCase => Value::Wide(Rc::new(change_case(&a.wide(0)?, true))),
            AnsiLowerCase => Value::Wide(Rc::new(change_case(&a.wide(0)?, false))),
            // These two change only the letters from A to Z.
            UpperCase | LowerCase => {
                let upper = builtin == UpperCase;
                let change = move |c: u8| {
                    if upper {
                        c.to_ascii_uppercase()
                    } else {
                        c.to_ascii_lowercase()
                    }
                };
                a.map_text(
                    |s| Ok(s.iter().map(|&c| change(c)).collect()),
                    |s| {
                        let change = |c: u16| match u8::try_from(c) {
                            Ok(c) => change(c) as u16,
                            Err(_) => c,
                        };
                        Ok(s.iter().map(|&c| change(c)).collect())
                    },
                )?
            }
            Trim => a.map_text(
                |s| Ok(trim(s, b' ').to_vec()),
                |s| Ok(trim(s, b' ' as u16).to_vec()),
            )?,
            PadL => {
                let len = a.int(1)?;
                a.map_text(|s| pad(s, len, b' ', true), |s| pad(s, len, 32, true))?
            }
            PadR => {
                let len = a.int(1)?;
                a.map_text(|s| pad(s, len, b' ', false), |s| pad(s, len, 32, false))?
            }
            PadZ => {
                let len = a.int(1)?;
                a.map_text(|s| pad(s, len, b'0', true), |s| pad(s, len, 48, true))?
            }
            Replicate | StringOfChar => {
                let c = a.wide(0)?.first().copied().unwrap_or(0);
                let count = usize::try_from(a.int(1)?).unwrap_or(0);
                Value::Wide(Rc::new(repeated(c, count)?))
            }

            GetArrayLength => {
                let len = match a.value(0) {
                    Value::Ref(p) => self.with(p, |v| Ok(array_len(v)))?,
                    v => array_len(v),
                };
                len.ok_or_else(could_not_call)?.into()
            }
            Length => match a.value(0) {
                Value::Ansi(s) => (s.len() as i64).into(),
                Value::Wide(s) => (s.len() as i64).into(),
                Value::Int(_) if matches!(a.base(0), BaseType::Char | BaseType::WideChar) => {
                    1i64.into()
                }
                Value::Variant(_) => (a.wide(0)?.len() as i64).into(),
                v => array_len(v).ok_or_else(Error::mismatch)?.into(),
            },
            SetArrayLength | SetLength => {
                self.set_length(&a, builtin == SetArrayLength)?;
                Value::None
            }
            Low => match (rt.ty(a.types[0]), a.base(0)) {
                (Type::StaticArray { start, .. }, _) => (*start).into(),
                (Type::Array(_), _) => 0i64.into(),
                (_, BaseType::String | BaseType::WideString | BaseType::UnicodeString) => {
                    1i64.into()
                }
                (_, b) => limits(b).ok_or_else(could_not_call)?.0.into(),
            },
            High => match (rt.ty(a.types[0]), a.value(0)) {
                (Type::StaticArray { start, len, .. }, _) => {
                    (*start as i64 + *len as i64 - 1).into()
                }
                (_, Value::Ansi(s)) if a.base(0) == BaseType::String => (s.len() as i64).into(),
                (_, Value::Wide(s)) => (s.len() as i64).into(),
                (_, v @ Value::Array(_)) => (array_len(v).unwrap_or(0) - 1).into(),
                _ => limits(a.base(0)).ok_or_else(could_not_call)?.1.into(),
            },
            Inc | Dec => {
                let base = a.base(0);
                let n = if builtin == Inc { 1 } else { -1 };
                self.with_mut(&a.place(0)?, |v| match v {
                    Value::Int(v) if base.is_int() => {
                        *v = base.truncate(v.wrapping_add(n));
                        Ok(())
                    }
                    _ => Err(could_not_call()),
                })?;
                Value::None
            }
            Include | Exclude => {
                let member = a.int(1)?;
                if a.base(1) != BaseType::U8 {
                    return Err(could_not_call());
                }
                self.with_mut(&a.place(0)?, |v| {
                    let Value::Set(set) = v else {
                        return Err(could_not_call());
                    };
                    // The original writes past the end of a small set.
                    let byte = Rc::make_mut(set).get_mut(member as usize / 8);
                    let byte = byte.ok_or_else(|| Error::new(ErrorCode::OutOfRecordRange, ""))?;
                    if builtin == Include {
                        *byte |= 1 << (member & 7);
                    } else {
                        *byte &= !(1 << (member & 7));
                    }
                    Ok(())
                })?;
                Value::None
            }
            SizeOf => size_of(rt, a.types[0]).into(),

            Sin => real(a.real(0)?.sin())?.into(),
            Cos => real(a.real(0)?.cos())?.into(),
            Sqrt => real(a.real(0)?.sqrt())?.into(),
            Round => whole(a.real(0)?.round_ties_even())?.into(),
            Trunc => whole(a.real(0)?.trunc())?.into(),
            Int => a.real(0)?.trunc().into(),
            Pi => std::f64::consts::PI.into(),
            Abs => a.real(0)?.abs().into(),

            Unassigned => Variant::Empty.into(),
            Null => Variant::Null.into(),
            VarIsEmpty => matches!(a.variant(0)?, Variant::Empty).into(),
            VarIsClear => matches!(
                a.variant(0)?,
                Variant::Empty | Variant::Dispatch(None) | Variant::Unknown(None)
            )
            .into(),
            VarIsNull => matches!(a.variant(0)?, Variant::Null).into(),
            VarType => a.variant(0)?.var_type().into(),
            VarArrayGet => {
                let index = a.int(1)?;
                self.with(&a.place(0)?, |v| {
                    let Value::Variant(v) = v else {
                        return Err(could_not_call());
                    };
                    let i = variant_index(v, index)?;
                    let Variant::Array(items) = v else {
                        return Err(could_not_call());
                    };
                    Ok(Value::Variant(items.items[i].clone()))
                })?
            }
            VarArraySet => {
                let index = a.int(1)?;
                let value = a.variant(0)?.clone();
                self.with_mut(&a.place(2)?, |v| {
                    let Value::Variant(v) = v else {
                        return Err(could_not_call());
                    };
                    let i = variant_index(v, index)?;
                    let Variant::Array(items) = v else {
                        return Err(could_not_call());
                    };
                    if items.set(i, value) {
                        Ok(())
                    } else {
                        Err(Error::out_of_memory())
                    }
                })?;
                Value::None
            }

            RaiseLastException => {
                self.raise_last()?;
                Value::None
            }
            RaiseException => {
                return match code_from(a.int(0)?) {
                    // No error does nothing.
                    Some(ErrorCode::NoError) => Ok(Value::None),
                    Some(code) => Err(Error::new(code, a.string(1)?)),
                    None => Err(Error::custom("Unknown error")),
                };
            }
            ExceptionType => self.last_error().map_or(0, |e| e.code as i64).into(),
            ExceptionParam => Value::string(self.last_error().map_or("", |e| e.param.as_str())),
            ExceptionProc => {
                let place = self.last_error().and_then(|e| e.location);
                place.map_or(0, |l| l.proc).into()
            }
            ExceptionPos => {
                let place = self.last_error().and_then(|e| e.location);
                place.map_or(0, |l| l.op).into()
            }
            ExceptionToString => {
                let text = a.string(1)?;
                let code = code_from(a.int(0)?);
                Value::string(&code.map_or("Unknown error".into(), |c| error_text(c, &text)))
            }
            IdispatchInvoke => {
                let Value::Interface(Some(object)) = a.value(0) else {
                    return Err(Error::custom("Variant is null, cannot invoke"));
                };
                let put = a.int(1)? != 0;
                let name = a.string(2)?;
                let args = a.value(3).items().unwrap_or_default();
                let args: Option<Vec<_>> = args
                    .into_iter()
                    .map(|v| match v {
                        Value::Variant(v) => Some(v),
                        _ => None,
                    })
                    .collect();
                let args = args.ok_or_else(Error::mismatch)?;
                host.invoke(self, object, &name, put, args)?.into()
            }
            UnloadDll => {
                host.unload_dll(&a.string(0)?)?;
                Value::None
            }
            DllGetLastError => host.dll_last_error().into(),
        })
    }

    /// `PSDynArraySetLength`: a variable which shares its elements gets its own.
    fn set_length(&mut self, a: &Args<'_>, only_array: bool) -> Result<()> {
        let place = a.place(0)?;
        let len = usize::try_from(a.int(1)?).unwrap_or(0);
        let default = match a.rt.ty(a.types[0]) {
            Type::Array(elem) => a.rt.default(*elem)?,
            _ if only_array => return Err(could_not_call()),
            _ => Value::None,
        };
        let old = self.with_mut(&place, |v| {
            match v {
                Value::Ansi(s) => ops::resize(Rc::make_mut(s), len, 0)?,
                Value::Wide(s) => ops::resize(Rc::make_mut(s), len, 0)?,
                Value::Array(items) => {
                    if array_len_of(items) == len {
                        return Ok(Value::None);
                    }
                    let mut new = match items {
                        Some(items) if len > 0 => match Rc::get_mut(items) {
                            Some(items) => std::mem::take(items.get_mut()),
                            None => items.borrow().iter().take(len).cloned().collect(),
                        },
                        _ => vec![],
                    };
                    ops::resize(&mut new, len, default)?;
                    return Ok(std::mem::replace(v, Value::array(new)));
                }
                _ => return Err(could_not_call()),
            }
            Ok(Value::None)
        })?;
        drop(old);
        Ok(())
    }
}

fn array_len_of(items: &Option<super::Elements>) -> usize {
    items.as_ref().map_or(0, |a| a.borrow().len())
}

fn array_len(v: &Value) -> Option<i64> {
    match v {
        Value::Array(items) => Some(array_len_of(items) as i64),
        Value::StaticArray(items) => Some(items.len() as i64),
        _ => None,
    }
}

/// The lowest and the highest value of an integer or character type.
fn limits(base: BaseType) -> Option<(i64, i64)> {
    use BaseType::*;
    Some(match base {
        Char | U8 => (0, u8::MAX as i64),
        S8 => (i8::MIN as i64, i8::MAX as i64),
        WideChar | U16 => (0, u16::MAX as i64),
        S16 => (i16::MIN as i64, i16::MAX as i64),
        U32 => (0, u32::MAX as i64),
        S32 => (i32::MIN as i64, i32::MAX as i64),
        S64 => (i64::MIN, i64::MAX),
        U64 => (0, -1),
        _ => return None,
    })
}

/// A real as an integer of 64 bits.
fn whole(v: f64) -> Result<i64> {
    if v.is_nan() || v.abs() >= 9_223_372_036_854_775_808.0 {
        let text = "Invalid floating point operation";
        return Err(Error::new(ErrorCode::MathError, text));
    }
    Ok(v as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{wide, wide_to_ansi};

    #[test]
    fn case_of_letters() {
        let upper = |s: &str| narrow(&change_case(&wide(s), true));
        assert_eq!(upper("straße é ж"), "STRAßE É Ж");
        assert_eq!(wide_to_ansi(&wide("é")), [0xE9]);
    }

    #[test]
    fn ranges() {
        assert_eq!(range(5, 2, 3), 1..4);
        assert_eq!(range(5, 0, 2), 0..2);
        assert_eq!(range(5, 9, 2), 5..5);
        assert_eq!(range(5, 2, i64::MAX), 1..5);
        assert_eq!(find(b"", b"abc"), 0);
        assert_eq!(find(b"c", b"abc"), 3);
    }
}
