// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! The functions which the language itself supplies, as `DefineStandardProcedures` in
//! `uPSCompiler.pas` and `RegisterStandardProcs` in `uPSRuntime.pas` have them.

macro_rules! builtins {
    ($($id:ident $decl:literal)*) => {
        /// A function of the language itself, which the virtual machine runs.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Builtin {
            $(#[doc = concat!("`", $decl, "`")] $id),*
        }

        impl Builtin {
            /// Every function, in the order of the numbers.
            pub const ALL: &'static [Builtin] = &[$(Builtin::$id),*];

            /// The Pascal prototype.
            pub fn declaration(self) -> &'static str {
                match self { $(Builtin::$id => $decl),* }
            }

            /// How many parameters the prototype has.
            pub(crate) fn param_count(self) -> usize {
                match self.declaration().split_once('(') {
                    Some((_, params)) => params.matches([',', ';']).count() + 1
                        - params.ends_with(';') as usize,
                    None => 0,
                }
            }

            /// The function with this number.
            pub fn from_u8(n: u8) -> Option<Builtin> {
                Self::ALL.get(n as usize).copied()
            }
        }
    };
}

// The parameters without a type take a value of any type.
builtins! {
    Assigned "function !Assigned(I: LongInt): Boolean;"
    NotificationVariantSet "procedure !NotificationVariantSet(const Name: UnicodeString; V: Variant);"
    NotificationVariantGet "function !NotificationVariantGet(const Name: UnicodeString): Variant;"
    IntToStr "function IntToStr(I: Int64): String;"
    UIntToStr "function UIntToStr(I: UInt64): String;"
    StrToInt "function StrToInt(S: String): LongInt;"
    StrToIntDef "function StrToIntDef(S: String; Def: LongInt): LongInt;"
    Copy "function Copy(S: AnyString; iFrom, iCount: LongInt): AnyString;"
    Pos "function Pos(SubStr, S: AnyString): LongInt;"
    Delete "procedure Delete(var S: AnyString; iFrom, iCount: LongInt);"
    Insert "procedure Insert(S: AnyString; var s2: AnyString; iPos: LongInt);"
    GetArrayLength "function GetArrayLength(const Arr): Integer;"
    SetArrayLength "procedure SetArrayLength(var Arr; Count: LongInt);"
    StrGet "function !StrGet(var S: String; I: Integer): Char;"
    StrSet "procedure !StrSet(C: Char; I: Integer; var S: String);"
    WStrGet "function !WStrGet(var S: AnyString; I: Integer): WideChar;"
    WStrSet "procedure !WStrSet(C: AnyString; I: Integer; var S: AnyString);"
    VarArrayGet "function VarArrayGet(var S: Variant; I: Integer): Variant;"
    VarArraySet "procedure VarArraySet(C: Variant; I: Integer; var S: Variant);"
    AnsiUpperCase "function AnsiUpperCase(S: String): String;"
    AnsiLowerCase "function AnsiLowerCase(S: String): String;"
    UpperCase "function UpperCase(S: AnyString): AnyString;"
    LowerCase "function LowerCase(S: AnyString): AnyString;"
    Trim "function Trim(S: AnyString): AnyString;"
    Length "function Length(const S): Integer;"
    SetLength "procedure SetLength(var S; NewLength: LongInt);"
    Low "function Low(const X): Int64;"
    High "function High(const X): Int64;"
    Dec "procedure Dec(var X);"
    Inc "procedure Inc(var X);"
    Include "procedure Include(var S; const M);"
    Exclude "procedure Exclude(var S; const M);"
    Sin "function Sin(E: Extended): Extended;"
    Cos "function Cos(E: Extended): Extended;"
    Sqrt "function Sqrt(E: Extended): Extended;"
    Round "function Round(E: Extended): LongInt;"
    Trunc "function Trunc(E: Extended): LongInt;"
    Int "function Int(E: Extended): Extended;"
    Pi "function Pi: Extended;"
    Abs "function Abs(E: Extended): Extended;"
    StrToFloat "function StrToFloat(S: String): Extended;"
    FloatToStr "function FloatToStr(E: Extended): String;"
    PadL "function PadL(S: AnyString; I: LongInt): AnyString;"
    PadR "function PadR(S: AnyString; I: LongInt): AnyString;"
    PadZ "function PadZ(S: AnyString; I: LongInt): AnyString;"
    Replicate "function Replicate(C: Char; I: LongInt): String;"
    StringOfChar "function StringOfChar(C: Char; I: LongInt): String;"
    Unassigned "function Unassigned: Variant;"
    VarIsEmpty "function VarIsEmpty(const V: Variant): Boolean;"
    VarIsClear "function VarIsClear(const V: Variant): Boolean;"
    Null "function Null: Variant;"
    VarIsNull "function VarIsNull(const V: Variant): Boolean;"
    VarType "function VarType(const V: Variant): TVarType;"
    RaiseLastException "procedure RaiseLastException;"
    RaiseException "procedure RaiseException(Ex: TIFException; Param: String);"
    ExceptionType "function ExceptionType: TIFException;"
    ExceptionParam "function ExceptionParam: String;"
    ExceptionProc "function ExceptionProc: Cardinal;"
    ExceptionPos "function ExceptionPos: Cardinal;"
    ExceptionToString "function ExceptionToString(er: TIFException; Param: String): String;"
    StrToInt64 "function StrToInt64(S: String): Int64;"
    Int64ToStr "function Int64ToStr(I: Int64): String;"
    StrToInt64Def "function StrToInt64Def(S: String; Def: Int64): Int64;"
    StrToUInt64 "function StrToUInt64(S: String): UInt64;"
    UInt64ToStr "function UInt64ToStr(I: UInt64): String;"
    StrToUInt64Def "function StrToUInt64Def(S: String; Def: UInt64): UInt64;"
    SizeOf "function SizeOf(const Data): LongInt;"
    IdispatchInvoke "function IdispatchInvoke(Self: IDispatch; PropertySet: Boolean; const Name: AnsiString; Par: array of Variant): Variant;"
    UnloadDll "procedure UnloadDll(S: String);"
    DllGetLastError "function DllGetLastError: LongInt;"
}
