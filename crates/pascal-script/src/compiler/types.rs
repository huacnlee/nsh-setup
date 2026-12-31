// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! Types, declarations and everything else which has a name while compiling, after
//! `uPSCompiler.pas`.

use std::collections::HashMap;

use super::{consts::Value, messages::Position};
use crate::{
    base::BaseType,
    builtins::Builtin,
    bytecode::{DllImport, Mode},
};

pub(crate) type TypeId = u32;
pub(crate) type ClassId = usize;
pub(crate) type InterfaceId = usize;

#[derive(Clone, Debug)]
pub(crate) struct Field {
    /// The name in capitals.
    pub name: String,
    pub ty: TypeId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Decl {
    pub params: Vec<ParamDecl>,
    pub result: Option<TypeId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParamDecl {
    /// The name as written.
    pub name: String,
    pub mode: Mode,
    /// A parameter without a type takes a value of any type.
    pub ty: Option<TypeId>,
    pub pos: Position,
}

impl Decl {
    /// `TPSParametersDecl.Same`.
    pub(crate) fn same(&self, other: &Decl) -> bool {
        self.result == other.result
            && self.params.len() == other.params.len()
            && self
                .params
                .iter()
                .zip(&other.params)
                .all(|(a, b)| a.mode == b.mode && a.ty == b.ty)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Plain,
    Enum { high: u32 },
    Set { elem: TypeId },
    Array { elem: TypeId },
    StaticArray { elem: TypeId, start: i32, len: u32 },
    Record { fields: Vec<Field> },
    Proc { decl: Decl },
    Link(TypeId),
    Class(ClassId),
    Interface(InterfaceId),
}

#[derive(Clone, Debug)]
pub(crate) struct TypeDef {
    /// The name in capitals.
    pub name: String,
    pub original: String,
    pub base: BaseType,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub(crate) struct ConstDef {
    pub value: Value,
}

/// Where a registered function comes from.
#[derive(Clone, Debug)]
pub(crate) enum Source {
    Builtin(Builtin),
    Host,
    Dll(DllImport),
}

#[derive(Clone, Debug)]
pub(crate) struct RegProc {
    pub original: String,
    pub decl: Decl,
    pub source: Source,
    /// A hint to give where the function is used.
    pub hint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What a script can do with a property.
#[allow(missing_docs)]
pub enum Access {
    Read,
    Write,
    ReadWrite,
}

#[derive(Clone, Debug)]
pub(crate) enum MemberKind {
    Constructor,
    Method,
    Property(Access),
}

#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub name: String,
    pub original: String,
    pub kind: MemberKind,
    /// For a property, the parameters are the indexes.
    pub decl: Decl,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassDef {
    pub original: String,
    pub parent: Option<ClassId>,
    pub members: Vec<Member>,
    pub default_property: Option<usize>,
    pub is_abstract: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct InterfaceMethod {
    pub name: String,
    pub original: String,
    pub decl: Decl,
    pub safecall: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct InterfaceDef {
    pub original: String,
    pub ty: TypeId,
    pub parent: Option<InterfaceId>,
    pub guid: [u8; 16],
    pub methods: Vec<InterfaceMethod>,
}

#[derive(Clone, Debug)]
pub(crate) struct ImportedVar {
    pub original: String,
    pub ty: TypeId,
}

/// A member of a class: the class which declares it, and its index there.
pub(crate) type MemberRef = (ClassId, usize);

/// All that is known by name: what the host registers, and then what the script
/// declares itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct Env {
    pub is_64bit: bool,
    pub types: Vec<TypeDef>,
    type_names: HashMap<String, TypeId>,
    pub consts: Vec<ConstDef>,
    const_names: HashMap<String, usize>,
    pub procs: Vec<RegProc>,
    proc_names: HashMap<String, usize>,
    pub classes: Vec<ClassDef>,
    pub interfaces: Vec<InterfaceDef>,
    pub vars: Vec<ImportedVar>,
    /// The first type that the host has added.
    pub first_registered: Option<String>,
    /// The names of the attributes with one field, a string.
    pub attributes: Vec<String>,
    pub bool_type: TypeId,
    pub any_string: TypeId,
    pub any_method: TypeId,
}

pub(crate) fn is_char(b: BaseType) -> bool {
    matches!(b, BaseType::Char | BaseType::WideChar)
}

/// Whether this is a string, a character or `PAnsiChar`.
pub(crate) fn is_text(b: BaseType) -> bool {
    is_char(b) || is_string(b) || b == BaseType::PChar
}

pub(crate) fn is_string(b: BaseType) -> bool {
    matches!(
        b,
        BaseType::String | BaseType::WideString | BaseType::UnicodeString
    )
}

pub(crate) fn is_variant(b: BaseType) -> bool {
    matches!(b, BaseType::Variant | BaseType::NotificationVariant)
}

impl Env {
    /// Adds a type without a check for the name.
    pub(crate) fn push_type(&mut self, name: &str, base: BaseType, kind: Kind) -> TypeId {
        let id = self.types.len() as TypeId;
        let upper = name.to_ascii_uppercase();
        if !upper.is_empty() {
            self.type_names.insert(upper.clone(), id);
        }
        self.types.push(TypeDef {
            name: upper,
            original: name.to_string(),
            base,
            kind,
        });
        id
    }

    /// `GetTypeCopyLink`.
    pub(crate) fn resolve(&self, mut id: TypeId) -> TypeId {
        while let Kind::Link(to) = self.types[id as usize].kind {
            id = to;
        }
        id
    }

    /// `FindType`: the name may be in any case.
    pub(crate) fn find_type(&self, name: &str) -> Option<TypeId> {
        self.type_names
            .get(&name.to_ascii_uppercase())
            .map(|&id| self.resolve(id))
    }

    pub(crate) fn get(&self, id: TypeId) -> &TypeDef {
        &self.types[id as usize]
    }

    pub(crate) fn base(&self, id: TypeId) -> BaseType {
        self.types[id as usize].base
    }

    /// `FindBaseType`: the first plain type with this base.
    pub(crate) fn base_type(&mut self, base: BaseType) -> TypeId {
        let found = self
            .types
            .iter()
            .position(|t| t.base == base && matches!(t.kind, Kind::Plain));
        match found {
            Some(i) => i as TypeId,
            None => self.push_type("", base, Kind::Plain),
        }
    }

    pub(crate) fn is_boolean(&self, id: TypeId) -> bool {
        id == self.bool_type
            || matches!(
                self.get(id).name.as_str(),
                "LONGBOOL" | "WORDBOOL" | "BYTEBOOL"
            )
    }

    /// The element type of an array of either kind.
    pub(crate) fn elem(&self, id: TypeId) -> Option<TypeId> {
        match self.get(id).kind {
            Kind::Array { elem } | Kind::StaticArray { elem, .. } => Some(elem),
            _ => None,
        }
    }

    pub(crate) fn set_elem(&self, id: TypeId) -> Option<TypeId> {
        match self.get(id).kind {
            Kind::Set { elem } => Some(elem),
            _ => None,
        }
    }

    /// `TPSSetType.BitSize`.
    pub(crate) fn set_bits(&self, id: TypeId) -> u32 {
        match self.set_elem(id).map(|e| &self.get(e).kind) {
            Some(Kind::Enum { high }) => high.saturating_add(1),
            _ => 256,
        }
    }

    pub(crate) fn class_of(&self, id: TypeId) -> Option<ClassId> {
        match self.get(id).kind {
            Kind::Class(c) => Some(c),
            _ => None,
        }
    }

    pub(crate) fn interface_of(&self, id: TypeId) -> Option<InterfaceId> {
        match self.get(id).kind {
            Kind::Interface(c) => Some(c),
            _ => None,
        }
    }

    pub(crate) fn push_const(&mut self, name: &str, value: Value) {
        self.const_names
            .insert(name.to_ascii_uppercase(), self.consts.len());
        self.consts.push(ConstDef { value });
    }

    /// The name is in capitals here and below.
    pub(crate) fn find_const(&self, name: &str) -> Option<&Value> {
        self.const_names.get(name).map(|&i| &self.consts[i].value)
    }

    pub(crate) fn push_proc(&mut self, name: &str, proc: RegProc) -> usize {
        self.proc_names
            .insert(name.to_ascii_uppercase(), self.procs.len());
        self.procs.push(proc);
        self.procs.len() - 1
    }

    pub(crate) fn find_proc(&self, name: &str) -> Option<usize> {
        self.proc_names.get(name).copied()
    }

    pub(crate) fn has_type(&self, name: &str) -> bool {
        self.type_names.contains_key(name)
    }

    pub(crate) fn has_var(&self, name: &str) -> bool {
        self.vars
            .iter()
            .any(|v| v.original.eq_ignore_ascii_case(name))
    }

    pub(crate) fn find_class(&self, name: &str) -> Option<ClassId> {
        self.classes
            .iter()
            .position(|c| c.original.eq_ignore_ascii_case(name))
    }

    pub(crate) fn find_interface(&self, name: &str) -> Option<InterfaceId> {
        self.interfaces
            .iter()
            .rposition(|c| c.original.eq_ignore_ascii_case(name))
    }

    fn find_member(
        &self,
        class: ClassId,
        name: &str,
        wanted: impl Fn(&MemberKind) -> bool,
    ) -> Option<MemberRef> {
        let mut current = Some(class);
        while let Some(c) = current {
            let def = &self.classes[c];
            let found = def
                .members
                .iter()
                .rposition(|m| m.name == name && wanted(&m.kind));
            if let Some(i) = found {
                return Some((c, i));
            }
            current = def.parent;
        }
        None
    }

    pub(crate) fn find_constructor(&self, class: ClassId, name: &str) -> Option<MemberRef> {
        self.find_member(class, name, |k| matches!(k, MemberKind::Constructor))
    }

    pub(crate) fn find_method(&self, class: ClassId, name: &str) -> Option<MemberRef> {
        // A constructor is a method too: the original derives its class from it.
        self.find_member(class, name, |k| {
            matches!(k, MemberKind::Method | MemberKind::Constructor)
        })
    }

    pub(crate) fn find_property(&self, class: ClassId, name: &str) -> Option<MemberRef> {
        self.find_member(class, name, |k| matches!(k, MemberKind::Property(_)))
    }

    pub(crate) fn default_property(&self, class: ClassId) -> Option<MemberRef> {
        let mut current = Some(class);
        while let Some(c) = current {
            if let Some(i) = self.classes[c].default_property {
                return Some((c, i));
            }
            current = self.classes[c].parent;
        }
        None
    }

    pub(crate) fn member(&self, m: MemberRef) -> &Member {
        &self.classes[m.0].members[m.1]
    }

    /// The interface which declares the method, and its index there.
    pub(crate) fn find_interface_method(
        &self,
        interface: InterfaceId,
        name: &str,
    ) -> Option<(InterfaceId, usize)> {
        let mut current = Some(interface);
        while let Some(c) = current {
            let def = &self.interfaces[c];
            if let Some(i) = def.methods.iter().rposition(|m| m.name == name) {
                return Some((c, i));
            }
            current = def.parent;
        }
        None
    }

    /// `AbsoluteProcOffset`: the index of a method in the whole table.
    pub(crate) fn interface_offset(&self, (interface, index): (InterfaceId, usize)) -> u32 {
        let mut offset = index;
        let mut current = self.interfaces[interface].parent;
        while let Some(c) = current {
            offset += self.interfaces[c].methods.len();
            current = self.interfaces[c].parent;
        }
        offset as u32
    }

    fn class_derives(&self, class: ClassId, from: ClassId) -> bool {
        let mut current = Some(class);
        while let Some(c) = current {
            if c == from {
                return true;
            }
            current = self.classes[c].parent;
        }
        false
    }

    fn interface_derives(&self, interface: InterfaceId, from: InterfaceId) -> bool {
        let mut current = Some(interface);
        while let Some(c) = current {
            if c == from {
                return true;
            }
            current = self.interfaces[c].parent;
        }
        false
    }

    /// `IsVarInCompatible`: whether a variable of the type `ft1` cannot be
    /// passed by reference for a parameter of the type `ft2`.
    pub(crate) fn is_var_incompatible(&self, ft1: TypeId, ft2: TypeId) -> bool {
        let (ft1, ft2) = (self.resolve(ft1), self.resolve(ft2));
        ft1 != ft2
    }

    /// `IsCompatibleType`: whether a value of the type `p2` can be assigned to
    /// one of the type `p1`.
    pub(crate) fn is_compatible(&self, p1: TypeId, p2: TypeId, cast: bool) -> bool {
        use BaseType::*;
        let (t1, t2) = (self.get(p1), self.get(p2));
        let (b1, b2) = (t1.base, t2.base);
        let ansi = |b| matches!(b, PChar | String);
        if (b1 == ProcPtr && p1 == p2)
            || b1 == Pointer
            || b2 == Pointer
            || is_variant(b1)
            || is_variant(b2)
            || b1.is_int() && b2.is_int()
            || b1.is_real() && b2.is_int_real()
            || ansi(b1) && is_text(b2)
            || matches!(b1, Array | StaticArray)
                && matches!(b2, Array | StaticArray)
                && matches!((self.elem(p1), self.elem(p2)), (Some(e1), Some(e2))
                    if self.is_compatible(self.resolve(e1), self.resolve(e2), false))
            || is_char(b1) && is_char(b2)
            || b1 == Set && b2 == Set
            || matches!(b1, WideString | UnicodeString) && is_text(b2)
            // A slip in a condition of the original: a UnicodeString goes into
            // anything while compiling, and it fails when it runs.
            || b2 == UnicodeString
            || b1 == Record && b2 == Record && !self.is_var_incompatible(p1, p2)
            || b1 == Enum && b2 == Enum
            || cast && (b1.is_int() && b2 == Enum || b1 == Enum && b2.is_int())
        {
            return true;
        }
        let class_as_int = |b| {
            if self.is_64bit {
                matches!(b, U64 | S64)
            } else {
                matches!(b, U32 | S32)
            }
        };
        if let Some(c1) = self.class_of(p1) {
            self.class_of(p2)
                .is_some_and(|c2| self.class_derives(c2, c1))
                || class_as_int(b2)
        } else if class_as_int(b1) {
            b2 == Class
        } else if let Some(i1) = self.interface_of(p1) {
            b2 == Class
                || self
                    .interface_of(p2)
                    .is_some_and(|i2| self.interface_derives(i2, i1))
        } else {
            false
        }
    }
}
