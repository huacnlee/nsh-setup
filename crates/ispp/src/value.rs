// Portions ported from Inno Setup (ISPP.Base.pas, ISPP.VarUtils.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Values of expressions, slots of l-values, and internal exceptions.

use std::{cell::RefCell, rc::Rc};

use crate::{
    consts::{CANNOT_CONVERT_TO_INTEGER, RANGE_CHECK_ERROR, msg},
    ident::CallCtx,
    strutil::parse_i64,
};

/// Mirrors the exception classes of the Delphi source. The class decides how an error is wrapped.
#[derive(Clone, Debug)]
pub(crate) enum Exc {
    /// `EParsingError`; `pos` is a column from 1, or 0 if unknown.
    Parse { msg: String, pos: u32 },
    /// `EPreprocError`, which already has a file and line.
    Preproc {
        msg: String,
        file: String,
        line: u32,
        col: u32,
    },
    /// Any other exception.
    Other { class: &'static str, msg: String },
}

pub(crate) type Result<T> = std::result::Result<T, Exc>;

impl Exc {
    pub(crate) fn other(msg: impl Into<String>) -> Exc {
        Exc::Other {
            class: "Exception",
            msg: msg.into(),
        }
    }

    pub(crate) fn ident(msg: impl Into<String>) -> Exc {
        Exc::Other {
            class: "EIdentError",
            msg: msg.into(),
        }
    }

    pub(crate) fn message(&self) -> &str {
        match self {
            Exc::Parse { msg, .. } | Exc::Preproc { msg, .. } | Exc::Other { msg, .. } => msg,
        }
    }
}

impl From<std::io::Error> for Exc {
    fn from(e: std::io::Error) -> Self {
        Exc::Other {
            class: "EFileError",
            msg: crate::system_message(&e),
        }
    }
}

/// Storage of a variable, array element or macro parameter.
pub(crate) type Slot = Rc<RefCell<Value>>;

#[derive(Clone, Default)]
pub(crate) enum Value {
    /// The result of an expression that is skipped, not evaluated.
    #[default]
    Special,
    Null,
    Int(i64),
    Str(Rc<str>),
    Ref(Slot),
    Ctx(CallCtx),
}

/// Type of a value, for checking declared types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typ {
    Special,
    Null,
    Int,
    Str,
    LValue,
    Ctx,
}

impl Value {
    pub(crate) fn str(s: impl Into<Rc<str>>) -> Value {
        Value::Str(s.into())
    }

    pub(crate) fn bool(b: bool) -> Value {
        Value::Int(b.into())
    }

    pub(crate) fn slot(self) -> Slot {
        Rc::new(RefCell::new(self))
    }

    pub(crate) fn typ(&self) -> Typ {
        match self {
            Value::Special => Typ::Special,
            Value::Null => Typ::Null,
            Value::Int(_) => Typ::Int,
            Value::Str(_) => Typ::Str,
            Value::Ref(_) => Typ::LValue,
            Value::Ctx(_) => Typ::Ctx,
        }
    }

    /// The r-value: follows the chain of l-values to the actual value.
    pub(crate) fn rvalue(&self) -> Value {
        let mut v = self.clone();
        while let Value::Ref(s) = &v {
            let next = s.borrow().clone();
            v = next;
        }
        v
    }

    /// The last slot in the chain of l-values; `None` if this is not an l-value.
    pub(crate) fn target(&self) -> Option<Slot> {
        let Value::Ref(s) = self else { return None };
        let mut s = s.clone();
        loop {
            let next = match &*s.borrow() {
                Value::Ref(n) => n.clone(),
                _ => break,
            };
            s = next;
        }
        Some(s)
    }

    pub(crate) fn as_bool(&self) -> bool {
        match self {
            Value::Int(i) => *i != 0,
            Value::Str(s) => !s.is_empty(),
            _ => false,
        }
    }

    /// The integer value; void counts as 0.
    pub(crate) fn as_i64(&self) -> i64 {
        if let Value::Int(i) = self { *i } else { 0 }
    }

    pub(crate) fn as_i32(&self) -> Result<i32> {
        i32::try_from(self.as_i64()).map_err(|_| Exc::other(RANGE_CHECK_ERROR))
    }

    /// The string value; empty if this is not a string.
    pub(crate) fn as_str(&self) -> &str {
        if let Value::Str(s) = self { s } else { "" }
    }

    pub(crate) fn to_int(&self) -> Result<Value> {
        Ok(match self.rvalue() {
            Value::Str(s) if s.is_empty() => Value::Int(0),
            Value::Str(s) => Value::Int(parse_i64(&s).ok_or_else(|| Exc::Other {
                class: "EConvertError",
                msg: msg!(CANNOT_CONVERT_TO_INTEGER, s),
            })?),
            Value::Null => Value::Int(0),
            v => v,
        })
    }

    pub(crate) fn to_str(&self) -> Rc<str> {
        match self.rvalue() {
            Value::Int(i) => i.to_string().into(),
            Value::Str(s) => s,
            _ => "".into(),
        }
    }
}
