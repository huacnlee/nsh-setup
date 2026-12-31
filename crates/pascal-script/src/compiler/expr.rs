// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! The expression parser, after `ProcessSub` in `uPSCompiler.pas`.
//!
//! It builds a typed tree. Everything which the original finds wrong while it parses is an error
//! here at the same place; the rest comes up in `codegen`.

use super::{
    Compiler,
    consts::{Bin, Data, Value, round_real},
    lexer::Token,
    messages::{Error, Note, Position},
    parse::{MAX_CHAIN, compare_op, simple_op, term_op},
    types::{
        Access, ClassId, Decl, InterfaceId, Kind, MemberKind, MemberRef, TypeId, is_char,
        is_string, is_text, is_variant,
    },
};
use crate::{base::BaseType, builtins::Builtin, bytecode::Mode};

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub pos: Position,
    pub kind: NodeKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unary {
    Not,
    Minus,
    Cast,
}

#[derive(Clone, Debug)]
pub(crate) enum NodeKind {
    Const(Value),
    Nil,
    /// `@Proc`, with the index of the procedure.
    ProcPtr(usize),
    Array(Vec<Node>),
    Var(Var),
    /// A field of the record which a function gives.
    Field(Box<Node>, u32, TypeId),
    Call(Call),
    Bin(Bin, TypeId, Box<Node>, Box<Node>),
    Unary(Unary, TypeId, Box<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Root {
    Global(u32),
    Slot(i32),
}

#[derive(Clone, Debug)]
pub(crate) enum Index {
    Field(u32),
    Elem(u32),
    Value(Box<Node>),
}

/// A variable, or a part of one.
#[derive(Clone, Debug)]
pub(crate) struct Var {
    pub root: Root,
    /// The type of the root.
    pub ty: TypeId,
    pub path: Vec<(Index, TypeId)>,
}

impl Var {
    pub(crate) fn new(root: Root, ty: TypeId) -> Self {
        Var {
            root,
            ty,
            path: vec![],
        }
    }

    pub(crate) fn ty(&self) -> TypeId {
        self.path.last().map_or(self.ty, |p| p.1)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Callee {
    Script(usize),
    /// A registered function.
    Reg(usize),
    Constructor(ClassId, MemberRef),
    Method(MemberRef),
    Get(MemberRef),
    Set(MemberRef),
    Interface((InterfaceId, usize)),
    /// A cast between classes and interfaces.
    Cast(TypeId, TypeId),
    /// The value of a procedure pointer.
    Value(Box<Node>),
}

#[derive(Clone, Debug)]
pub(crate) struct Arg {
    /// Missing only while the place of `Self` is kept.
    pub value: Option<Node>,
    pub expected: Option<TypeId>,
    pub mode: Mode,
}

impl Arg {
    fn new(value: Node, expected: Option<TypeId>) -> Self {
        Arg {
            value: Some(value),
            expected,
            mode: Mode::In,
        }
    }

    fn empty() -> Self {
        Arg {
            value: None,
            expected: None,
            mode: Mode::In,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Call {
    pub callee: Callee,
    pub args: Vec<Arg>,
    pub result: Option<TypeId>,
    /// What the call itself gives, where that is not `result`.
    pub call_result: Option<TypeId>,
}

/// What `GetIdentifier` accepts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Any,
    Variable,
}

impl Node {
    pub(crate) fn new(pos: Position, kind: NodeKind) -> Self {
        Node { pos, kind }
    }

    pub(crate) fn is_var(&self) -> bool {
        matches!(self.kind, NodeKind::Var(_))
    }

    fn is_nil(&self) -> bool {
        matches!(self.kind, NodeKind::Nil)
    }

    pub(crate) fn as_const(&self) -> Option<&Value> {
        match &self.kind {
            NodeKind::Const(v) => Some(v),
            _ => None,
        }
    }
}

impl Compiler {
    /// `GetTypeNo`.
    pub(crate) fn type_of(&self, n: &Node) -> Option<TypeId> {
        match &n.kind {
            NodeKind::Const(v) => Some(v.ty),
            NodeKind::Nil | NodeKind::ProcPtr(_) => None,
            NodeKind::Array(_) => self.env.find_type("TVARIANTARRAY"),
            NodeKind::Var(v) => Some(v.ty()),
            NodeKind::Call(c) => c.result,
            NodeKind::Field(_, _, ty) | NodeKind::Bin(_, ty, ..) | NodeKind::Unary(_, ty, _) => {
                Some(*ty)
            }
        }
    }

    pub(crate) fn base_of(&self, n: &Node) -> Option<BaseType> {
        self.type_of(n).map(|t| self.env.base(t))
    }

    fn is_int_node(&self, n: &Node) -> bool {
        self.base_of(n).is_some_and(BaseType::is_int)
    }

    fn const_node(&self, value: Value) -> Node {
        Node::new(Position::default(), NodeKind::Const(value))
    }

    fn call(&self, pos: Position, callee: Callee, args: Vec<Arg>, result: Option<TypeId>) -> Node {
        Node::new(
            pos,
            NodeKind::Call(Call {
                callee,
                args,
                result,
                call_result: None,
            }),
        )
    }

    fn builtin(
        &mut self,
        pos: Position,
        builtin: Builtin,
        args: Vec<Arg>,
        result: Option<BaseType>,
    ) -> Node {
        let reg = self.builtin_proc(builtin);
        let result = result.map(|b| self.env.base_type(b));
        self.call(pos, Callee::Reg(reg), args, result)
    }

    // Everything which can follow a value

    /// Reads all the parts which follow a value: indexes, fields, members and
    /// parameters.
    fn suffixes(&mut self, mut x: Node) -> Option<Node> {
        loop {
            let before = self.pos().offset;
            if let NodeKind::Var(Var {
                root: Root::Global(g),
                ..
            }) = x.kind
            {
                x = self.check_notification_variant(x, g)?;
            }
            x = self.check_further(x, false)?.0;
            x = self.check_class(x, false)?.0;
            x = self.check_interface(x)?;
            x = self.check_proc_call(x)?;
            x = self.check_class_array_property(x)?;
            if self.pos().offset == before {
                return Some(x);
            }
        }
    }

    fn check_notification_variant(&mut self, x: Node, global: u32) -> Option<Node> {
        if self.base_of(&x) != Some(BaseType::NotificationVariant) {
            return Some(x);
        }
        let name = self.vars[global as usize].original.encode_utf16().collect();
        let string = self.env.base_type(BaseType::UnicodeString);
        let name = self.const_node(Value {
            ty: string,
            data: Data::Wide(name),
        });
        let mut args = vec![Arg::new(name, Some(string))];
        let pos = self.pos();
        if !self.accept(Token::Assignment) {
            let result = Some(BaseType::Variant);
            return Some(self.builtin(pos, Builtin::NotificationVariantGet, args, result));
        }
        let value = self.calc()?;
        let variant = self.env.base_type(BaseType::Variant);
        args.push(Arg::new(value, Some(variant)));
        Some(self.builtin(pos, Builtin::NotificationVariantSet, args, None))
    }

    fn check_proc_call(&mut self, x: Node) -> Option<Node> {
        if !matches!(self.token(), Token::Dereference | Token::OpenRound) {
            return Some(x);
        }
        let ty = self.type_of(&x);
        let Some(Kind::Proc { decl }) = ty.map(|t| self.env.get(t).kind.clone()) else {
            return self.fail(Error::TypeMismatch);
        };
        self.accept(Token::Dereference);
        let mut args = vec![];
        self.read_parameters(false, &mut args)?;
        self.validate_parameters(&mut args, &decl)?;
        Some(self.call(
            Position::default(),
            Callee::Value(Box::new(x)),
            args,
            decl.result,
        ))
    }

    /// `CheckFurther`: indexes and fields of records. With `implicit`, this is
    /// a look into the record of a `with`, and the flag which comes back says
    /// whether the name is there.
    fn check_further(&mut self, mut x: Node, mut implicit: bool) -> Option<(Node, bool)> {
        let mut found = false;
        let Some(mut u) = self.type_of(&x) else {
            return Some((x, false));
        };
        loop {
            let base = self.env.base(u);
            if matches!(
                base,
                BaseType::Class | BaseType::Interface | BaseType::NotificationVariant
            ) {
                break;
            }
            if self.is(Token::OpenBlock) {
                if is_string(base) || base == BaseType::Variant {
                    x = self.string_index(x, u)?;
                    found = true;
                    break;
                }
                let elem = self.env.elem(u);
                let (Some(elem), NodeKind::Var(var)) = (elem, &mut x.kind) else {
                    return self.fail(Error::SemicolonExpected);
                };
                self.next();
                let index = self.calc()?;
                if !self.is_int_node(&index) {
                    return self.fail(Error::TypeMismatch);
                }
                let start = match self.env.get(u).kind {
                    Kind::StaticArray { start, .. } => Some(start),
                    _ => None,
                };
                let index = match (index.as_const().and_then(Value::as_int), start) {
                    (Some(i), start) => {
                        Index::Elem((i as i32).wrapping_sub(start.unwrap_or(0)) as u32)
                    }
                    (None, Some(start)) => {
                        let s32 = self.env.base_type(BaseType::S32);
                        let start = self.const_node(Value::int(s32, start as i64));
                        Index::Value(Box::new(Node::new(
                            Position::default(),
                            NodeKind::Bin(Bin::Sub, s32, Box::new(index), Box::new(start)),
                        )))
                    }
                    (None, None) => Index::Value(Box::new(index)),
                };
                u = self.env.resolve(elem);
                var.path.push((index, u));
                found = true;
                self.expect(Token::CloseBlock, Error::CloseBlockExpected)?;
            } else if (self.is(Token::Period) || implicit) && base != BaseType::Variant {
                if !implicit {
                    self.next();
                }
                let Kind::Record { fields } = &self.env.get(u).kind else {
                    return self.fail(Error::SemicolonExpected);
                };
                let field = fields.iter().position(|f| f.name == self.lex.text);
                let Some(field) = field else {
                    if implicit {
                        break;
                    }
                    return self.fail(Error::UnknownIdentifier(self.lex.text.clone()));
                };
                let ty = self.env.resolve(fields[field].ty);
                let field = field as u32;
                implicit = false;
                found = true;
                u = ty;
                match &mut x.kind {
                    NodeKind::Var(var) => {
                        self.next();
                        var.path.push((Index::Field(field), ty));
                    }
                    NodeKind::Call(call) if !matches!(call.callee, Callee::Value(_)) => {
                        self.next();
                        x = Node::new(Position::default(), NodeKind::Field(Box::new(x), field, ty));
                    }
                    _ => return self.fail(Error::VariableExpected),
                }
            } else {
                break;
            }
        }
        Some((x, found))
    }

    /// One character of a string, or an element of an array in a Variant.
    fn string_index(&mut self, x: Node, u: TypeId) -> Option<Node> {
        self.next();
        let index = self.calc()?;
        if !self.is_int_node(&index) {
            return self.fail(Error::TypeMismatch);
        }
        self.next();
        let base = self.env.base(u);
        let (get, set, result) = match base {
            BaseType::Variant => (
                Builtin::VarArrayGet,
                Builtin::VarArraySet,
                BaseType::Variant,
            ),
            BaseType::String => (Builtin::StrGet, Builtin::StrSet, BaseType::Char),
            _ => (Builtin::WStrGet, Builtin::WStrSet, BaseType::WideChar),
        };
        let pos = self.pos();
        let index_ty = self.type_of(&index);
        let is_var = x.is_var();
        let mut var = Arg::new(x, Some(u));
        if is_var {
            var.mode = Mode::InOut;
        }
        if !self.is(Token::Assignment) {
            return Some(self.builtin(
                pos,
                get,
                vec![var, Arg::new(index, index_ty)],
                Some(result),
            ));
        }
        if !is_var {
            return self.fail(Error::VariableExpected);
        }
        self.next();
        let value = self.calc()?;
        let mut expected = self.type_of(&value);
        if base == BaseType::Variant {
            expected = Some(u);
        } else if !self.base_of(&value).is_some_and(is_char) {
            return self.fail(Error::TypeMismatch);
        }
        let args = vec![Arg::new(value, expected), Arg::new(index, index_ty), var];
        Some(self.builtin(pos, set, args, None))
    }

    /// The part of a property which is the same for a named and a default one:
    /// an assignment, or else reading it. The arguments have a place for the
    /// object.
    fn property(
        &mut self,
        pos: Position,
        object: Node,
        member: MemberRef,
        mut args: Vec<Arg>,
    ) -> Option<Node> {
        let ty = self.type_of(&object);
        args[0] = Arg::new(object, ty);
        let def = self.env.member(member);
        let result = def.decl.result;
        let MemberKind::Property(access) = def.kind else {
            return None;
        };
        if self.accept(Token::Assignment) {
            let value = self.calc()?;
            args.push(Arg::new(value, result));
            if access == Access::Read {
                return self.fail(Error::ReadOnlyProperty);
            }
            return Some(self.call(pos, Callee::Set(member), args, None));
        }
        if access == Access::Write {
            return self.fail(Error::WriteOnlyProperty);
        }
        Some(self.call(pos, Callee::Get(member), args, result))
    }

    /// `CheckClassArrayProperty`: the default property.
    fn check_class_array_property(&mut self, x: Node) -> Option<Node> {
        let Some(class) = self.type_of(&x).and_then(|t| self.env.class_of(t)) else {
            return Some(x);
        };
        if !self.is(Token::OpenBlock) {
            return Some(x);
        }
        let Some(member) = self.env.default_property(class) else {
            return self.fail(Error::PeriodExpected);
        };
        let decl = self.env.member(member).decl.clone();
        let mut args = vec![Arg::empty()];
        self.read_parameters(true, &mut args)?;
        self.validate_parameters(&mut args, &decl)?;
        self.property(Position::default(), x, member, args)
    }

    /// `CheckClass`: the members of an object.
    fn check_class(&mut self, mut x: Node, mut implicit: bool) -> Option<(Node, bool)> {
        let mut found = false;
        while let Some(class) = self.type_of(&x).and_then(|t| self.env.class_of(t)) {
            if !implicit && !self.is(Token::Period) {
                break;
            }
            if !implicit {
                self.next();
            }
            if !self.is(Token::Identifier) {
                if implicit {
                    break;
                }
                return self.fail(Error::IdentifierExpected);
            }
            let name = self.lex.text.clone();
            if let Some(member) = self.env.find_method(class, &name) {
                self.next();
                let decl = self.env.member(member).decl.clone();
                x = self.read_proc_parameters(Callee::Method(member), &decl, Some(x))?;
            } else if let Some(member) = self.env.find_property(class, &name) {
                self.next();
                let pos = self.pos();
                let decl = self.env.member(member).decl.clone();
                let mut args = vec![Arg::empty()];
                if !decl.params.is_empty() {
                    self.read_parameters(true, &mut args)?;
                    self.validate_parameters(&mut args, &decl)?;
                }
                x = self.property(pos, x, member, args)?;
            } else {
                if implicit {
                    break;
                }
                return self.fail(Error::UnknownIdentifier(name));
            }
            implicit = false;
            found = true;
        }
        Some((x, found))
    }

    /// `CheckIntf`: the methods of an interface, and late binding.
    fn check_interface(&mut self, mut x: Node) -> Option<Node> {
        while self.is(Token::Period) {
            let Some(ty) = self.type_of(&x) else { break };
            let interface = self.env.interface_of(ty);
            if interface.is_none() && !is_variant(self.env.base(ty)) {
                break;
            }
            self.next();
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let Some(interface) = interface else {
                let name = self.lex.original.clone();
                self.next();
                return self.read_dispatch_parameters(&name, x);
            };
            let name = self.lex.text.clone();
            let Some(method) = self.env.find_interface_method(interface, &name) else {
                return self.fail(Error::UnknownIdentifier(name));
            };
            self.next();
            let decl = self.env.interfaces[method.0].methods[method.1].decl.clone();
            x = self.read_proc_parameters(Callee::Interface(method), &decl, Some(x))?;
        }
        Some(x)
    }

    // Parameters

    /// `ReadParameters`.
    fn read_parameters(&mut self, is_property: bool, args: &mut Vec<Arg>) -> Option<()> {
        let (open, close) = if is_property {
            (Token::OpenBlock, Token::CloseBlock)
        } else {
            (Token::OpenRound, Token::CloseRound)
        };
        if !self.accept(open) || self.accept(close) {
            return Some(());
        }
        loop {
            let mut value = self.calc()?;
            value.pos = self.pos();
            args.push(Arg::new(value, None));
            if self.accept(close) {
                return Some(());
            }
            self.expect(Token::Comma, Error::CommaExpected)?;
        }
    }

    /// `ValidateParameters`.
    fn validate_parameters(&mut self, args: &mut [Arg], decl: &Decl) -> Option<()> {
        let mut c = 0;
        for param in &decl.params {
            while args.get(c).is_some_and(|a| a.value.is_none()) {
                c += 1;
            }
            let Some(Arg {
                value: Some(value), ..
            }) = args.get(c)
            else {
                return self.fail(Error::InvalidNumberOfParameters);
            };
            let mut expected = param.ty.map(|t| self.env.resolve(t));
            if param.mode != Mode::In {
                let own = match value.kind {
                    NodeKind::Var(ref v) => v.ty(),
                    _ => return self.fail_at(value.pos, Error::VariableExpected),
                };
                let base = self.env.base(own);
                match expected {
                    // As in the original, no character has a type that fits here.
                    None => {
                        expected = Some(match base {
                            BaseType::Char => self.env.base_type(BaseType::String),
                            BaseType::WideChar => self.env.base_type(BaseType::UnicodeString),
                            _ => own,
                        });
                    }
                    Some(t) if t == self.env.any_string => {
                        expected = Some(match base {
                            BaseType::Char => self.env.base_type(BaseType::String),
                            BaseType::WideChar => self.env.base_type(BaseType::UnicodeString),
                            _ if is_string(base) => own,
                            _ => return self.fail(Error::TypeMismatch),
                        });
                    }
                    Some(t) if self.env.base(t) == BaseType::Array && base == BaseType::Array => {
                        let same = match (self.env.elem(own), self.env.elem(t)) {
                            (Some(a), Some(b)) => self.env.resolve(a) == self.env.resolve(b),
                            _ => false,
                        };
                        if !same {
                            return self.fail(Error::TypeMismatch);
                        }
                    }
                    Some(t) if self.env.is_var_incompatible(t, own) => {
                        return self.fail(Error::TypeMismatch);
                    }
                    Some(_) => {}
                }
            }
            args[c].expected = expected;
            args[c].mode = param.mode;
            c += 1;
        }
        if args.iter().skip(c).any(|a| a.value.is_some()) {
            return self.fail(Error::InvalidNumberOfParameters);
        }
        Some(())
    }

    /// `ReadProcParameters`.
    pub(crate) fn read_proc_parameters(
        &mut self,
        callee: Callee,
        decl: &Decl,
        object: Option<Node>,
    ) -> Option<Node> {
        let pos = self.pos();
        let mut args = vec![];
        if object.is_some() {
            args.push(Arg::empty());
        }
        self.read_parameters(false, &mut args)?;
        self.validate_parameters(&mut args, decl)?;
        let mut call = Call {
            callee,
            args,
            result: decl.result,
            call_result: None,
        };
        self.resolve_any_string(&mut call);
        if let Some(object) = object {
            let ty = self.type_of(&object);
            call.args[0] = Arg::new(object, ty);
        }
        Some(Node::new(pos, NodeKind::Call(call)))
    }

    /// `ResolveAnyStringResultType`: a function which gives the kind of string
    /// that it is given.
    fn resolve_any_string(&mut self, call: &mut Call) {
        let any = Some(self.env.any_string);
        if call.result != any {
            return;
        }
        let arg = call
            .args
            .iter_mut()
            .rfind(|a| a.mode != Mode::Out && a.expected == any);
        let Some(arg) = arg else { return };
        let ty = arg.value.as_ref().and_then(|v| self.type_of(v));
        let Some(mut ty) = ty else { return };
        ty = match self.env.base(ty) {
            BaseType::Char => self.env.base_type(BaseType::String),
            BaseType::WideChar => self.env.base_type(BaseType::UnicodeString),
            _ => ty,
        };
        let base = self.env.base(ty);
        if is_string(base) {
            arg.expected = Some(ty);
            call.result = Some(ty);
        } else if base == BaseType::Variant {
            arg.expected = Some(ty);
            call.call_result = Some(ty);
            call.result = Some(self.env.base_type(BaseType::UnicodeString));
        }
    }

    /// `ReadIDispatchParameters`: a call by the name alone.
    fn read_dispatch_parameters(&mut self, name: &str, object: Node) -> Option<Node> {
        let result = self.type_of(&object);
        let mut args = vec![];
        self.read_parameters(self.is(Token::OpenBlock), &mut args)?;
        let set = self.accept(Token::Assignment);
        if set {
            let value = self.calc()?;
            args.push(Arg::new(value, None));
        }
        let pos = self.pos();
        let bool_type = self.env.bool_type;
        let string = self.env.base_type(BaseType::String);
        let name = self.const_node(Value {
            ty: string,
            data: Data::Ansi(crate::text::wide_to_ansi(&crate::text::wide(name))),
        });
        let set = self.const_node(Value::int(bool_type, set as i64));
        let items = args.into_iter().filter_map(|a| a.value).collect();
        let items = Node::new(Position::default(), NodeKind::Array(items));
        let dispatch = self.env.find_type("IDISPATCH");
        let array = self.variant_array();
        let args = vec![
            Arg::new(object, dispatch),
            Arg::new(set, Some(bool_type)),
            Arg::new(name, Some(string)),
            Arg::new(items, Some(array)),
        ];
        let reg = self.builtin_proc(Builtin::IdispatchInvoke);
        Some(self.call(pos, Callee::Reg(reg), args, result))
    }

    // Names

    /// `CheckClassType`: a cast, a constructor, or the type as a value.
    fn check_class_type(&mut self, ty: TypeId) -> Option<Node> {
        let class_like = |b| matches!(b, BaseType::Class | BaseType::Interface);
        let base = self.env.base(ty);
        if self.accept(Token::OpenRound) {
            let value = self.calc()?;
            if !self.is(Token::CloseRound) {
                return self.fail(Error::CloseRoundExpected);
            }
            let from = self.type_of(&value);
            if let Some(from) = from
                && class_like(base)
                && class_like(self.env.base(from))
                && from != ty
            {
                if self.env.base(from) == BaseType::Interface && base != BaseType::Interface {
                    return self.fail(Error::TypeMismatch);
                }
                self.next();
                let args = vec![Arg::new(value, Some(from))];
                return Some(self.call(
                    Position::default(),
                    Callee::Cast(from, ty),
                    args,
                    Some(ty),
                ));
            }
            if !from.is_some_and(|from| self.env.is_compatible(ty, from, true)) {
                return self.fail(Error::TypeMismatch);
            }
            self.next();
            return Some(Node::new(
                self.pos(),
                NodeKind::Unary(Unary::Cast, ty, Box::new(value)),
            ));
        }
        if !self.is(Token::Period) {
            let value = Value {
                ty: self.env.base_type(BaseType::Type),
                data: Data::Type(ty),
            };
            return Some(Node::new(self.pos(), NodeKind::Const(value)));
        }
        let Some(class) = self.env.class_of(ty) else {
            return self.fail(Error::ClassTypeExpected);
        };
        self.next();
        let Some(member) = self.env.find_constructor(class, &self.lex.text) else {
            return self.fail(Error::UnknownIdentifier(self.lex.original.clone()));
        };
        self.next();
        if self.env.classes[member.0].is_abstract {
            self.note(self.pos(), Note::AbstractClass);
        }
        let decl = self.env.member(member).decl.clone();
        let mut call =
            self.read_proc_parameters(Callee::Constructor(class, member), &decl, None)?;
        if let NodeKind::Call(call) = &mut call.kind {
            call.result = Some(ty);
        }
        Some(call)
    }

    /// `GetIdentifier`.
    pub(crate) fn get_identifier(&mut self, wanted: Wanted) -> Option<Node> {
        self.nested(|c| c.get_identifier_inner(wanted))
    }

    fn variable(&mut self, pos: Position, root: Root, ty: TypeId) -> Option<Node> {
        let ty = self.env.resolve(ty);
        self.next();
        self.suffixes(Node::new(pos, NodeKind::Var(Var::new(root, ty))))
    }

    fn get_identifier_inner(&mut self, wanted: Wanted) -> Option<Node> {
        let name = self.lex.text.clone();
        let original = self.lex.original.clone();
        let pos = self.pos();
        if wanted != Wanted::Variable {
            for i in (0..self.with.len()).rev() {
                let (slot, ty) = self.with[i];
                let x = Node::new(pos, NodeKind::Var(Var::new(Root::Slot(slot), ty)));
                let (mut x, mut found) = self.check_further(x, true)?;
                if !found {
                    (x, found) = self.check_class(x, true)?;
                }
                if found {
                    return self.suffixes(x);
                }
            }
        }
        let current = self.current();
        if name == "RESULT" {
            let Some(ty) = current.decl.result else {
                return self.fail(Error::UnknownIdentifier(original));
            };
            self.current_mut().result_used = true;
            return self.variable(pos, Root::Slot(0), ty);
        }
        let param = current
            .decl
            .params
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&name));
        if let Some(i) = param {
            let ty = current.decl.params[i].ty.unwrap_or_default();
            return self.variable(pos, Root::Slot(-1 - i as i32), ty);
        }
        if let Some(i) = current.vars.iter().position(|v| v.name == name) {
            let ty = current.vars[i].ty;
            let slot = i as i32 + current.decl.result.is_some() as i32;
            self.current_mut().vars[i].used = true;
            return self.variable(pos, Root::Slot(slot), ty);
        }
        if let Some(&i) = self.var_names.get(&name) {
            self.vars[i].used = true;
            let ty = self.vars[i].ty;
            return self.variable(pos, Root::Global(i as u32), ty);
        }
        let variable_expected = wanted == Wanted::Variable;
        if let Some(ty) = self.env.find_type(&name) {
            if variable_expected {
                return self.fail(Error::VariableExpected);
            }
            self.next();
            let x = self.check_class_type(ty)?;
            return self.suffixes(x);
        }
        if let Some(callee) = self.find_proc(&name) {
            if variable_expected {
                return self.fail(Error::VariableExpected);
            }
            self.next();
            let decl = match callee {
                Callee::Script(p) => self.script(p).decl.clone(),
                Callee::Reg(r) => self.env.procs[r].decl.clone(),
                _ => return None,
            };
            let mut x = self.read_proc_parameters(callee, &decl, None)?;
            x.pos = self.pos();
            return self.suffixes(x);
        }
        if let Some(value) = self.env.find_const(&name).cloned() {
            if variable_expected {
                return self.fail(Error::VariableExpected);
            }
            self.next();
            let x = Node::new(self.pos(), NodeKind::Const(value));
            return self.suffixes(x);
        }
        self.fail(Error::UnknownIdentifier(original))
    }

    // Expressions

    /// `calc`: a whole expression.
    pub(crate) fn calc(&mut self) -> Option<Node> {
        self.nested(|c| {
            let x = c.read_expression()?;
            let x = c.suffixes(x)?;
            c.fold(x)
        })
    }

    fn read_list(&mut self) -> Option<Node> {
        self.next();
        let pos = self.pos();
        let mut items = vec![];
        if !self.is(Token::CloseBlock) {
            loop {
                let item = self.nested(Self::read_expression)?;
                items.push(self.fold(item)?);
                if self.is(Token::CloseBlock) {
                    break;
                }
                self.expect(Token::Comma, Error::CloseBlockExpected)?;
            }
        }
        self.next();
        Some(Node::new(pos, NodeKind::Array(items)))
    }

    fn read_factor(&mut self) -> Option<Node> {
        let unary = |c: &Self, op, x: Node| {
            // A node without a type (`not nil`) cannot be anything.
            let ty = c.type_of(&x);
            ty.map(|ty| Node::new(c.pos(), NodeKind::Unary(op, ty, Box::new(x))))
        };
        match self.token() {
            Token::OpenBlock => self.read_list(),
            Token::Not => {
                self.next();
                let x = self.nested(Self::read_factor)?;
                match unary(self, Unary::Not, x) {
                    Some(x) => Some(x),
                    None => self.fail(Error::TypeMismatch),
                }
            }
            Token::Plus => {
                self.next();
                self.nested(Self::read_term)
            }
            Token::Minus => {
                self.next();
                if matches!(self.token(), Token::HexInt | Token::Integer) {
                    let pos = self.pos();
                    return Some(Node::new(pos, NodeKind::Const(self.read_integer(true))));
                }
                let x = self.nested(Self::read_term)?;
                match unary(self, Unary::Minus, x) {
                    Some(x) => Some(x),
                    None => self.fail(Error::TypeMismatch),
                }
            }
            Token::Nil => {
                self.next();
                Some(Node::new(self.pos(), NodeKind::Nil))
            }
            Token::AddressOf => {
                self.next();
                if !self.is(Token::Identifier) {
                    return self.fail(Error::IdentifierExpected);
                }
                let pos = self.pos();
                let name = self.lex.text.clone();
                let Some(Callee::Script(p)) = self.find_proc(&name) else {
                    return self.fail(Error::UnknownIdentifier(self.lex.original.clone()));
                };
                self.next();
                Some(Node::new(pos, NodeKind::ProcPtr(p)))
            }
            Token::OpenRound => {
                self.next();
                let x = self.nested(Self::read_expression)?;
                self.expect(Token::CloseRound, Error::CloseRoundExpected)?;
                Some(x)
            }
            Token::Char | Token::String => {
                let pos = self.pos();
                Some(Node::new(pos, NodeKind::Const(self.read_string()?)))
            }
            Token::HexInt | Token::Integer => {
                let pos = self.pos();
                Some(Node::new(pos, NodeKind::Const(self.read_integer(false))))
            }
            Token::Real => {
                let pos = self.pos();
                Some(Node::new(pos, NodeKind::Const(self.read_real())))
            }
            Token::Ord | Token::Chr => {
                let ord = self.is(Token::Ord);
                self.next();
                self.expect(Token::OpenRound, Error::OpenRoundExpected)?;
                let x = self.nested(Self::read_expression)?;
                if !self.is(Token::CloseRound) {
                    return self.fail(Error::CloseRoundExpected);
                }
                let ok = self
                    .base_of(&x)
                    .is_some_and(|b| b.is_int() || ord && (is_char(b) || b == BaseType::Enum));
                if !ok {
                    return self.fail(Error::TypeMismatch);
                }
                let to = if ord {
                    BaseType::U64
                } else {
                    BaseType::WideChar
                };
                let ty = self.env.base_type(to);
                let x = Node::new(self.pos(), NodeKind::Unary(Unary::Cast, ty, Box::new(x)));
                self.next();
                Some(x)
            }
            Token::Identifier => match self.lex.text.as_str() {
                "SUCC" => self.read_succ(Bin::Add),
                "PRED" => self.read_succ(Bin::Sub),
                "ASSIGNED" => self.read_assigned(),
                _ => self.get_identifier(Wanted::Any),
            },
            _ => self.fail(Error::Syntax),
        }
    }

    fn read_succ(&mut self, op: Bin) -> Option<Node> {
        self.next();
        self.expect(Token::OpenRound, Error::OpenRoundExpected)?;
        let x = self.nested(Self::read_expression)?;
        let ty = self.type_of(&x);
        let Some(ty) = ty.filter(|&t| {
            let b = self.env.base(t);
            b.is_int() || b == BaseType::Enum
        }) else {
            return self.fail(Error::TypeMismatch);
        };
        if !self.is(Token::CloseRound) {
            return self.fail(Error::CloseRoundExpected);
        }
        let s32 = self.env.base_type(BaseType::S32);
        let one = self.const_node(Value::int(s32, 1));
        let x = Node::new(
            self.pos(),
            NodeKind::Bin(op, ty, Box::new(x), Box::new(one)),
        );
        self.next();
        Some(x)
    }

    fn read_assigned(&mut self) -> Option<Node> {
        self.next();
        self.expect(Token::OpenRound, Error::OpenRoundExpected)?;
        let x = self.get_identifier(Wanted::Any)?;
        let ok = self.base_of(&x).is_some_and(|b| {
            matches!(b, BaseType::Class | BaseType::Interface | BaseType::PChar) || is_string(b)
        });
        if !ok {
            return self.fail(Error::TypeMismatch);
        }
        self.expect(Token::CloseRound, Error::CloseRoundExpected)?;
        let ty = self.type_of(&x);
        let reg = self.builtin_proc(Builtin::Assigned);
        let result = Some(self.env.bool_type);
        Some(self.call(
            Position::default(),
            Callee::Reg(reg),
            vec![Arg::new(x, ty)],
            result,
        ))
    }

    fn read_chain(
        &mut self,
        part: fn(&mut Self) -> Option<Node>,
        op: fn(Token) -> Option<Bin>,
    ) -> Option<Node> {
        let mut left = part(self)?;
        let mut count = 0;
        while let Some(op) = op(self.token()) {
            count += 1;
            if count > MAX_CHAIN {
                return self.fail(Error::Internal("Expression too long".into()));
            }
            self.next();
            let right = part(self)?;
            let pos = self.pos();
            let Some(ty) = self.result_type(&left, &right, op) else {
                return self.fail(Error::TypeMismatch);
            };
            left = Node::new(pos, NodeKind::Bin(op, ty, Box::new(left), Box::new(right)));
        }
        Some(left)
    }

    fn read_term(&mut self) -> Option<Node> {
        self.read_chain(Self::read_factor, term_op)
    }

    fn read_simple_expression(&mut self) -> Option<Node> {
        self.read_chain(Self::read_term, simple_op)
    }

    fn read_expression(&mut self) -> Option<Node> {
        self.read_chain(Self::read_simple_expression, compare_op)
    }

    /// `GetResultType`.
    fn result_type(&mut self, p1: &Node, p2: &Node, op: Bin) -> Option<TypeId> {
        use BaseType::*;
        let boolean = Some(self.env.bool_type);
        let (t1, t2) = match (self.type_of(p1), self.type_of(p2)) {
            (Some(a), Some(b)) => (a, b),
            (Some(t), None) | (None, Some(t)) => {
                let nil = if self.type_of(p1).is_none() { p1 } else { p2 };
                let b = self.env.base(t);
                let ok = nil.is_nil()
                    && (is_string(b) || matches!(b, PChar | Class | Interface | ProcPtr));
                return boolean.filter(|_| ok);
            }
            (None, None) => return None,
        };
        let (b1, b2) = (self.env.base(t1), self.env.base(t2));
        let (v1, v2) = (is_variant(b1), is_variant(b2));
        let array = self.env.find_type("TVARIANTARRAY");
        let (a1, a2) = (Some(t1) == array, Some(t2) == array);
        // The variant of the two, if the other one can be calculated with it.
        let variant = |other: &dyn Fn(BaseType) -> bool| {
            if v1 && (v2 || other(b2)) {
                Some(t1)
            } else if v2 && other(b1) {
                Some(t2)
            } else {
                None
            }
        };
        let numbers = || {
            if b1.is_int() && b2.is_int() {
                Some(t1)
            } else if b1.is_int_real() && b2.is_int_real() {
                Some(if b1.is_real() { t1 } else { t2 })
            } else {
                None
            }
        };
        let sets = || {
            if b1 == Set && (t1 == t2 || a2) {
                Some(t1)
            } else if b2 == Set && a1 {
                Some(t2)
            } else {
                None
            }
        };
        let simple_text = |b: BaseType| b.is_int_real() || matches!(b, String | PChar | Char);
        // `PAnsiChar` cannot be compared.
        let comparable_text = |b| is_text(b) && b != PChar;
        match op {
            Bin::Add => {
                if let Some(t) = variant(&|b| is_text(b) || b.is_int_real()) {
                    return Some(t);
                }
                if let Some(t) = sets().or_else(numbers) {
                    return Some(t);
                }
                let ansi = |b| matches!(b, PChar | String | Char);
                if ansi(b1) && ansi(b2) {
                    Some(self.env.base_type(String))
                } else if is_text(b1) && is_text(b2) {
                    Some(self.env.base_type(UnicodeString))
                } else {
                    None
                }
            }
            Bin::Sub | Bin::Mul | Bin::Div | Bin::IntDiv => variant(&BaseType::is_int_real)
                .or_else(|| {
                    if matches!(op, Bin::Sub | Bin::Mul) {
                        sets()
                    } else {
                        None
                    }
                })
                .or_else(numbers),
            Bin::Mod | Bin::Shl | Bin::Shr => {
                variant(&BaseType::is_int).or_else(|| (b1.is_int() && b2.is_int()).then_some(t1))
            }
            Bin::And | Bin::Or | Bin::Xor => {
                let r = variant(&BaseType::is_int)
                    .or_else(|| (b1.is_int() && b2.is_int()).then_some(t1));
                if r.is_some() {
                    return r;
                }
                if !(self.env.is_boolean(t1) && (t1 == t2 || v2)) {
                    return None;
                }
                self.boolean_warnings(p1, p2, op);
                Some(t1)
            }
            Bin::Ge | Bin::Le | Bin::Gt | Bin::Lt => {
                let ok = v1
                    || v2
                    || b1 == Set && t1 == t2 && matches!(op, Bin::Ge | Bin::Le)
                    || b1.is_int_real() && b2.is_int_real()
                    || comparable_text(b1) && comparable_text(b2);
                boolean.filter(|_| ok)
            }
            Bin::Eq | Bin::Ne => {
                let ok = v1
                    || v2
                    || t1 == t2
                    || variant(&simple_text).is_some()
                    || b1.is_int_real() && b2.is_int_real()
                    || comparable_text(b1) && comparable_text(b2)
                    || sets().is_some()
                    || b1 == Class && b2 == Class;
                boolean.filter(|_| ok)
            }
            Bin::In => {
                let elem = self.env.set_elem(t2).map(|e| self.env.resolve(e));
                let ok = a2
                    || elem.is_some_and(|e| e == t1 || self.env.base(e) == Char && b1 == WideChar);
                boolean.filter(|_| ok)
            }
            Bin::Is => boolean.filter(|_| b2 == Type),
            Bin::As => match p2.as_const() {
                Some(Value {
                    data: Data::Type(t),
                    ..
                }) => Some(self.env.resolve(*t)),
                _ => None,
            },
        }
    }

    fn boolean_warnings(&mut self, p1: &Node, p2: &Node, op: Bin) {
        let (value, pos, first) = match (p1.as_const(), p2.as_const()) {
            (Some(v), _) => (v, p1.pos, true),
            (None, Some(v)) => (v, p2.pos, false),
            _ => return,
        };
        let value = value.as_int().unwrap_or(0) as u8 != 0;
        let note = match (op, value) {
            (Bin::And, true) => Note::IsNotNeeded(if first {
                "\"True and\""
            } else {
                "\"and True\""
            }),
            (Bin::And, false) => Note::CalculationAlwaysEvaluatesTo("False"),
            (Bin::Or, true) => Note::CalculationAlwaysEvaluatesTo("True"),
            (Bin::Or, false) => Note::IsNotNeeded(if first {
                "\"False or\""
            } else {
                "\"or False\""
            }),
            _ => return,
        };
        let pos = if op == Bin::And && value && pos.offset == 0 {
            self.pos()
        } else {
            pos
        };
        self.note(pos, note);
    }

    // Constants

    /// `TryEvalConst`: calculates what is constant.
    fn fold(&mut self, x: Node) -> Option<Node> {
        let pos = x.pos;
        let kind = match x.kind {
            NodeKind::Bin(op, ty, a, b) => {
                let (a, b) = (self.fold(*a)?, self.fold(*b)?);
                match (a.as_const(), b.as_const()) {
                    (Some(x), Some(y)) => {
                        let (x, y) = (x.clone(), y.clone());
                        NodeKind::Const(self.const_bin(&x, &y, op, pos)?)
                    }
                    _ => NodeKind::Bin(op, ty, Box::new(a), Box::new(b)),
                }
            }
            NodeKind::Unary(op, ty, x) => {
                let x = self.fold(*x)?;
                let Node {
                    pos: inner,
                    kind: NodeKind::Const(v),
                } = x
                else {
                    return Some(Node::new(pos, NodeKind::Unary(op, ty, Box::new(x))));
                };
                match op {
                    // The original keeps the node of the operand.
                    Unary::Not => {
                        return Some(Node::new(inner, NodeKind::Const(self.const_not(v)?)));
                    }
                    Unary::Minus => {
                        return Some(Node::new(inner, NodeKind::Const(self.const_minus(v)?)));
                    }
                    Unary::Cast => NodeKind::Const(self.const_cast(v, ty)?),
                }
            }
            kind => kind,
        };
        Some(Node::new(pos, kind))
    }

    fn const_cast(&mut self, v: Value, ty: TypeId) -> Option<Value> {
        let (from, to) = (self.env.base(v.ty), self.env.base(ty));
        let data = match v.data {
            Data::Int(i) if to.is_int() || to == BaseType::Enum || is_char(to) => {
                Data::Int(to.truncate(i))
            }
            Data::Int(i) if to.is_real() && !is_char(from) => {
                let r = if from == BaseType::U64 {
                    i as u64 as f64
                } else {
                    i as f64
                };
                Data::Real(round_real(to, r))
            }
            Data::Real(r) if to.is_real() => Data::Real(round_real(to, r)),
            _ => return self.fail(Error::TypeMismatch),
        };
        Some(Value { ty, data })
    }
}
