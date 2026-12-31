// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! The base types of Pascal Script.
//!
//! The numbers are those of `uPSUtils.pas` in Inno Setup's UniPs.

/// The kind of a type, as the original numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum BaseType {
    U8 = 1,
    S8 = 2,
    U16 = 3,
    S16 = 4,
    U32 = 5,
    S32 = 6,
    Single = 7,
    Double = 8,
    Extended = 9,
    /// `AnsiString`.
    String = 10,
    Record = 11,
    Array = 12,
    Pointer = 13,
    PChar = 14,
    Variant = 16,
    S64 = 17,
    /// `AnsiChar`.
    Char = 18,
    WideString = 19,
    WideChar = 20,
    ProcPtr = 21,
    StaticArray = 22,
    Set = 23,
    Currency = 24,
    Class = 25,
    Interface = 26,
    NotificationVariant = 27,
    UnicodeString = 28,
    U64 = 29,
    /// Only while compiling: a program has the integer type of its size.
    Enum = 129,
    /// Only while compiling: a type used as a value.
    Type = 130,
}

impl BaseType {
    /// `IsIntType`.
    pub fn is_int(self) -> bool {
        use BaseType::*;
        matches!(self, U8 | S8 | U16 | S16 | U32 | S32 | S64 | U64)
    }

    /// `IsRealType`.
    pub fn is_real(self) -> bool {
        use BaseType::*;
        matches!(self, Single | Double | Extended | Currency)
    }

    /// `IsIntRealType`.
    pub fn is_int_real(self) -> bool {
        self.is_int() || self.is_real()
    }

    /// Whether this is an integer type with a sign.
    pub fn is_signed(self) -> bool {
        use BaseType::*;
        matches!(self, S8 | S16 | S32 | S64)
    }

    /// Cuts an integer to the width of this type, with the sign or the zeros
    /// filled up as the type has it. Other types give the value back.
    pub fn truncate(self, v: i64) -> i64 {
        use BaseType::*;
        match self {
            U8 | Char => v as u8 as i64,
            S8 => v as i8 as i64,
            U16 | WideChar => v as u16 as i64,
            S16 => v as i16 as i64,
            U32 | Enum => v as u32 as i64,
            S32 => v as i32 as i64,
            _ => v,
        }
    }
}
