// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! Instructions for expressions, after `WriteCalculation`, `PreWriteOutRec` and `_ProcessFunction`
//! in `uPSCompiler.pas`.
//!
//! The original writes for a machine with addresses and this for a machine with a stack, but both
//! find the same errors at the same place in the source.

use super::{
    Compiler, ImportProc, ProcEntry,
    consts::{Bin, Data, Value},
    expr::{Arg, Call, Callee, Index, Node, NodeKind, Root, Unary, Var},
    messages::Error,
    types::{Kind, Source, TypeId, is_char, is_string},
};
use crate::{
    base::BaseType,
    bytecode::{self, BinOp, CmpOp, Const, ConstData, Import, Mode, Op},
};

/// What stands for a jump until its target is known.
pub(crate) const PENDING: u32 = 0;

impl Compiler {
    pub(crate) fn emit(&mut self, op: Op) -> usize {
        let code = &mut self.current_mut().code;
        code.push(op);
        code.len() - 1
    }

    /// The index of the next instruction.
    pub(crate) fn here(&self) -> u32 {
        self.current().code.len() as u32
    }

    /// Lets the jump at `at` go to `target`.
    pub(crate) fn patch(&mut self, at: usize, target: u32) {
        match &mut self.current_mut().code[at] {
            Op::Jump(t) | Op::JumpIfTrue(t) | Op::JumpIfFalse(t) => *t = target,
            _ => {}
        }
    }

    pub(crate) fn patch_here(&mut self, at: usize) {
        self.patch(at, self.here());
    }

    /// A new variable which the source does not name.
    pub(crate) fn temp(&mut self, ty: TypeId) -> i32 {
        let ty = self.lower(ty);
        self.temp_of(ty)
    }

    fn temp_of(&mut self, ty: bytecode::TypeId) -> i32 {
        let current = self.current_mut();
        current.temps.push(ty);
        (current.decl.result.is_some() as usize + current.vars.len() + current.temps.len() - 1)
            as i32
    }

    /// A temporary variable which holds a value or a reference of any type.
    pub(crate) fn temp_any(&mut self) -> i32 {
        let ty = self.intern_type(bytecode::Type::Any);
        self.temp_of(ty)
    }

    pub(crate) fn convert(&mut self, from: TypeId, to: TypeId) {
        if from == to {
            return;
        }
        let (from, to) = (self.lower(from), self.lower(to));
        if from != to {
            self.emit(Op::Convert { from, to });
        }
    }

    fn emit_const(&mut self, ty: TypeId, data: ConstData) {
        let ty = self.lower(ty);
        let index = self.intern_const(Const { ty, data });
        self.emit(Op::Const(index));
    }

    /// Writes a constant and gives the type which it has.
    fn gen_const(&mut self, v: &Value) -> TypeId {
        let mut ty = v.ty;
        let data = match &v.data {
            Data::Int(i) => ConstData::Int(*i),
            Data::Real(r) if self.env.base(ty) == BaseType::Currency => {
                ConstData::Int((r * 10000.0).round_ties_even() as i64)
            }
            Data::Real(r) => ConstData::Real(*r),
            Data::Ansi(s) | Data::Set(s) => ConstData::Bytes(s.clone()),
            Data::Wide(s) => ConstData::Wide(s.clone()),
            Data::Type(t) => {
                // A type as a value is a number, as in the original.
                ty = self.env.base_type(BaseType::U32);
                ConstData::Int(self.lower(*t) as i64)
            }
        };
        self.emit_const(ty, data);
        ty
    }

    /// `CheckCompatType`: whether the value can be stored as the type.
    fn is_storable(&self, x: &Node, to: TypeId) -> bool {
        let base = self.env.base(to);
        match (&x.kind, self.type_of(x)) {
            (NodeKind::Array(_), _) if base == BaseType::Set => true,
            (NodeKind::Nil, _) => {
                matches!(
                    base,
                    BaseType::Interface | BaseType::ProcPtr | BaseType::Class
                )
            }
            (NodeKind::ProcPtr(p), _) => base == BaseType::ProcPtr && self.fits_proc(to, *p),
            (_, Some(from)) => self.env.is_compatible(to, from, false),
            (_, None) => false,
        }
    }

    /// `CheckCompatProc`.
    fn fits_proc(&self, ty: TypeId, proc: usize) -> bool {
        if ty == self.env.any_method {
            return true;
        }
        match &self.env.get(ty).kind {
            Kind::Proc { decl } => decl.same(&self.script(proc).decl),
            _ => false,
        }
    }

    /// Writes a value as the type `out` (`WriteCalculation`).
    pub(crate) fn gen_to(&mut self, x: &Node, out: TypeId) -> Option<()> {
        if !self.is_storable(x, out) {
            return self.fail(Error::TypeMismatch);
        }
        match &x.kind {
            NodeKind::Call(c) => {
                let from = self.gen_call(c, true)?;
                self.convert(from.unwrap_or(out), out);
            }
            NodeKind::Bin(op, ty, a, b) => {
                let from = self.gen_bin(*op, *ty, a, b)?;
                self.convert(from, out);
            }
            NodeKind::Unary(op, ty, x) => self.gen_unary(*op, *ty, x, out)?,
            _ => {
                let from = self.gen_own(x, Some(out))?;
                self.convert(from, out);
            }
        }
        Some(())
    }

    /// Writes a value as the type it has (`PreWriteOutRec`). `wanted` is the
    /// type for `nil`, `@Proc` and lists, which have none themselves.
    pub(crate) fn gen_own(&mut self, x: &Node, wanted: Option<TypeId>) -> Option<TypeId> {
        let wanted_or_fail = |c: &mut Self| match wanted {
            Some(t) => Some(t),
            None => c.fail(Error::TypeMismatch),
        };
        match &x.kind {
            NodeKind::Const(v) => Some(self.gen_const(v)),
            NodeKind::Nil => {
                let ty = wanted_or_fail(self)?;
                let base = self.env.base(ty);
                let ok = is_string(base)
                    || matches!(
                        base,
                        BaseType::PChar | BaseType::ProcPtr | BaseType::Class | BaseType::Interface
                    );
                if !ok {
                    return self.fail_at(x.pos, Error::TypeMismatch);
                }
                self.emit_const(ty, ConstData::Default);
                Some(ty)
            }
            NodeKind::ProcPtr(p) => {
                let ty = wanted_or_fail(self)?;
                if self.env.base(ty) != BaseType::ProcPtr {
                    return self.fail(Error::TypeMismatch);
                }
                self.emit_const(ty, ConstData::Proc(*p as u32));
                Some(ty)
            }
            NodeKind::Array(items) => {
                let ty = wanted_or_fail(self)?;
                self.gen_array(items, ty)
            }
            NodeKind::Var(v) => {
                if v.path.is_empty() {
                    self.emit(match v.root {
                        Root::Global(g) => Op::LoadGlobal(g),
                        Root::Slot(s) => Op::LoadSlot(s),
                    });
                } else {
                    self.gen_ref(v)?;
                    self.emit(Op::LoadRef);
                }
                Some(v.ty())
            }
            NodeKind::Field(record, field, ty) => {
                self.gen_own(record, None)?;
                self.emit(Op::Field(*field));
                Some(*ty)
            }
            NodeKind::Call(c) => {
                let from = self.gen_call(c, true)?;
                let ty = c.result.or(from)?;
                self.convert(from?, ty);
                Some(ty)
            }
            NodeKind::Bin(op, ty, a, b) => {
                let from = self.gen_bin(*op, *ty, a, b)?;
                self.convert(from, *ty);
                Some(*ty)
            }
            NodeKind::Unary(op, ty, x) => {
                self.gen_unary(*op, *ty, x, *ty)?;
                Some(*ty)
            }
        }
    }

    /// Writes a reference to a variable.
    pub(crate) fn gen_ref(&mut self, v: &Var) -> Option<()> {
        self.emit(match v.root {
            Root::Global(g) => Op::RefGlobal(g),
            Root::Slot(s) => Op::RefSlot(s),
        });
        for (index, _) in &v.path {
            match index {
                Index::Field(n) => self.emit(Op::RefField(*n)),
                Index::Elem(n) => self.emit(Op::RefElem(*n)),
                Index::Value(x) => {
                    let u32 = self.env.base_type(BaseType::U32);
                    self.gen_to(x, u32)?;
                    self.emit(Op::RefElemDyn)
                }
            };
        }
        Some(())
    }

    /// Stores a value in a variable.
    pub(crate) fn gen_assign(&mut self, v: &Var, x: &Node) -> Option<()> {
        let ty = v.ty();
        if v.path.is_empty() {
            self.gen_to(x, ty)?;
            self.emit(match v.root {
                Root::Global(g) => Op::StoreGlobal(g),
                Root::Slot(s) => Op::StoreSlot(s),
            });
            return Some(());
        }
        // A function whose result has to be converted is called before the
        // place to store it is looked up.
        let late = match &x.kind {
            NodeKind::Call(c) => c.call_result.or(c.result) != Some(ty),
            _ => false,
        };
        if late {
            self.gen_to(x, ty)?;
            let temp = self.temp(ty);
            self.emit(Op::StoreSlot(temp));
            self.gen_ref(v)?;
            self.emit(Op::LoadSlot(temp));
        } else {
            self.gen_ref(v)?;
            self.gen_to(x, ty)?;
        }
        self.emit(Op::StoreRef);
        Some(())
    }

    /// The type `array of Variant`, as lists and late bound calls use it.
    pub(crate) fn variant_array(&mut self) -> TypeId {
        let variant = self.env.base_type(BaseType::Variant);
        self.open_array("VARIANT", variant)
    }

    fn gen_array(&mut self, items: &[Node], mut ty: TypeId) -> Option<TypeId> {
        if self.env.base(ty) == BaseType::Set {
            return self.gen_set(items, ty);
        }
        if self.env.base(ty) != BaseType::Array {
            ty = self.variant_array();
        }
        let elem = self.env.elem(ty).map(|e| self.env.resolve(e))?;
        for item in items {
            let own = self.type_of(item);
            let from = self.gen_own(item, own)?;
            self.convert(from, elem);
        }
        let ty_code = self.lower(ty);
        self.emit(Op::MakeArray {
            ty: ty_code,
            len: items.len() as u32,
        });
        Some(ty)
    }

    fn gen_set(&mut self, items: &[Node], ty: TypeId) -> Option<TypeId> {
        let elem = self.env.set_elem(ty).map(|e| self.env.resolve(e))?;
        let base = self.env.base(elem);
        let bits = self.env.set_bits(ty);
        let mut set = vec![0u8; bits.div_ceil(8) as usize];
        for item in items {
            let own = self.type_of(item);
            let own_base = own.map(|t| self.env.base(t));
            let fits = own == Some(elem)
                || own_base
                    .is_some_and(|b| b.is_int() && base.is_int() || is_char(b) && is_char(base));
            if !fits {
                return self.fail_at(item.pos, Error::TypeMismatch);
            }
            let Some(value) = item.as_const().and_then(Value::as_int) else {
                return self.fail(Error::TypeMismatch);
            };
            // The original reads the member as a 32-bit integer.
            let member = value as i32;
            if member < 0 || member as u32 >= bits {
                return self.fail_at(item.pos, Error::TypeMismatch);
            }
            set[member as usize / 8] |= 1 << (member & 7);
        }
        self.emit_const(ty, ConstData::Bytes(set));
        Some(ty)
    }

    /// `DoBinCalc`. Gives the type of what is on the stack.
    fn gen_bin(&mut self, op: Bin, ty: TypeId, a: &Node, b: &Node) -> Option<TypeId> {
        let bin = match op {
            Bin::Add => BinOp::Add,
            Bin::Sub => BinOp::Sub,
            Bin::Mul => BinOp::Mul,
            Bin::Div | Bin::IntDiv => BinOp::Div,
            Bin::Mod => BinOp::Mod,
            Bin::Shl => BinOp::Shl,
            Bin::Shr => BinOp::Shr,
            Bin::And => BinOp::And,
            Bin::Or => BinOp::Or,
            Bin::Xor => BinOp::Xor,
            _ => return self.gen_compare(op, ty, a, b),
        };
        self.gen_to(a, ty)?;
        let mut skip = None;
        if self.env.is_boolean(ty) && matches!(op, Bin::And | Bin::Or) {
            self.emit(Op::Dup);
            skip = Some(self.emit(if op == Bin::And {
                Op::JumpIfFalse(PENDING)
            } else {
                Op::JumpIfTrue(PENDING)
            }));
        }
        let right = self.gen_own(b, Some(ty))?;
        let (left, right) = (self.lower(ty), self.lower(right));
        self.emit(Op::Bin {
            op: bin,
            left,
            right,
        });
        if let Some(skip) = skip {
            self.patch_here(skip);
        }
        Some(ty)
    }

    fn gen_compare(&mut self, op: Bin, ty: TypeId, a: &Node, b: &Node) -> Option<TypeId> {
        let (ta, tb) = (self.type_of(a), self.type_of(b));
        let left = self.gen_own(a, tb)?;
        let class = match b.as_const() {
            Some(Value {
                data: Data::Type(t),
                ..
            }) => Some(*t),
            _ => None,
        };
        if let (Bin::Is | Bin::As, Some(class)) = (op, class) {
            let class = self.lower(class);
            self.emit(if op == Bin::Is {
                Op::Is(class)
            } else {
                Op::CheckClass(class)
            });
            return Some(ty);
        }
        let right = self.gen_own(b, ta)?;
        let op = match op {
            Bin::Ge => CmpOp::Ge,
            Bin::Le => CmpOp::Le,
            Bin::Gt => CmpOp::Gt,
            Bin::Lt => CmpOp::Lt,
            Bin::Ne => CmpOp::Ne,
            Bin::In => CmpOp::In,
            Bin::Eq => CmpOp::Eq,
            _ => return self.fail(Error::TypeMismatch),
        };
        let (left, right) = (self.lower(left), self.lower(right));
        self.emit(Op::Cmp { op, left, right });
        Some(self.env.bool_type)
    }

    /// `DoUnCalc`. The result has the type `out`.
    fn gen_unary(&mut self, op: Unary, ty: TypeId, x: &Node, out: TypeId) -> Option<()> {
        match op {
            Unary::Not => {
                self.gen_to(x, out)?;
                let out = self.lower(out);
                self.emit(if self.env.is_boolean(ty) {
                    Op::BoolNot
                } else {
                    Op::IntNot(out)
                });
            }
            Unary::Minus => {
                self.gen_to(x, out)?;
                let out = self.lower(out);
                self.emit(Op::Neg(out));
            }
            Unary::Cast => {
                let (base, from) = (self.env.base(ty), self.base_of(x));
                let through = base == BaseType::Char && from != Some(BaseType::U8)
                    || base == BaseType::WideChar && from != Some(BaseType::U16);
                // Else the value goes to its destination as it is, and is not
                // cut to the type of the cast. The original has it so.
                let to = if through { ty } else { out };
                let own = self.gen_own(x, Some(to))?;
                self.convert(own, to);
                if through {
                    if !self.env.is_compatible(out, ty, false) {
                        return self.fail(Error::TypeMismatch);
                    }
                    self.convert(ty, out);
                }
            }
        }
        Some(())
    }

    /// `_ProcessFunction`. Gives the type of the result, which is on the stack
    /// if there is one and `wanted` is set.
    pub(crate) fn gen_call(&mut self, call: &Call, wanted: bool) -> Option<Option<TypeId>> {
        let result = call
            .call_result
            .or(call.result)
            .map(|t| self.env.resolve(t));
        if result.is_none() && wanted {
            return self.fail(Error::NoResult);
        }
        // The pointer is read after the parameters, except where finding it
        // takes a calculation.
        let mut pointer = None;
        if let Callee::Value(f) = &call.callee {
            let plain = match &f.kind {
                NodeKind::Var(v) => v.path.iter().all(|(i, _)| !matches!(i, Index::Value(_))),
                _ => false,
            };
            if !plain {
                let ty = self.gen_own(f, None)?;
                let temp = self.temp(ty);
                self.emit(Op::StoreSlot(temp));
                pointer = Some(temp);
            }
        }
        let mut types = vec![0; call.args.len()];
        for (i, arg) in call.args.iter().enumerate().rev() {
            types[i] = self.gen_arg(arg)?;
        }
        match &call.callee {
            Callee::Cast(from, to) => {
                let (from, to) = (self.lower(*from), self.lower(*to));
                self.emit(Op::Cast { from, to });
            }
            Callee::Value(f) => {
                match pointer {
                    Some(temp) => {
                        self.emit(Op::LoadSlot(temp));
                    }
                    None => {
                        self.gen_own(f, None)?;
                    }
                }
                self.emit(Op::CallPtr {
                    args: call.args.len() as u32,
                    result: result.is_some(),
                });
            }
            Callee::Script(p) => {
                self.emit(Op::Call(*p as u32));
            }
            callee => {
                let proc = self.import_proc(callee, &call.args, types, result)?;
                self.emit(Op::Call(proc as u32));
            }
        }
        if result.is_some() && !wanted {
            self.emit(Op::Pop);
        }
        Some(result)
    }

    /// Writes one argument and gives the type which it has.
    fn gen_arg(&mut self, arg: &Arg) -> Option<TypeId> {
        let value = arg.value.as_ref()?;
        let own = self.type_of(value);
        if arg.mode != Mode::In {
            let (NodeKind::Var(v), Some(own), Some(expected)) = (&value.kind, own, arg.expected)
            else {
                return self.fail(Error::TypeMismatch);
            };
            let open_array = self.env.get(expected).name.starts_with("!OPENARRAY");
            if self.env.is_var_incompatible(own, expected) {
                return self.fail_at(value.pos, Error::TypeMismatch);
            }
            if open_array {
                self.gen_own(value, None)?;
                let temp = self.temp(expected);
                self.emit(Op::StoreSlot(temp));
                self.emit(Op::RefSlot(temp));
            } else {
                self.gen_ref(v)?;
            }
            return Some(expected);
        }
        let expected = match arg.expected {
            Some(t) if t == self.env.any_string => {
                let ok = own.is_some_and(|t| {
                    let b = self.env.base(t);
                    is_string(b) || is_char(b) || b == BaseType::Variant
                });
                own.filter(|_| ok)
            }
            Some(t) => Some(t),
            None => own,
        };
        let Some(expected) = expected else {
            return self.fail(Error::TypeMismatch);
        };
        if self.env.base(expected) == BaseType::PChar {
            let string = self.env.base_type(BaseType::String);
            self.gen_to(value, string)?;
            self.convert(string, expected);
        } else {
            self.gen_to(value, expected)?;
        }
        // A type as an argument is a number.
        if self.env.base(expected) == BaseType::Type {
            return Some(self.env.base_type(BaseType::U32));
        }
        Some(expected)
    }

    /// The procedure of the program for something outside of the script. There
    /// is one for each set of types which it is called with.
    pub(crate) fn import_proc(
        &mut self,
        callee: &Callee,
        args: &[Arg],
        types: Vec<TypeId>,
        result: Option<TypeId>,
    ) -> Option<usize> {
        let member = |c: &Self, (class, index): (usize, usize)| {
            let class = &c.env.classes[class];
            (
                class.original.clone(),
                class.members[index].original.clone(),
            )
        };
        let (import, name, names) = match callee {
            Callee::Reg(r) => {
                let reg = &self.env.procs[*r];
                let import = match &reg.source {
                    Source::Builtin(b) => Import::Builtin(*b),
                    Source::Host => Import::Function(reg.original.clone()),
                    Source::Dll(d) => Import::Dll(d.clone()),
                };
                (import, reg.original.clone(), &reg.decl.params)
            }
            Callee::Constructor(class, m) => {
                let class = self.env.classes[*class].original.clone();
                let name = member(self, *m).1;
                let decl = &self.env.member(*m).decl;
                (
                    Import::Constructor {
                        class,
                        name: name.clone(),
                    },
                    name,
                    &decl.params,
                )
            }
            Callee::Method(m) => {
                let (class, name) = member(self, *m);
                let decl = &self.env.member(*m).decl;
                (
                    Import::Method {
                        class,
                        name: name.clone(),
                    },
                    name,
                    &decl.params,
                )
            }
            Callee::Get(m) => {
                let (class, name) = member(self, *m);
                let decl = &self.env.member(*m).decl;
                (
                    Import::PropertyGet {
                        class,
                        name: name.clone(),
                    },
                    name,
                    &decl.params,
                )
            }
            Callee::Set(m) => {
                let (class, name) = member(self, *m);
                let decl = &self.env.member(*m).decl;
                (
                    Import::PropertySet {
                        class,
                        name: name.clone(),
                    },
                    name,
                    &decl.params,
                )
            }
            Callee::Interface(m) => {
                let def = &self.env.interfaces[m.0];
                let method = &def.methods[m.1];
                let import = Import::InterfaceMethod {
                    interface: def.original.clone(),
                    name: method.original.clone(),
                    index: self.env.interface_offset(*m),
                    safecall: method.safecall,
                };
                (import, method.original.clone(), &method.decl.params)
            }
            Callee::Script(_) | Callee::Cast(..) | Callee::Value(_) => return None,
        };
        // `Self` comes before the parameters which the declaration names, and
        // the new value of a property after them.
        let has_self = !matches!(callee, Callee::Reg(_) | Callee::Constructor(..));
        let name_of = |i: usize| match (has_self, i) {
            (true, 0) => "Self".to_string(),
            _ => names
                .get(i - has_self as usize)
                .map_or_else(|| "Value".to_string(), |p| p.name.clone()),
        };
        let params = args.iter().zip(types).enumerate();
        let params = params
            .map(|(i, (a, ty))| (name_of(i), a.mode, ty))
            .collect();
        let proc = ImportProc {
            import,
            name,
            params,
            result,
        };
        let key = format!("{:?}", (&proc.import, &proc.params, &proc.result));
        if let Some(&i) = self.imports.get(&key) {
            return Some(i);
        }
        let index = self.procs.len();
        self.imports.insert(key, index);
        self.procs.push(ProcEntry::Import(proc));
        Some(index)
    }
}
