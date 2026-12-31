// Portions ported from Inno Setup (ISPP.IdentMan.pas, ISPP.Preprocessor.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Identifiers and call contexts, including those of predefined variables, the counter and procedures.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use crate::{
    OptionSet,
    consts::*,
    engine::{Engine, OutLine},
    funcs::{self, Function},
    parser::{ParserOpts, parse},
    strutil::same_text,
    value::{Exc, Result, Slot, Typ, Value},
};

pub(crate) const LOCAL: &str = "LOCAL";
const MAX_LOCAL_ARRAY: i32 = 16;

pub(crate) const TYPE_ERROR: u8 = 0;
pub(crate) const TYPE_NULL: u8 = 1;
pub(crate) const TYPE_INTEGER: u8 = 2;
pub(crate) const TYPE_STRING: u8 = 3;
pub(crate) const TYPE_MACRO: u8 = 4;
pub(crate) const TYPE_FUNC: u8 = 5;
pub(crate) const TYPE_ARRAY: u8 = 6;

/// Visibility given in a definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Any,
    Public,
    Protected,
    Private,
}

impl Scope {
    /// Public if none was given.
    pub(crate) fn or_public(self) -> Scope {
        if self == Scope::Any {
            Scope::Public
        } else {
            self
        }
    }

    fn name(self) -> &'static str {
        match self {
            Scope::Any | Scope::Public => "Public",
            Scope::Protected => "Protected",
            Scope::Private => "Private",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grouping {
    None,
    Parens,
    Brackets,
}

/// A formal parameter of a macro.
#[derive(Clone)]
pub(crate) struct Param {
    pub(crate) name: String,
    /// Declared type. `Special` for `any` or if undeclared; with a default value, the type of that value.
    pub(crate) typ: Typ,
    pub(crate) type_defined: bool,
    pub(crate) by_ref: bool,
    pub(crate) func: bool,
    pub(crate) array: bool,
    pub(crate) default: Option<Value>,
}

pub(crate) struct Macro {
    pub(crate) name: String,
    pub(crate) expression: Rc<[u16]>,
    pub(crate) file: Rc<str>,
    pub(crate) line: u32,
    pub(crate) column: usize,
    pub(crate) options: OptionSet,
    pub(crate) params: Vec<Param>,
}

#[derive(Clone)]
struct Variable {
    name: Rc<str>,
    /// Length of the array; 0 if this is not an array.
    dim: i32,
    slots: Rc<[Slot]>,
}

enum Kind {
    Variable(Variable),
    Macro(Rc<Macro>),
    Func(&'static Function),
}

struct Ident {
    name: Rc<str>,
    /// 0 for public.
    level: u32,
    protected: bool,
    kind: Kind,
}

/// All identifiers, shared by the main preprocessor and those of `#file`.
#[derive(Default)]
pub(crate) struct IdentManager {
    items: Vec<Ident>,
    level: u32,
}

impl IdentManager {
    pub(crate) fn begin_local(&mut self) {
        self.level += 1;
    }

    pub(crate) fn end_local(&mut self) {
        let level = self.level;
        self.items
            .retain(|i| matches!(i.kind, Kind::Func(_)) || i.level != level);
        self.level -= 1;
    }

    fn find(&self, name: &str, scope: Scope) -> Option<usize> {
        self.items.iter().rposition(|i| {
            same_text(&i.name, name)
                && (matches!(i.kind, Kind::Func(_))
                    || match scope {
                        Scope::Any => i.level == 0 || i.level == self.level || i.protected,
                        Scope::Public => i.level == 0,
                        Scope::Protected => i.protected && i.level <= self.level,
                        Scope::Private => !i.protected && i.level == self.level,
                    })
        })
    }

    fn get(&self, name: &str) -> Option<&Ident> {
        self.find(name, Scope::Any).map(|i| &self.items[i])
    }

    fn defined(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub(crate) fn define_function(&mut self, f: &'static Function) {
        if !self.defined(f.name) {
            let name = f.name.into();
            self.items.push(Ident {
                name,
                level: 0,
                protected: false,
                kind: Kind::Func(f),
            });
        }
    }

    fn add(&mut self, name: &str, scope: Scope, kind: Kind) {
        let local = matches!(scope, Scope::Protected | Scope::Private);
        self.items.push(Ident {
            name: name.into(),
            level: if local { self.level } else { 0 },
            protected: scope == Scope::Protected,
            kind,
        });
    }

    fn type_of(&self, name: &str) -> u8 {
        match self.get(name).map(|i| &i.kind) {
            None => TYPE_ERROR,
            Some(Kind::Variable(v)) if v.dim > 0 => TYPE_ARRAY,
            Some(Kind::Variable(v)) => match v.slots[0].borrow().typ() {
                Typ::Null => TYPE_NULL,
                Typ::Int => TYPE_INTEGER,
                Typ::Str => TYPE_STRING,
                _ => TYPE_ERROR,
            },
            Some(Kind::Macro(_)) => TYPE_MACRO,
            Some(Kind::Func(_)) => TYPE_FUNC,
        }
    }

    fn dim_of(&self, name: &str) -> i32 {
        match self.get(name).map(|i| &i.kind) {
            Some(Kind::Variable(v)) => v.dim,
            _ => 0,
        }
    }
}

impl Engine<'_> {
    pub(crate) fn define_macro(&mut self, m: Macro, scope: Scope) -> Result<()> {
        let scope = scope.or_public();
        self.undefine(&m.name, scope)?;
        for (i, p) in m.params.iter().enumerate() {
            if m.params[..i].iter().any(|q| same_text(&q.name, &p.name)) {
                return Err(Exc::ident(msg!(REDECLARED_IDENTIFIER, p.name)));
            }
        }
        let name = m.name.clone();
        self.idents.add(&name, scope, Kind::Macro(Rc::new(m)));
        self.verbose(4, || msg!(MACRO_DEFINED, scope.name(), name))
    }

    /// Defines a variable. With `index`, assigns an element of an existing array.
    pub(crate) fn define_variable(
        &mut self,
        name: &str,
        index: Option<i32>,
        value: Value,
        scope: Scope,
    ) -> Result<()> {
        let scope = scope.or_public();
        if let Some(index) = index {
            match self
                .idents
                .find(name, scope)
                .map(|i| &self.idents.items[i].kind)
            {
                Some(Kind::Variable(v)) if v.dim != 0 => {
                    let slot = usize::try_from(index).ok().and_then(|i| v.slots.get(i));
                    let Some(slot) = slot else {
                        return Err(Exc::ident(msg!(INDEX_OUT_OF_ARRAY, index, name)));
                    };
                    slot.replace(value);
                }
                Some(_) => return Err(Exc::ident(msg!(NOT_AN_ARRAY, name))),
                None => return Err(Exc::ident(msg!(UNDECLARED_IDENTIFIER, name))),
            }
        } else {
            self.undefine(name, scope)?;
            let v = Variable {
                name: name.into(),
                dim: 0,
                slots: [value.slot()].into(),
            };
            self.idents.add(name, scope, Kind::Variable(v));
        }
        self.verbose(4, || msg!(VARIABLE_DEFINED, scope.name(), name))
    }

    pub(crate) fn undefine(&mut self, name: &str, scope: Scope) -> Result<()> {
        let Some(i) = self.idents.find(name, scope) else {
            return Ok(());
        };
        let item = &self.idents.items[i];
        let kind = match item.kind {
            Kind::Variable(_) => "variable",
            Kind::Macro(_) => "macro",
            Kind::Func(_) => return Ok(()),
        };
        let scope = match (item.level, item.protected) {
            (0, _) => Scope::Public,
            (_, true) => Scope::Protected,
            _ => Scope::Private,
        };
        let name = item.name.clone();
        self.verbose(4, || msg!(UNDEFINED, scope.name(), kind, name))?;
        self.idents.items.remove(i);
        Ok(())
    }

    /// Declares or resizes an array. Returns whether an existing array was resized.
    pub(crate) fn dim_variable(
        &mut self,
        name: &str,
        length: i32,
        scope: Scope,
        redim: bool,
    ) -> Result<bool> {
        let Ok(len @ 1..) = usize::try_from(length) else {
            return Err(Exc::ident(BAD_LENGTH));
        };
        let scope = scope.or_public();
        let old = self
            .idents
            .find(name, scope)
            .filter(|_| redim)
            .and_then(|i| match &self.idents.items[i].kind {
                Kind::Variable(v) if v.dim != 0 => Some((i, v.slots.clone())),
                _ => None,
            });
        let mut slots: Vec<Slot> = Vec::new();
        // The length comes from the script, so report a lack of memory rather than abort the process
        if len > MAX_ARRAY || slots.try_reserve_exact(len).is_err() {
            return Err(Exc::Other {
                class: "EOutOfMemory",
                msg: "Out of memory".into(),
            });
        }
        if let Some((_, old)) = &old {
            slots.extend(old.iter().take(len).map(|s| s.borrow().clone().slot()));
        }
        slots.resize_with(len, || Value::Null.slot());
        let var = Variable {
            name: name.into(),
            dim: length,
            slots: slots.into(),
        };
        let text = if let Some((i, _)) = old {
            let level = if scope == Scope::Public {
                0
            } else {
                self.idents.level
            };
            self.idents.items[i] = Ident {
                name: var.name.clone(),
                level,
                protected: scope == Scope::Protected,
                kind: Kind::Variable(var),
            };
            ARRAY_REDIMMED
        } else {
            self.undefine(name, scope)?;
            self.idents.add(name, scope, Kind::Variable(var));
            ARRAY_DECLARED
        };
        self.verbose(4, || msg!(text, scope.name(), name))?;
        Ok(old.is_some())
    }
}

/// Limit on the number of array elements (about 1 GiB of memory).
const MAX_ARRAY: usize = 1 << 24;

/// Result of looking up an identifier.
pub(crate) enum IdentKind {
    Unknown,
    Ctx { ctx: CallCtx, func: bool },
    Defined,
    TypeOf,
    DimOf,
}

/// Where identifiers come from: a preprocessor, or a macro that is being evaluated.
#[derive(Clone)]
pub(crate) enum IdentSrc {
    Preproc(usize),
    Macro(Rc<MacroCtx>),
}

/// The main preprocessor, where identifiers that a macro does not have are always looked up.
const MAIN: IdentSrc = IdentSrc::Preproc(0);

fn always_defined(name: &str) -> bool {
    ["ISPP_INVOKED", "WINDOWS", "__WIN32__", "UNICODE"]
        .iter()
        .any(|n| same_text(n, name))
}

const COUNTER: &str = "__COUNTER__";

impl IdentSrc {
    pub(crate) fn get_ident(&self, e: &Engine<'_>, name: &str) -> Result<IdentKind> {
        let ctx = |ctx| Ok(IdentKind::Ctx { ctx, func: false });
        match self {
            IdentSrc::Macro(m) => {
                if same_text(name, LOCAL) {
                    return ctx(CallCtx::local_array(m));
                }
                let Some(i) = m.param_index(name) else {
                    return MAIN.get_ident(e, name);
                };
                let slot = m.args.borrow()[i].slot.clone();
                if m.def.params[i].typ != Typ::Ctx {
                    let slots = [slot].into();
                    return ctx(CallCtx::var(Variable {
                        name: name.into(),
                        dim: 0,
                        slots,
                    }));
                }
                let value = slot.borrow().clone();
                match value {
                    Value::Ctx(c) => ctx(c.fresh()),
                    _ => Err(Exc::ident(msg!(WRONG_PARAM_TYPE, m.def.params[i].name))),
                }
            }
            IdentSrc::Preproc(pp) => {
                let p = &e.pps[*pp];
                if let Some(body) = p.find_proc(name) {
                    let ctx = CallCtx::proc(*pp, body);
                    return Ok(IdentKind::Ctx { ctx, func: true });
                }
                if always_defined(name) {
                    return ctx(CallCtx::Predefined(Box::new(Value::Null)));
                }
                if let Some(v) = p.predefined(name, e.version) {
                    return ctx(CallCtx::Predefined(Box::new(v)));
                }
                if same_text(name, COUNTER) {
                    return ctx(CallCtx::Counter(*pp));
                }
                if same_text(name, "DEFINED") {
                    return Ok(IdentKind::Defined);
                }
                if same_text(name, "TYPEOF") {
                    return Ok(IdentKind::TypeOf);
                }
                if same_text(name, "DIMOF") {
                    return Ok(IdentKind::DimOf);
                }
                match e.idents.get(name).map(|i| &i.kind) {
                    None => Ok(IdentKind::Unknown),
                    Some(Kind::Variable(v)) => ctx(CallCtx::var(v.clone())),
                    Some(Kind::Macro(m)) => ctx(CallCtx::Macro(MacroCtx::new(m.clone()))),
                    Some(Kind::Func(f)) => Ok(IdentKind::Ctx {
                        ctx: CallCtx::func(f),
                        func: true,
                    }),
                }
            }
        }
    }

    pub(crate) fn defined(&self, e: &Engine<'_>, name: &str) -> bool {
        match self {
            IdentSrc::Macro(m) => {
                same_text(name, LOCAL) || m.param_index(name).is_some() || MAIN.defined(e, name)
            }
            IdentSrc::Preproc(pp) => {
                always_defined(name)
                    || e.pps[*pp].predefined(name, e.version).is_some()
                    || same_text(name, COUNTER)
                    || e.idents.defined(name)
            }
        }
    }

    pub(crate) fn type_of(&self, e: &Engine<'_>, name: &str) -> u8 {
        match self {
            IdentSrc::Macro(m) => {
                if same_text(name, LOCAL) {
                    return TYPE_ARRAY;
                }
                let Some(i) = m.param_index(name) else {
                    return MAIN.type_of(e, name);
                };
                let p = &m.def.params[i];
                if p.typ == Typ::Ctx {
                    return match (p.func, p.array) {
                        (true, _) => TYPE_FUNC,
                        (_, true) => TYPE_ARRAY,
                        _ => TYPE_ERROR,
                    };
                }
                match m.args.borrow()[i].slot.borrow().rvalue() {
                    Value::Null => TYPE_NULL,
                    Value::Int(_) => TYPE_INTEGER,
                    _ => TYPE_STRING,
                }
            }
            IdentSrc::Preproc(pp) => {
                if always_defined(name) {
                    return TYPE_NULL;
                }
                match e.pps[*pp].predefined(name, e.version) {
                    Some(Value::Int(_)) => TYPE_INTEGER,
                    Some(Value::Str(_)) => TYPE_STRING,
                    Some(_) => TYPE_NULL,
                    None if same_text(name, COUNTER) => TYPE_INTEGER,
                    None => e.idents.type_of(name),
                }
            }
        }
    }

    pub(crate) fn dim_of(&self, e: &Engine<'_>, name: &str) -> i32 {
        let IdentSrc::Macro(m) = self else {
            return e.idents.dim_of(name);
        };
        if same_text(name, LOCAL) {
            return MAX_LOCAL_ARRAY;
        }
        let Some(i) = m.param_index(name) else {
            return MAIN.dim_of(e, name);
        };
        if !m.def.params[i].array {
            return 0;
        }
        match &*m.args.borrow()[i].slot.borrow() {
            Value::Ctx(CallCtx::Var(v)) => v.var.dim,
            Value::Ctx(CallCtx::LocalArray(_)) => MAX_LOCAL_ARRAY,
            _ => MAIN.dim_of(e, name),
        }
    }
}

/// Context of a call or variable access. Clones share its state; [`CallCtx::fresh`] gives a new one.
#[derive(Clone)]
pub(crate) enum CallCtx {
    Var(Rc<VarCtx>),
    LocalArray(Rc<LocalArrayCtx>),
    Macro(Rc<MacroCtx>),
    Func(Rc<FuncCtx>),
    Predefined(Box<Value>),
    Counter(usize),
    Proc(Rc<ProcCtx>),
}

pub(crate) struct VarCtx {
    var: Variable,
    index: Cell<Option<i32>>,
}

pub(crate) struct LocalArrayCtx {
    owner: Rc<MacroCtx>,
    index: Cell<Option<i32>>,
}

struct Arg {
    slot: Slot,
    defined: bool,
}

pub(crate) struct MacroCtx {
    def: Rc<Macro>,
    args: RefCell<Vec<Arg>>,
    current: Cell<usize>,
    locals: RefCell<Vec<Slot>>,
}

pub(crate) struct FuncCtx {
    func: &'static Function,
    params: RefCell<Vec<Value>>,
}

pub(crate) type Body = Rc<RefCell<Vec<OutLine>>>;

pub(crate) struct ProcCtx {
    pp: usize,
    body: Body,
    has_locals: Cell<bool>,
    index: Cell<i32>,
}

impl CallCtx {
    fn var(var: Variable) -> Self {
        CallCtx::Var(Rc::new(VarCtx {
            var,
            index: Cell::new(None),
        }))
    }

    fn local_array(owner: &Rc<MacroCtx>) -> Self {
        CallCtx::LocalArray(Rc::new(LocalArrayCtx {
            owner: owner.clone(),
            index: Cell::new(None),
        }))
    }

    fn func(func: &'static Function) -> Self {
        CallCtx::Func(Rc::new(FuncCtx {
            func,
            params: RefCell::default(),
        }))
    }

    fn proc(pp: usize, body: Body) -> Self {
        let (has_locals, index) = (Cell::new(false), Cell::new(0));
        CallCtx::Proc(Rc::new(ProcCtx {
            pp,
            body,
            has_locals,
            index,
        }))
    }

    /// A new context for the same target, without arguments.
    fn fresh(&self) -> Self {
        match self {
            CallCtx::Var(v) => Self::var(v.var.clone()),
            CallCtx::LocalArray(l) => Self::local_array(&l.owner),
            CallCtx::Macro(m) => CallCtx::Macro(MacroCtx::new(m.def.clone())),
            CallCtx::Func(f) => Self::func(f.func),
            CallCtx::Predefined(_) | CallCtx::Counter(_) => self.clone(),
            CallCtx::Proc(p) => Self::proc(p.pp, p.body.clone()),
        }
    }

    pub(crate) fn grouping(&self) -> Grouping {
        match self {
            CallCtx::Var(v) if v.var.dim == 0 => Grouping::None,
            CallCtx::Predefined(_) | CallCtx::Counter(_) => Grouping::None,
            CallCtx::Var(_) | CallCtx::LocalArray(_) => Grouping::Brackets,
            _ => Grouping::Parens,
        }
    }

    pub(crate) fn add(&self, e: &mut Engine<'_>, name: &str, value: Value) -> Result<()> {
        match self {
            CallCtx::Predefined(_) | CallCtx::Counter(_) => Err(Exc::ident(PARAMETERLESS_VARIABLE)),
            CallCtx::Var(v) => {
                if v.var.dim == 0 {
                    return Err(Exc::ident(PARAMETERLESS_VARIABLE));
                }
                let i = add_index(&v.index, name, &value)?;
                if (0..v.var.dim).contains(&i) {
                    Ok(())
                } else {
                    Err(Exc::ident(msg!(INDEX_OUT_OF_ARRAY, i, v.var.name)))
                }
            }
            CallCtx::LocalArray(l) => {
                let i = add_index(&l.index, name, &value)?;
                if (0..MAX_LOCAL_ARRAY).contains(&i) {
                    Ok(())
                } else {
                    Err(Exc::ident(LOCAL_INDEX_ERROR))
                }
            }
            CallCtx::Macro(m) => m.add(name, value),
            CallCtx::Func(f) => {
                if !name.is_empty() {
                    return Err(Exc::ident(FUNCS_NO_NAMED_PARAMS));
                }
                f.params.borrow_mut().push(value.rvalue());
                Ok(())
            }
            CallCtx::Proc(p) => {
                p.ensure_locals(e)?;
                if !name.is_empty() {
                    e.define_variable(name, None, value.clone(), Scope::Private)?;
                }
                e.define_variable(LOCAL, Some(p.index.get()), value, Scope::Private)?;
                p.index.set(p.index.get() + 1);
                Ok(())
            }
        }
    }

    pub(crate) fn call(&self, e: &mut Engine<'_>) -> Result<Value> {
        match self {
            CallCtx::Predefined(v) => Ok((**v).clone()),
            CallCtx::Counter(pp) => {
                let c = &mut e.pps[*pp].counter;
                let v = *c;
                *c = c.wrapping_add(1);
                Ok(Value::Int(v.into()))
            }
            CallCtx::Var(v) => {
                let i = match v.index.get() {
                    None if v.var.dim != 0 => {
                        return Err(Exc::ident(msg!(INDEX_NOT_SPECIFIED, v.var.name)));
                    }
                    i => i.unwrap_or(0),
                };
                // `add` has checked the range
                let lvalue = Value::Ref(v.var.slots[i as usize].clone());
                Ok(lvalue.target().map_or(lvalue, Value::Ref))
            }
            CallCtx::LocalArray(l) => {
                let i = l.index.get().unwrap_or(0) as usize;
                let len = l.owner.locals.borrow().len();
                if len <= i {
                    e.verbose(10, || msg!(ALLOCATING_LOCAL, l.owner.def.name, i))?;
                    l.owner
                        .locals
                        .borrow_mut()
                        .resize_with(i + 1, || Value::Null.slot());
                }
                Ok(Value::Ref(l.owner.locals.borrow()[i].clone()))
            }
            CallCtx::Macro(m) => m.call(e),
            CallCtx::Func(f) => {
                let params = f.params.borrow().clone();
                let v = funcs::call(e, f.func, &params)?;
                e.verbose(9, || msg!(CALLED_FUNCTION, f.func.name))?;
                Ok(v)
            }
            CallCtx::Proc(p) => {
                p.ensure_locals(e)?;
                let scope = e.pps[p.pp].default_scope();
                let r = e.exec_proc(p.pp, &p.body);
                e.idents.end_local();
                p.has_locals.set(false);
                e.pps[p.pp].set_default_scope(scope);
                r.map(|()| Value::Null)
            }
        }
    }

    /// Done with the context: if a procedure's arguments were parsed but it was not run, drops the local scope it began.
    pub(crate) fn release(&self, e: &mut Engine<'_>) {
        if let CallCtx::Proc(p) = self
            && p.has_locals.replace(false)
        {
            e.idents.end_local();
        }
    }
}

fn add_index(index: &Cell<Option<i32>>, name: &str, value: &Value) -> Result<i32> {
    if !name.is_empty() && !same_text(name, "INDEX") {
        return Err(Exc::ident(msg!(UNKNOWN_PARAM, name)));
    }
    // As in the original, -1 means that none was given
    if index.get().is_some_and(|i| i != -1) {
        return Err(Exc::ident(msg!(PARAM_SPECIFIED_TWICE, "Index")));
    }
    let i = value
        .to_int()
        .and_then(|v| v.as_i32())
        .map_err(|e| Exc::ident(e.message()))?;
    index.set(Some(i));
    Ok(i)
}

impl ProcCtx {
    fn ensure_locals(&self, e: &mut Engine<'_>) -> Result<()> {
        // After a `#file` preprocessor ends, its procedures can no longer be used
        if self.pp >= e.pps.len() {
            return Err(Exc::ident("The procedure is no longer available"));
        }
        if !self.has_locals.get() {
            e.idents.begin_local();
            self.has_locals.set(true);
            e.dim_variable(LOCAL, MAX_LOCAL_ARRAY, Scope::Private, false)?;
        }
        Ok(())
    }
}

impl MacroCtx {
    fn new(def: Rc<Macro>) -> Rc<Self> {
        let args = def.params.iter().map(|_| Arg {
            slot: Slot::default(),
            defined: false,
        });
        let args = RefCell::new(args.collect());
        Rc::new(MacroCtx {
            def,
            args,
            current: Cell::new(0),
            locals: RefCell::default(),
        })
    }

    fn param_index(&self, name: &str) -> Option<usize> {
        self.def
            .params
            .iter()
            .position(|p| same_text(&p.name, name))
    }

    fn add(&self, name: &str, value: Value) -> Result<()> {
        let i = if name.is_empty() {
            self.current.get()
        } else {
            self.param_index(name).ok_or_else(|| Exc::Other {
                class: "EMacroError",
                msg: msg!(UNKNOWN_PARAM, name),
            })?
        };
        let Some(p) = self.def.params.get(i) else {
            return Err(Exc::ident(TOO_MANY_ACTUAL_PARAMS));
        };
        if self.args.borrow()[i].defined {
            return Err(Exc::ident(msg!(PARAM_SPECIFIED_TWICE, p.name)));
        }
        let wrong_type = || Err(Exc::ident(msg!(WRONG_PARAM_TYPE, p.name)));
        let stored = match value {
            // The parser is skipping
            Value::Special => Value::Special,
            Value::Null => match &p.default {
                Some(d) => d.clone(),
                None => return Err(Exc::ident(msg!(REQUIRED_PARAM_MISSING, p.name))),
            },
            v => match v.target() {
                None if p.by_ref => {
                    return Err(Exc::ident(msg!(LVALUE_REQUIRED_FOR_BY_REF, p.name)));
                }
                target => {
                    let r = v.rvalue();
                    if p.type_defined && r.typ() != p.typ {
                        return wrong_type();
                    }
                    match (target, &r) {
                        (Some(t), _) if p.by_ref => Value::Ref(t),
                        (_, Value::Ctx(c)) if p.typ == Typ::Ctx => {
                            let g = c.grouping();
                            if (p.func && g != Grouping::Parens)
                                || (p.array && g != Grouping::Brackets)
                            {
                                return wrong_type();
                            }
                            r
                        }
                        // A parameter whose default value is a call context only accepts call contexts
                        _ if p.typ == Typ::Ctx => return wrong_type(),
                        _ => r,
                    }
                }
            },
        };
        let mut args = self.args.borrow_mut();
        args[i].slot.replace(stored);
        args[i].defined = true;
        self.current.set(self.current.get() + 1);
        Ok(())
    }

    fn call(self: &Rc<Self>, e: &mut Engine<'_>) -> Result<Value> {
        for (p, a) in self
            .def
            .params
            .iter()
            .zip(self.args.borrow_mut().iter_mut())
        {
            if !a.defined {
                let Some(d) = &p.default else {
                    return Err(Exc::ident(msg!(REQUIRED_PARAM_MISSING, p.name)));
                };
                a.slot.replace(d.clone());
                a.defined = true;
            }
        }
        let m = &self.def;
        let result = parse(
            e,
            IdentSrc::Macro(self.clone()),
            m.expression.clone(),
            m.column,
            ParserOpts::Fixed(m.options),
        );
        let v = result.map_err(|x| match x {
            Exc::Parse { pos: 0, .. } => x,
            Exc::Parse { msg, pos } => {
                let place = if m.file.is_empty() {
                    "main script".to_owned()
                } else {
                    m.file.to_string()
                };
                Exc::Parse {
                    msg: format!(
                        "Error in {place} at {}:{pos} in macro {}:\r\n\r\n{msg}",
                        m.line, m.name
                    ),
                    pos: 0,
                }
            }
            Exc::Preproc {
                msg,
                file,
                line,
                col,
            } => Exc::Preproc {
                msg: msg!(MACRO_UNEXPECTED, m.name, msg),
                file,
                line,
                col,
            },
            Exc::Other { class, msg } => Exc::Other {
                class,
                msg: msg!(MACRO_UNEXPECTED, m.name, msg),
            },
        })?;
        e.verbose(9, || msg!(CALLED_MACRO, m.name))?;
        Ok(v)
    }
}
