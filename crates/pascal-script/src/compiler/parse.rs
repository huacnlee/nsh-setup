// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! The parts of the compiler which read types, prototypes, constants and attributes, after
//! `uPSCompiler.pas`.

use super::{
    Compiler,
    consts::{Bin, Data, Value, calculate},
    lexer::Token,
    messages::{Error, Message, MessageKind, Note, Position},
    types::{Decl, Field, InterfaceDef, InterfaceMethod, Kind, ParamDecl, TypeId},
};
use crate::{
    base::BaseType,
    bytecode::Mode,
    text::{wide_char_to_ansi, wide_to_ansi},
};

/// How deep expressions, statements and types may nest. The original has no
/// such limit and ends with a stack overflow.
const MAX_DEPTH: u32 = 1000;

/// What a prototype declares.
pub(crate) struct Prototype {
    pub name: String,
    pub decl: Decl,
    pub is_constructor: bool,
}

/// An attribute in front of a declaration, such as `<event('InitializeWizard')>`.
#[derive(Clone, Debug)]
pub(crate) struct Attribute {
    pub name: String,
    pub value: Value,
    pub pos: Position,
}

/// The names which `IsDuplicate` looks at.
#[derive(Clone, Copy, Default)]
pub(crate) struct Names {
    pub types: bool,
    pub procs: bool,
    pub vars: bool,
    pub consts: bool,
}

enum Expr {
    Value(Value),
    Not(Box<Expr>),
    Minus(Box<Expr>),
    Bin(Bin, Box<Expr>, Box<Expr>),
}

impl Compiler {
    pub(crate) fn token(&self) -> Token {
        self.lex.token
    }

    pub(crate) fn is(&self, token: Token) -> bool {
        self.lex.token == token
    }

    pub(crate) fn next(&mut self) {
        if let Err(e) = self.lex.next() {
            self.had_scan_error = true;
            self.report(e);
        }
    }

    /// Goes on if the token is there.
    pub(crate) fn accept(&mut self, token: Token) -> bool {
        let there = self.is(token);
        if there {
            self.next();
        }
        there
    }

    /// Goes on if the token is there, else it is an error.
    pub(crate) fn expect(&mut self, token: Token, e: Error) -> Option<()> {
        if self.accept(token) {
            Some(())
        } else {
            self.fail(e)
        }
    }

    pub(crate) fn pos(&self) -> Position {
        self.lex.position()
    }

    pub(crate) fn report(&mut self, e: Error) {
        self.report_at(self.pos(), e);
    }

    pub(crate) fn report_at(&mut self, pos: Position, e: Error) {
        self.messages.push(Message {
            kind: MessageKind::Error,
            text: e.to_string(),
            pos,
        });
    }

    /// Reports an error at the current token.
    pub(crate) fn fail<T>(&mut self, e: Error) -> Option<T> {
        self.report(e);
        None
    }

    pub(crate) fn fail_at<T>(&mut self, pos: Position, e: Error) -> Option<T> {
        self.report_at(pos, e);
        None
    }

    pub(crate) fn note(&mut self, pos: Position, note: Note) {
        self.messages.push(Message {
            kind: note.kind(),
            text: note.to_string(),
            pos,
        });
    }

    /// Counts how deep the source nests.
    pub(crate) fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.depth >= MAX_DEPTH {
            return self.fail(Error::Internal("Nesting too deep".into()));
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }

    /// `IsDuplicate`. The name is in capitals.
    pub(crate) fn is_duplicate(&self, name: &str, names: Names) -> bool {
        name == "RESULT"
            || names.types && self.env.has_type(name)
            || names.procs && self.has_proc(name)
            || names.vars && self.vars.iter().any(|v| v.name == name)
            || names.consts && self.env.find_const(name).is_some()
    }

    // Literals

    /// `ReadString`: strings and characters in a row.
    pub(crate) fn read_string(&mut self) -> Option<Value> {
        let mut wide = false;
        let mut s: Vec<u16> = vec![];
        while matches!(self.token(), Token::String | Token::Char) {
            if self.is(Token::String) {
                let raw = self.lex.raw();
                let inner =
                    String::from_utf8_lossy(raw.get(1..raw.len().max(2) - 1).unwrap_or(b""));
                s.extend(inner.replace("''", "'").encode_utf16());
                wide = true;
                self.next();
                if self.is(Token::String) {
                    return self.fail(Error::Syntax);
                }
            } else {
                let c = char_code(&self.lex.text);
                wide |= c > 0xFF || c >= 0x80 && wide_char_to_ansi(c as u16) != Some(c as u8);
                s.push(c as u16);
                self.next();
            }
        }
        let (base, data) = match (wide, s.len()) {
            (true, 1) => (BaseType::WideChar, Data::Int(s[0] as i64)),
            (true, _) => (BaseType::UnicodeString, Data::Wide(s)),
            (false, 1) => (BaseType::Char, Data::Int(wide_to_ansi(&s)[0] as i64)),
            (false, _) => (BaseType::String, Data::Ansi(wide_to_ansi(&s))),
        };
        Some(Value {
            ty: self.env.base_type(base),
            data,
        })
    }

    /// `ReadInteger`: the smallest of LongInt, LongWord, Int64 and UInt64
    /// which holds the number.
    pub(crate) fn read_integer(&mut self, negative: bool) -> Value {
        let text = self.lex.text.clone();
        self.next();
        let (digits, radix) = match text.strip_prefix('$') {
            Some(hex) => (hex, 16),
            None => (text.as_str(), 10),
        };
        let value = u128::from_str_radix(digits, radix).unwrap_or(u128::MAX);
        let limit = i64::MAX as u128;
        let signed = match (negative, radix) {
            // A hexadecimal number has the bits of an Int64.
            (_, 16) if value <= u64::MAX as u128 => Some(if negative {
                (value as i64).wrapping_neg()
            } else {
                value as i64
            }),
            (true, _) if value <= limit + 1 => Some((value as i64).wrapping_neg()),
            (false, _) if value <= limit => Some(value as i64),
            _ => None,
        };
        let (base, v) = match signed {
            Some(v) if i32::try_from(v).is_ok() => (BaseType::S32, v),
            Some(v) if u32::try_from(v).is_ok() => (BaseType::U32, v),
            Some(v) => (BaseType::S64, v),
            None if !negative && value <= u64::MAX as u128 => (BaseType::U64, value as u64 as i64),
            None => (BaseType::S32, 0),
        };
        Value::int(self.env.base_type(base), v)
    }

    pub(crate) fn read_real(&mut self) -> Value {
        let v = self.lex.text.parse().unwrap_or(0.0);
        self.next();
        Value {
            ty: self.env.base_type(BaseType::Extended),
            data: Data::Real(v),
        }
    }

    // Constant expressions

    /// `ReadConstant`.
    pub(crate) fn read_constant(&mut self) -> Option<Value> {
        let e = self.const_expression()?;
        self.eval(e)
    }

    fn const_factor(&mut self) -> Option<Expr> {
        Some(match self.token() {
            Token::Not => {
                self.next();
                Expr::Not(Box::new(self.nested(Self::const_factor)?))
            }
            Token::Minus => {
                self.next();
                if matches!(self.token(), Token::Integer | Token::HexInt) {
                    Expr::Value(self.read_integer(true))
                } else {
                    Expr::Minus(Box::new(self.nested(Self::const_term)?))
                }
            }
            Token::OpenRound => {
                self.next();
                let e = self.nested(Self::const_expression)?;
                self.expect(Token::CloseRound, Error::CloseRoundExpected)?;
                e
            }
            Token::Char | Token::String => Expr::Value(self.read_string()?),
            Token::Integer | Token::HexInt => Expr::Value(self.read_integer(false)),
            Token::Real => Expr::Value(self.read_real()),
            Token::Identifier => match self.env.find_const(&self.lex.text).cloned() {
                Some(v) => {
                    self.next();
                    Expr::Value(v)
                }
                None => return self.fail(Error::UnknownIdentifier(String::new())),
            },
            _ => return self.fail(Error::Syntax),
        })
    }

    fn const_chain(
        &mut self,
        part: fn(&mut Self) -> Option<Expr>,
        op: fn(Token) -> Option<Bin>,
    ) -> Option<Expr> {
        let mut left = part(self)?;
        let mut count = 0;
        while let Some(op) = op(self.token()) {
            count += 1;
            if count > MAX_CHAIN {
                return self.fail(Error::Internal("Expression too long".into()));
            }
            self.next();
            let right = part(self)?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn const_term(&mut self) -> Option<Expr> {
        self.const_chain(Self::const_factor, |t| match t {
            Token::As => None,
            t => term_op(t),
        })
    }

    fn const_simple(&mut self) -> Option<Expr> {
        self.const_chain(Self::const_term, simple_op)
    }

    fn const_expression(&mut self) -> Option<Expr> {
        self.const_chain(Self::const_simple, |t| match t {
            Token::In | Token::Is => None,
            t => compare_op(t),
        })
    }

    fn eval(&mut self, e: Expr) -> Option<Value> {
        Some(match e {
            Expr::Value(v) => match v.data {
                Data::Ansi(ref s) if s.len() == 1 && self.env.base(v.ty) == BaseType::String => {
                    Value::int(self.env.base_type(BaseType::Char), s[0] as i64)
                }
                _ => v,
            },
            Expr::Not(e) => {
                let v = self.eval(*e)?;
                self.const_not(v)?
            }
            Expr::Minus(e) => {
                let v = self.eval(*e)?;
                self.const_minus(v)?
            }
            Expr::Bin(op, a, b) => {
                let a = self.eval(*a)?;
                let b = self.eval(*b)?;
                self.const_bin(&a, &b, op, self.pos())?
            }
        })
    }

    pub(crate) fn const_bin(
        &mut self,
        a: &Value,
        b: &Value,
        op: Bin,
        pos: Position,
    ) -> Option<Value> {
        match calculate(&mut self.env, a, b, op) {
            Ok(v) => Some(v),
            Err(Error::TypeMismatch) => self.fail_at(pos, Error::TypeMismatch),
            Err(e) => self.fail(e),
        }
    }

    pub(crate) fn const_not(&mut self, v: Value) -> Option<Value> {
        let base = self.env.base(v.ty);
        match v.data {
            Data::Int(i) if self.env.is_boolean(v.ty) => Some(Value::int(v.ty, !i & 1)),
            Data::Int(i) if base.is_int() => Some(Value::int(v.ty, base.truncate(!i))),
            _ => self.fail(Error::TypeMismatch),
        }
    }

    pub(crate) fn const_minus(&mut self, v: Value) -> Option<Value> {
        let base = self.env.base(v.ty);
        match v.data {
            Data::Int(i) if base.is_int() => {
                Some(Value::int(v.ty, base.truncate(i.wrapping_neg())))
            }
            Data::Real(r) => Some(Value {
                ty: v.ty,
                data: Data::Real(-r),
            }),
            _ => self.fail(Error::TypeMismatch),
        }
    }

    // Types

    fn add_type(&mut self, name: &str, base: BaseType, kind: Kind) -> TypeId {
        self.env.push_type(name, base, kind)
    }

    /// `ReadType`. The name is empty where a type has none.
    pub(crate) fn read_type(&mut self, name: &str) -> Option<TypeId> {
        self.nested(|c| c.read_type_inner(name))
    }

    fn read_type_inner(&mut self, name: &str) -> Option<TypeId> {
        match self.token() {
            Token::Function | Token::Procedure => self.read_proc_type(name),
            Token::Set => {
                self.next();
                self.expect(Token::Of, Error::OfExpected)?;
                if !self.is(Token::Identifier) {
                    return self.fail(Error::IdentifierExpected);
                }
                let Some(elem) = self.env.find_type(&self.lex.text) else {
                    return self.fail(Error::UnknownIdentifier(String::new()));
                };
                if !matches!(
                    self.env.base(elem),
                    BaseType::Enum | BaseType::Char | BaseType::U8
                ) {
                    return self.fail(Error::TypeMismatch);
                }
                self.next();
                Some(self.add_type(name, BaseType::Set, Kind::Set { elem }))
            }
            Token::OpenRound => self.read_enum(name),
            Token::Array => self.read_array(name),
            Token::Record => self.read_record(name),
            Token::Interface => self.read_interface(name),
            Token::Identifier => {
                let Some(ty) = self.env.find_type(&self.lex.text) else {
                    return self.fail(Error::UnknownType(self.lex.original.clone()));
                };
                self.next();
                if name.is_empty() {
                    return Some(ty);
                }
                let base = self.env.base(ty);
                Some(self.add_type(name, base, Kind::Link(ty)))
            }
            _ => self.fail(Error::IdentifierExpected),
        }
    }

    fn read_enum(&mut self, name: &str) -> Option<TypeId> {
        self.next();
        let ty = self.add_type(name, BaseType::Enum, Kind::Enum { high: 0 });
        let mut count = 0u32;
        loop {
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let member = self.lex.original.clone();
            let upper = self.lex.text.clone();
            let types = Names {
                types: true,
                ..Names::default()
            };
            if self.is_duplicate(&upper, types) {
                return self.fail(Error::DuplicateIdentifier(member));
            }
            let others = Names {
                procs: true,
                vars: true,
                consts: true,
                ..Names::default()
            };
            if self.is_duplicate(&upper, others) {
                // The original finds this one while it registers the constant, and loses the place.
                self.is_unplaced = true;
                return self.fail(Error::DuplicateIdentifier(member));
            }
            self.env.push_const(&member, Value::int(ty, count as i64));
            count += 1;
            self.next();
            if self.accept(Token::CloseRound) {
                break;
            }
            self.expect(Token::Comma, Error::CloseRoundExpected)?;
        }
        self.env.types[ty as usize].kind = Kind::Enum { high: count - 1 };
        Some(ty)
    }

    fn read_bound(&mut self) -> Option<i64> {
        let v = self.read_constant()?;
        if !self.env.base(v.ty).is_int() {
            return self.fail(Error::TypeMismatch);
        }
        v.as_int()
    }

    fn read_array(&mut self, name: &str) -> Option<TypeId> {
        self.next();
        let mut range = None;
        if self.accept(Token::OpenBlock) {
            let start = self.read_bound()? as i32;
            self.expect(Token::TwoDots, Error::PeriodExpected)?;
            let end = self.read_bound()? as i32;
            let len = end.wrapping_sub(start).wrapping_add(1);
            if !(0..=i32::MAX / 4).contains(&len) {
                return self.fail(Error::TypeMismatch);
            }
            self.expect(Token::CloseBlock, Error::CloseBlockExpected)?;
            range = Some((start, len as u32));
        }
        self.expect(Token::Of, Error::OfExpected)?;
        let Some(elem) = self.read_type("") else {
            return self.fail(Error::UnknownIdentifier(String::new()));
        };
        if name.is_empty()
            && range.is_none()
            && let Some(ty) = self.env.types.iter().position(|t| {
                matches!(t.kind, Kind::Array { elem: e } if e == elem) && !t.name.starts_with('!')
            })
        {
            return Some(ty as TypeId);
        }
        let mut original = name.to_string();
        if name.is_empty() {
            original = format!("array of {}", self.env.get(elem).original);
        }
        Some(match range {
            Some((start, len)) => self.add_type(
                &original,
                BaseType::StaticArray,
                Kind::StaticArray { elem, start, len },
            ),
            None => self.add_type(&original, BaseType::Array, Kind::Array { elem }),
        })
    }

    fn read_record(&mut self, name: &str) -> Option<TypeId> {
        self.next();
        let mut fields: Vec<Field> = vec![];
        loop {
            let mut names = vec![];
            loop {
                if !self.is(Token::Identifier) {
                    return self.fail(Error::IdentifierExpected);
                }
                let field = self.lex.text.clone();
                self.next();
                if fields.iter().any(|f| f.name == field) {
                    return self.fail(Error::DuplicateIdentifier(self.lex.original.clone()));
                }
                names.push(field);
                if self.is(Token::Colon) {
                    break;
                }
                self.expect(Token::Comma, Error::ColonExpected)?;
            }
            self.next();
            let ty = self.read_type("")?;
            let ty = self.env.resolve(ty);
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            fields.extend(names.into_iter().map(|name| Field { name, ty }));
            if self.accept(Token::End) {
                break;
            }
        }
        Some(self.add_type(name, BaseType::Record, Kind::Record { fields }))
    }

    fn read_interface(&mut self, name: &str) -> Option<TypeId> {
        self.next();
        self.expect(Token::OpenRound, Error::OpenRoundExpected)?;
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let Some(parent) = self.env.find_type(&self.lex.text) else {
            return self.fail(Error::UnknownType(self.lex.text.clone()));
        };
        let Some(parent) = self.env.interface_of(parent) else {
            return self.fail(Error::TypeMismatch);
        };
        self.next();
        self.expect(Token::CloseRound, Error::CloseRoundExpected)?;
        if !self.is(Token::String) {
            return self.fail(Error::StringExpected);
        }
        let text = self.lex.text.trim_matches('\'').to_string();
        let Some(guid) = parse_guid(&text) else {
            return self.fail(Error::Custom(format!("'{text}' is not a valid GUID value")));
        };
        let interface = self.add_interface(name, Some(parent), guid);
        self.next();
        loop {
            let Some(p) = self.read_prototype(None, false) else {
                return self.fail(Error::Custom("Invalid method".into()));
            };
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            let mut safecall = false;
            if self.is(Token::Identifier) && self.lex.text == "SAFECALL" {
                safecall = true;
                self.next();
                self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            }
            self.env.interfaces[interface]
                .methods
                .push(InterfaceMethod {
                    name: p.name.to_ascii_uppercase(),
                    original: p.name,
                    decl: p.decl,
                    safecall,
                });
            if self.accept(Token::End) {
                break;
            }
        }
        Some(self.env.interfaces[interface].ty)
    }

    pub(crate) fn add_interface(
        &mut self,
        name: &str,
        parent: Option<usize>,
        guid: [u8; 16],
    ) -> usize {
        let id = self.env.interfaces.len();
        let ty = self.add_type(name, BaseType::Interface, Kind::Interface(id));
        let def = InterfaceDef {
            original: name.to_string(),
            ty,
            parent,
            guid,
            methods: vec![],
        };
        self.env.interfaces.push(def);
        id
    }

    fn read_mode(&mut self) -> Mode {
        let mode = match self.token() {
            Token::Const => Mode::In,
            Token::Var => Mode::InOut,
            Token::Out => Mode::Out,
            _ => return Mode::In,
        };
        self.next();
        mode
    }

    /// `ReadTypeAddProcedure`.
    fn read_proc_type(&mut self, name: &str) -> Option<TypeId> {
        let is_function = self.is(Token::Function);
        self.next();
        let mut decl = Decl::default();
        if self.accept(Token::OpenRound) {
            while !self.is(Token::CloseRound) {
                let mode = self.read_mode();
                let mut names = vec![];
                loop {
                    if !self.is(Token::Identifier) {
                        return self.fail(Error::IdentifierExpected);
                    }
                    names.push(self.lex.original.clone());
                    self.next();
                    if !self.accept(Token::Comma) {
                        break;
                    }
                }
                self.expect(Token::Colon, Error::ColonExpected)?;
                let ty = Some(self.read_type_name()?);
                let pos = Position::default();
                decl.params.extend(names.into_iter().map(|name| ParamDecl {
                    name,
                    mode,
                    ty,
                    pos,
                }));
                if self.is(Token::CloseRound) {
                    break;
                }
                self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            }
            self.next();
        }
        if is_function {
            self.expect(Token::Colon, Error::ColonExpected)?;
            decl.result = Some(self.read_type_name()?);
        }
        Some(self.add_type(name, BaseType::ProcPtr, Kind::Proc { decl }))
    }

    fn read_type_name(&mut self) -> Option<TypeId> {
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let Some(ty) = self.env.find_type(&self.lex.text) else {
            return self.fail(Error::UnknownIdentifier(self.lex.original.clone()));
        };
        self.next();
        Some(ty)
    }

    /// `ParseMethodEx`: a prototype as the host registers it. With `untyped`, a
    /// parameter may have no type.
    pub(crate) fn read_prototype(
        &mut self,
        class: Option<&str>,
        untyped: bool,
    ) -> Option<Prototype> {
        let kind = self.token();
        match kind {
            Token::Function | Token::Procedure => {}
            Token::Constructor if class.is_some() => {}
            _ => return None,
        }
        self.next();
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let name = self.lex.original.clone();
        self.next();
        let mut decl = Decl::default();
        if self.accept(Token::OpenRound) {
            while !self.is(Token::CloseRound) {
                let mode = self.read_mode();
                let pos = self.pos();
                let mut names = vec![];
                loop {
                    if !self.is(Token::Identifier) {
                        return self.fail(Error::IdentifierExpected);
                    }
                    names.push(self.lex.original.clone());
                    self.next();
                    if !self.accept(Token::Comma) {
                        break;
                    }
                }
                let ty = if untyped && !self.is(Token::Colon) {
                    None
                } else {
                    self.expect(Token::Colon, Error::ColonExpected)?;
                    let ty = self.read_param_type()?;
                    self.next();
                    ty
                };
                decl.params.extend(names.into_iter().map(|name| ParamDecl {
                    name,
                    mode,
                    ty,
                    pos,
                }));
                if self.is(Token::CloseRound) {
                    break;
                }
                self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            }
            self.next();
        }
        match kind {
            Token::Function => {
                self.expect(Token::Colon, Error::ColonExpected)?;
                let Some(ty) = self.env.find_type(&self.lex.text) else {
                    return self.fail(Error::UnknownType(self.lex.text.clone()));
                };
                decl.result = Some(ty);
                self.next();
            }
            Token::Constructor => decl.result = class.and_then(|c| self.env.find_type(c)),
            _ => {}
        }
        Some(Prototype {
            name,
            decl,
            is_constructor: kind == Token::Constructor,
        })
    }

    /// The type of a parameter, with the last token of it still current.
    /// `Some(None)` is a parameter of any type.
    fn read_param_type(&mut self) -> Option<Option<TypeId>> {
        if self.is(Token::Const) {
            return Some(None);
        }
        let open_array = self.accept(Token::Array);
        if open_array {
            self.expect(Token::Of, Error::OfExpected)?;
            if self.is(Token::Const) {
                let any = self.env.base_type(BaseType::Pointer);
                return Some(Some(self.open_array("CONST", any)));
            }
        }
        let Some(ty) = self.env.find_type(&self.lex.text) else {
            return self.fail(Error::UnknownType(self.lex.text.clone()));
        };
        if !open_array {
            return Some(Some(ty));
        }
        let name = self.lex.text.clone();
        self.open_array_of(ty, &name).map(Some)
    }

    pub(crate) fn open_array(&mut self, suffix: &str, elem: TypeId) -> TypeId {
        let name = format!("!OPENARRAYOF{suffix}");
        self.env
            .find_type(&name)
            .unwrap_or_else(|| self.add_type(&name, BaseType::Array, Kind::Array { elem }))
    }

    pub(crate) fn open_array_of(&mut self, ty: TypeId, name: &str) -> Option<TypeId> {
        use BaseType::*;
        let (suffix, elem) = match self.env.base(ty) {
            U8 => ("U8", "Byte"),
            S8 => ("S8", "ShortInt"),
            U16 => ("U16", "Word"),
            S16 => ("S16", "SmallInt"),
            U32 => ("U32", "Cardinal"),
            S32 => ("S32", "LongInt"),
            Single => ("SINGLE", "Single"),
            Double => ("DOUBLE", "Double"),
            Extended => ("EXTENDED", "Extended"),
            // The original has it so: `string` is a UnicodeString.
            String => ("STRING", "String"),
            PChar => ("PCHAR", "PAnsiChar"),
            Variant | NotificationVariant => ("VARIANT", "Variant"),
            S64 => ("S64", "Int64"),
            U64 => ("U64", "UInt64"),
            Char => ("CHAR", "Char"),
            WideString => ("WIDESTRING", "WideString"),
            UnicodeString => ("UNICODESTRING", "UnicodeString"),
            WideChar => ("WIDECHAR", "WideChar"),
            Class => ("TOBJECT", "TObject"),
            Record => return Some(self.open_array(&format!("RECORD_{name}"), ty)),
            Enum => return Some(self.open_array(&format!("ENUM_{name}"), ty)),
            _ => return None,
        };
        let elem = self.env.find_type(elem)?;
        Some(self.open_array(suffix, elem))
    }

    // Attributes

    /// `ReadAttributes`: one attribute at most.
    pub(crate) fn read_attribute(&mut self) -> Option<Option<Attribute>> {
        if !self.is(Token::Less) {
            return Some(None);
        }
        self.next();
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let found = self
            .env
            .attributes
            .iter()
            .find(|a| a.eq_ignore_ascii_case(&self.lex.text));
        let Some(name) = found.cloned() else {
            return self.fail(Error::UnknownIdentifier(self.lex.original.clone()));
        };
        self.next();
        let pos = self.pos();
        self.expect(Token::OpenRound, Error::OpenRoundExpected)?;
        let value = self.read_constant()?;
        let string = self.env.base_type(BaseType::UnicodeString);
        if !self.env.is_compatible(value.ty, string, false) {
            return self.fail(Error::TypeMismatch);
        }
        self.expect(Token::CloseRound, Error::CloseRoundExpected)?;
        self.expect(Token::Greater, Error::UnclosedAttributes)?;
        Some(Some(Attribute { name, value, pos }))
    }
}

/// How many operators of one level may follow each other.
pub(crate) const MAX_CHAIN: u32 = 5000;

pub(crate) fn term_op(t: Token) -> Option<Bin> {
    Some(match t {
        Token::Multiply => Bin::Mul,
        Token::Divide => Bin::Div,
        Token::IntDiv => Bin::IntDiv,
        Token::Mod => Bin::Mod,
        Token::And => Bin::And,
        Token::Shl => Bin::Shl,
        Token::Shr => Bin::Shr,
        Token::As => Bin::As,
        _ => return None,
    })
}

pub(crate) fn simple_op(t: Token) -> Option<Bin> {
    Some(match t {
        Token::Plus => Bin::Add,
        Token::Minus => Bin::Sub,
        Token::Or => Bin::Or,
        Token::Xor => Bin::Xor,
        _ => return None,
    })
}

pub(crate) fn compare_op(t: Token) -> Option<Bin> {
    Some(match t {
        Token::GreaterEqual => Bin::Ge,
        Token::LessEqual => Bin::Le,
        Token::Greater => Bin::Gt,
        Token::Less => Bin::Lt,
        Token::Equal => Bin::Eq,
        Token::NotEqual => Bin::Ne,
        Token::In => Bin::In,
        Token::Is => Bin::Is,
        _ => return None,
    })
}

/// The number of a `#123` or `#$7F` token.
fn char_code(token: &str) -> u32 {
    let s = &token[1..];
    let v = match s.strip_prefix('$') {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => s.parse(),
    };
    v.unwrap_or(0)
}

/// `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}` as the bytes of a TGUID.
pub(crate) fn parse_guid(s: &str) -> Option<[u8; 16]> {
    let s = s.strip_prefix('{')?.strip_suffix('}')?;
    let parts: Vec<&str> = s.split('-').collect();
    if parts.iter().map(|p| p.len()).ne([8, 4, 4, 4, 12]) {
        return None;
    }
    let hex = parts.concat();
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    out[..4].reverse();
    out[4..6].reverse();
    out[6..8].reverse();
    Some(out)
}
