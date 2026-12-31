// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! What the host supplies, by name, as the `Add` methods of `TPSPascalCompiler` and
//! `TPSCompileTimeClass` in `uPSCompiler.pas` have it.

use std::fmt;

use super::{
    Compiler,
    consts::{Data, Value},
    lexer::Token,
    messages::{Error, MessageKind},
    parse::parse_guid,
    types::{
        Access, ClassDef, ClassId, Decl, Env, ImportedVar, InterfaceMethod, Kind, Member,
        MemberKind, ParamDecl, RegProc, Source,
    },
};
use crate::{
    base::BaseType,
    builtins::Builtin,
    bytecode::Mode,
    text::{wide, wide_to_ansi},
};

/// A declaration of the host which cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryError {
    /// The text of the declaration.
    pub declaration: String,
    /// What is wrong with it.
    pub message: String,
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.message, self.declaration)
    }
}

impl std::error::Error for RegistryError {}

/// The value of a constant which the host declares.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
    /// An integer, a character or a member of an enumeration.
    Int(i64),
    /// A floating point number.
    Real(f64),
    /// A string.
    Text(String),
}

/// The functions, types, constants, classes and variables of the host.
///
/// Declarations are in Pascal and are read in their order: a type has to be
/// there before something uses it.
#[derive(Clone, Debug)]
pub struct Registry {
    env: Env,
}

impl Registry {
    /// The language itself, for a 32-bit or a 64-bit Setup. The types `NativeInt`
    /// and `NativeUInt`, and casts between objects and integers, differ.
    pub fn new(is_64bit: bool) -> Self {
        let mut r = Registry {
            env: standard_types(is_64bit),
        };
        for (i, &b) in Builtin::ALL.iter().enumerate() {
            // These types have to be there for the functions which name them, and
            // the numbers of the functions do not change by that.
            debug_assert_eq!(r.env.procs.len(), i);
            let text = b.declaration();
            let internal = text.contains('!');
            let added = r.read(&text.replace('!', ""), |c| {
                let p = c.read_prototype(None, true)?;
                c.expect(Token::Semicolon, Error::SemicolonExpected)?;
                let original = if internal {
                    format!("!{}", p.name)
                } else {
                    p.name
                };
                let source = Source::Builtin(b);
                let proc = RegProc {
                    original: original.clone(),
                    decl: p.decl,
                    source,
                    hint: None,
                };
                Some(c.env.push_proc(&original, proc))
            });
            debug_assert!(added.is_ok(), "{added:?}");
        }
        r
    }

    pub(crate) fn env(&self) -> &Env {
        &self.env
    }

    /// Runs a part of the parser over a declaration.
    fn read<T>(
        &mut self,
        text: &str,
        f: impl FnOnce(&mut Compiler) -> Option<T>,
    ) -> Result<T, RegistryError> {
        let mut c = Compiler::new(text.as_bytes(), std::mem::take(&mut self.env));
        let done = f(&mut c);
        self.env = std::mem::take(&mut c.env);
        let error = c.messages.iter().find(|m| m.kind == MessageKind::Error);
        match (done, error) {
            (Some(v), None) => Ok(v),
            (_, e) => {
                let message = e.map_or("Invalid declaration".into(), |m| m.text.clone());
                Err(RegistryError {
                    declaration: text.to_string(),
                    message,
                })
            }
        }
    }

    fn error<T>(declaration: &str, message: impl fmt::Display) -> Result<T, RegistryError> {
        Err(RegistryError {
            declaration: declaration.into(),
            message: message.to_string(),
        })
    }

    fn duplicate<T>(name: &str) -> Result<T, RegistryError> {
        Self::error(name, Error::DuplicateIdentifier(name.into()))
    }

    /// Whether there is a type, a function, a constant or a variable with this
    /// name.
    pub fn contains(&self, name: &str) -> bool {
        let upper = name.to_ascii_uppercase();
        self.env.has_type(&upper)
            || self.env.find_proc(&upper).is_some()
            || self.env.find_const(&upper).is_some()
            || self.env.has_var(name)
    }

    /// Declares a type, as in `type Name = declaration`. The name of another type
    /// gives the same type a second name.
    pub fn add_type(&mut self, name: &str, declaration: &str) -> Result<(), RegistryError> {
        if self.env.has_type(&name.to_ascii_uppercase()) {
            return Self::duplicate(name);
        }
        self.env
            .first_registered
            .get_or_insert_with(|| name.to_owned());
        self.read(declaration, |c| {
            c.read_type(name)?;
            c.accept(Token::Semicolon);
            c.expect(Token::Eof, Error::SemicolonExpected)
        })
    }

    /// Declares a constant of a type which has a name.
    pub fn add_constant(
        &mut self,
        name: &str,
        ty: &str,
        value: ConstValue,
    ) -> Result<(), RegistryError> {
        let upper = name.to_ascii_uppercase();
        if self.env.find_const(&upper).is_some() || self.env.has_var(name) {
            return Self::duplicate(name);
        }
        let Some(id) = self.env.find_type(ty) else {
            return Self::error(name, Error::UnknownType(ty.into()));
        };
        let base = self.env.base(id);
        let data = match (value, base) {
            (ConstValue::Int(v), b)
                if b.is_int()
                    || matches!(b, BaseType::Enum | BaseType::Char | BaseType::WideChar) =>
            {
                Data::Int(b.truncate(v))
            }
            (ConstValue::Int(v), b) if b.is_real() => Data::Real(v as f64),
            (ConstValue::Real(v), b) if b.is_real() => Data::Real(v),
            (ConstValue::Text(s), BaseType::String | BaseType::PChar) => {
                Data::Ansi(wide_to_ansi(&wide(&s)))
            }
            (ConstValue::Text(s), BaseType::WideString | BaseType::UnicodeString) => {
                Data::Wide(wide(&s))
            }
            _ => return Self::error(name, Error::TypeMismatch),
        };
        self.env.push_const(name, Value { ty: id, data });
        Ok(())
    }

    /// Declares a function from its prototype, such as `function Foo(const S:
    /// String): Boolean;`. A parameter by reference may have no type (`var X`):
    /// it then takes any variable. A function of the language itself gives way to
    /// one of the host with the same name.
    pub fn add_function(&mut self, declaration: &str) -> Result<(), RegistryError> {
        self.function(declaration, None)
    }

    /// Declares a function which gives a hint where a script uses it.
    pub fn add_deprecated_function(
        &mut self,
        declaration: &str,
        hint: &str,
    ) -> Result<(), RegistryError> {
        self.function(declaration, Some(hint.to_string()))
    }

    fn function(&mut self, declaration: &str, hint: Option<String>) -> Result<(), RegistryError> {
        self.read(declaration, |c| {
            let p = c.read_prototype(None, true)?;
            c.accept(Token::Semicolon);
            if !c.is(Token::Eof) {
                return c.fail(Error::SemicolonExpected);
            }
            let old = c.env.find_proc(&p.name.to_ascii_uppercase());
            if old.is_some_and(|i| !matches!(c.env.procs[i].source, Source::Builtin(_))) {
                return c.fail(Error::DuplicateIdentifier(p.name));
            }
            let proc = RegProc {
                original: p.name.clone(),
                decl: p.decl,
                source: Source::Host,
                hint,
            };
            c.env.push_proc(&p.name, proc);
            Some(())
        })
    }

    /// Declares a variable which the host has to set before the script runs.
    pub fn add_variable(&mut self, name: &str, ty: &str) -> Result<(), RegistryError> {
        if self.env.has_var(name) || self.env.find_const(&name.to_ascii_uppercase()).is_some() {
            return Self::duplicate(name);
        }
        let Some(ty) = self.env.find_type(ty) else {
            return Self::error(name, Error::UnknownType(ty.into()));
        };
        self.env.vars.push(ImportedVar {
            original: name.into(),
            ty,
        });
        Ok(())
    }

    /// Declares an attribute which names the event that a procedure is for, such
    /// as `event` for `<event('InitializeWizard')>`.
    pub fn add_event_attribute(&mut self, name: &str) {
        self.env.attributes.push(name.into());
    }

    /// Declares a class, or goes on with one which is there.
    pub fn add_class(
        &mut self,
        name: &str,
        parent: Option<&str>,
    ) -> Result<ClassBuilder<'_>, RegistryError> {
        let parent_id = match parent {
            Some(p) => match self.env.find_class(p) {
                Some(id) => Some(id),
                None => return Self::error(name, Error::UnknownType(p.into())),
            },
            None => None,
        };
        let class = match self.env.find_class(name) {
            Some(id) => {
                if self.env.classes[id].parent.is_none() && parent_id != Some(id) {
                    self.env.classes[id].parent = parent_id;
                }
                id
            }
            None => {
                if self.env.has_type(&name.to_ascii_uppercase()) {
                    return Self::duplicate(name);
                }
                let id = self.env.classes.len();
                self.env.push_type(name, BaseType::Class, Kind::Class(id));
                self.env.classes.push(ClassDef {
                    original: name.into(),
                    parent: parent_id,
                    members: vec![],
                    default_property: None,
                    is_abstract: false,
                });
                id
            }
        };
        Ok(ClassBuilder {
            registry: self,
            class,
        })
    }

    /// Declares an interface with its methods, each a prototype with `safecall;` or
    /// `stdcall;` after it where it is not `stdcall` anyway. The GUID has the form `{00000000-0000-0000-C000-000000000046}`.
    pub fn add_interface(
        &mut self,
        name: &str,
        parent: &str,
        guid: &str,
        methods: &[&str],
    ) -> Result<(), RegistryError> {
        if self.env.has_type(&name.to_ascii_uppercase()) {
            return Self::duplicate(name);
        }
        let Some(parent) = self.env.find_interface(parent) else {
            return Self::error(name, Error::UnknownType(parent.into()));
        };
        let Some(guid) = parse_guid(guid) else {
            return Self::error(name, format!("'{guid}' is not a valid GUID value"));
        };
        let interface = self.read("", |c| Some(c.add_interface(name, Some(parent), guid)))?;
        for method in methods {
            self.read(method, |c| {
                let p = c.read_prototype(None, false)?;
                c.accept(Token::Semicolon);
                let safecall = c.is(Token::Identifier) && c.lex.text == "SAFECALL";
                if safecall || c.is(Token::Identifier) && c.lex.text == "STDCALL" {
                    c.next();
                    c.accept(Token::Semicolon);
                }
                c.expect(Token::Eof, Error::SemicolonExpected)?;
                c.env.interfaces[interface].methods.push(InterfaceMethod {
                    name: p.name.to_ascii_uppercase(),
                    original: p.name,
                    decl: p.decl,
                    safecall,
                });
                Some(())
            })?;
        }
        Ok(())
    }
}

/// Declares the members of a class.
#[derive(Debug)]
pub struct ClassBuilder<'a> {
    registry: &'a mut Registry,
    class: ClassId,
}

impl ClassBuilder<'_> {
    fn def(&mut self) -> &mut ClassDef {
        &mut self.registry.env.classes[self.class]
    }

    fn push(&mut self, original: String, kind: MemberKind, decl: Decl) {
        let name = original.to_ascii_uppercase();
        self.def().members.push(Member {
            name,
            original,
            kind,
            decl,
        });
    }

    /// Declares a method or a constructor from its prototype, such as
    /// `constructor Create(AOwner: TComponent)`.
    pub fn method(&mut self, declaration: &str) -> Result<&mut Self, RegistryError> {
        let class = self.def().original.clone();
        let p = self.registry.read(declaration, |c| {
            let p = c.read_prototype(Some(&class), false)?;
            c.accept(Token::Semicolon);
            c.expect(Token::Eof, Error::SemicolonExpected)?;
            Some(p)
        })?;
        let kind = if p.is_constructor {
            MemberKind::Constructor
        } else {
            MemberKind::Method
        };
        self.push(p.name, kind, p.decl);
        Ok(self)
    }

    /// Declares a property. `types` is the type of it, and after a space each the
    /// types of its indexes, as in `String Integer`.
    pub fn property(
        &mut self,
        name: &str,
        types: &str,
        access: Access,
    ) -> Result<&mut Self, RegistryError> {
        let mut ids = vec![];
        for ty in types.split_ascii_whitespace() {
            match self.registry.env.find_type(ty) {
                Some(id) => ids.push(id),
                None => return Registry::error(name, Error::UnknownType(ty.into())),
            }
        }
        let Some((&result, indexes)) = ids.split_first() else {
            return Registry::error(name, Error::UnknownType(types.into()));
        };
        let params = indexes.iter().enumerate().map(|(i, &ty)| ParamDecl {
            name: format!("Index{}", i + 1),
            mode: Mode::In,
            ty: Some(ty),
            pos: Default::default(),
        });
        let decl = Decl {
            params: params.collect(),
            result: Some(result),
        };
        self.push(name.into(), MemberKind::Property(access), decl);
        Ok(self)
    }

    /// Makes a property with an index the one which `Object[Index]` means.
    pub fn default_property(&mut self, name: &str) -> Result<&mut Self, RegistryError> {
        let found = self
            .def()
            .members
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name));
        let problem = match found.map(|i| (i, &self.def().members[i])) {
            None => format!("Unknown Property : '{name}'"),
            Some((_, m)) if !matches!(m.kind, MemberKind::Property(_)) => {
                format!("Not a property : '{name}'")
            }
            Some((_, m)) if m.decl.params.is_empty() => {
                format!("Not an array property : '{name}'")
            }
            Some((i, _)) => {
                self.def().default_property = Some(i);
                return Ok(self);
            }
        };
        Registry::error(name, problem)
    }

    /// Lets the constructors of the class give a warning.
    pub fn set_abstract(&mut self) -> &mut Self {
        self.def().is_abstract = true;
        self
    }
}

/// `DefineStandardTypes`, and the parts of `DefineStandardProcedures` which are
/// not functions.
fn standard_types(is_64bit: bool) -> Env {
    use BaseType::*;
    let mut e = Env::default();
    e.is_64bit = is_64bit;
    let integer = |e: &mut Env, name: &str, base| e.push_type(name, base, Kind::Plain);
    let boolean = |e: &mut Env, name: &str, high| {
        let ty = e.push_type(name, Enum, Kind::Enum { high });
        if name == "Boolean" {
            e.bool_type = ty;
            e.push_const("False", Value::int(ty, 0));
            e.push_const("True", Value::int(ty, 1));
        }
    };
    integer(&mut e, "Byte", U8);
    boolean(&mut e, "Boolean", 1);
    boolean(&mut e, "LongBool", i32::MAX as u32);
    boolean(&mut e, "WordBool", 0xFFFF);
    boolean(&mut e, "ByteBool", 0xFF);
    integer(&mut e, "AnsiChar", Char);
    integer(&mut e, "Char", WideChar);
    integer(&mut e, "WideChar", WideChar);
    integer(&mut e, "WideString", WideString);
    integer(&mut e, "UnicodeString", UnicodeString);
    integer(&mut e, "AnsiString", String);
    integer(&mut e, "String", UnicodeString);
    integer(&mut e, "NativeString", UnicodeString);
    e.any_string = integer(&mut e, "AnyString", String);
    e.any_method = e.push_type(
        "AnyMethod",
        ProcPtr,
        Kind::Proc {
            decl: Decl::default(),
        },
    );
    integer(&mut e, "ShortInt", S8);
    integer(&mut e, "Word", U16);
    integer(&mut e, "SmallInt", S16);
    let long_int = integer(&mut e, "LongInt", S32);
    integer(&mut e, "___Pointer", Pointer);
    let long_word = integer(&mut e, "LongWord", U32);
    e.push_type("Integer", S32, Kind::Link(long_int));
    e.push_type("Cardinal", U32, Kind::Link(long_word));
    integer(&mut e, "tbtString", String);
    integer(&mut e, "Int64", S64);
    integer(&mut e, "UInt64", U64);
    integer(&mut e, "NativeInt", if is_64bit { S64 } else { S32 });
    integer(&mut e, "NativeUInt", if is_64bit { U64 } else { U32 });
    integer(&mut e, "Single", Single);
    integer(&mut e, "Double", Double);
    integer(&mut e, "Extended", Extended);
    integer(&mut e, "Currency", Currency);
    integer(&mut e, "PAnsiChar", PChar);
    let variant = integer(&mut e, "Variant", Variant);
    integer(&mut e, "!NotificationVariant", NotificationVariant);
    e.push_type("TVariantArray", Array, Kind::Array { elem: variant });

    let word = e.find_type("Word").unwrap_or_default();
    e.push_type("TVarType", U16, Kind::Link(word));
    for (name, value) in [
        ("varEmpty", 0x0),
        ("varNull", 0x1),
        ("varSmallInt", 0x2),
        ("varInteger", 0x3),
        ("varSingle", 0x4),
        ("varDouble", 0x5),
        ("varCurrency", 0x6),
        ("varDate", 0x7),
        ("varOleStr", 0x8),
        ("varDispatch", 0x9),
        ("varError", 0xA),
        ("varBoolean", 0xB),
        ("varVariant", 0xC),
        ("varUnknown", 0xD),
        ("varShortInt", 0x10),
        ("varByte", 0x11),
        ("varWord", 0x12),
        ("varLongWord", 0x13),
        ("varInt64", 0x14),
        ("varStrArg", 0x48),
        ("varAny", 0x101),
        ("varString", 0x100),
        ("varTypeMask", 0xFFF),
        ("varArray", 0x2000),
        ("varByRef", 0x4000),
        ("varUString", 0x102),
    ] {
        e.push_const(name, Value::int(word, value));
    }

    let errors = e.push_type("TIFException", Enum, Kind::Enum { high: 0 });
    let names = [
        "ErNoError",
        "erCannotImport",
        "erInvalidType",
        "ErInternalError",
        "erInvalidHeader",
        "erInvalidOpcode",
        "erInvalidOpcodeParameter",
        "erNoMainProc",
        "erOutOfGlobalVarsRange",
        "erOutOfProcRange",
        "ErOutOfRange",
        "erOutOfStackRange",
        "ErTypeMismatch",
        "erUnexpectedEof",
        "erVersionError",
        "ErDivideByZero",
        "ErMathError",
        "erCouldNotCallProc",
        "erOutofRecordRange",
        "erOutOfMemory",
        "erException",
        "erNullPointerException",
        "erNullVariantError",
        "erInterfaceNotSupported",
        "erCustomError",
    ];
    e.types[errors as usize].kind = Kind::Enum {
        high: names.len() as u32 - 1,
    };
    for (i, name) in names.iter().enumerate() {
        e.push_const(name, Value::int(errors, i as i64));
    }

    let mut interface = |name: &str, parent, guid: &str, dummies| {
        let id = e.interfaces.len();
        let ty = e.push_type(name, Interface, Kind::Interface(id));
        let method = InterfaceMethod {
            name: "".into(),
            original: "".into(),
            decl: Decl::default(),
            safecall: false,
        };
        e.interfaces.push(super::types::InterfaceDef {
            original: name.into(),
            ty,
            parent,
            guid: parse_guid(guid).unwrap_or_default(),
            methods: vec![method; dummies],
        });
        id
    };
    let unknown = "{00000000-0000-0000-C000-000000000046}";
    let iunknown = interface("IUnknown", None, unknown, 3);
    interface("IInterface", None, unknown, 3);
    interface(
        "IDispatch",
        Some(iunknown),
        "{00020400-0000-0000-C000-000000000046}",
        4,
    );
    e
}
