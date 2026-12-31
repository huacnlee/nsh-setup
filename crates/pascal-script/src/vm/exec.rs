// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! The instructions, after `TPSExec.RunScript` in `uPSRuntime.pas`.

use std::{cell::RefCell, rc::Rc};

use super::{
    Vm,
    error::{Error, ErrorCode, Location},
    host::Host,
    ops::Runtime,
    value::{Place, ProcRef, Root, Value},
};
use crate::{
    base::BaseType,
    bytecode::{Import, Mode, NO_TARGET, Op, Proc, ProcKind, Target, Type, TypeId},
};

type Result<T> = std::result::Result<T, Error>;

/// How often the host and the script may call each other within each other.
pub(super) const MAX_HOST_DEPTH: u32 = 64;
const MAX_FRAMES: usize = 1 << 20;
const MAX_STACK: usize = 1 << 24;

/// A running procedure.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    proc: u32,
    pc: u32,
    /// Where the local variables begin on the stack.
    base: usize,
}

/// A `try` which is not over (`TPSExceptionHandler`).
#[derive(Clone, Debug)]
pub(super) struct Handler {
    /// How many frames there are with the one of the `try`.
    frames: usize,
    stack: usize,
    /// The parts which have not run.
    finally: Target,
    except: Target,
    finally2: Target,
    end: Target,
    /// The `exit` which waits until `finally` has run.
    exit: Option<Target>,
    /// Whether the `except` part runs.
    in_except: bool,
    /// The error which the `except` part handles.
    pub(super) caught: Option<Error>,
}

/// Takes a target, so that it is used only once.
fn take(target: &mut Target) -> Option<Target> {
    let t = std::mem::replace(target, NO_TARGET);
    (t != NO_TARGET).then_some(t)
}

/// Goes from a value down its path to a part.
fn part<'a>(mut value: &'a Value, path: &[u32]) -> Result<&'a Value> {
    for &i in path {
        value = match value {
            Value::Record(v) | Value::StaticArray(v) => {
                v.get(i as usize).ok_or_else(out_of_range)?
            }
            _ => return Err(Error::mismatch()),
        };
    }
    Ok(value)
}

fn part_mut<'a>(mut value: &'a mut Value, path: &[u32]) -> Result<&'a mut Value> {
    for &i in path {
        value = match value {
            Value::Record(v) | Value::StaticArray(v) => Rc::make_mut(v)
                .get_mut(i as usize)
                .ok_or_else(out_of_range)?,
            _ => return Err(Error::mismatch()),
        };
    }
    Ok(value)
}

fn out_of_range() -> Error {
    Error::new(ErrorCode::OutOfRange, "")
}

fn bad_index(kind: &str, index: u32, len: usize) -> Error {
    // The original prints the index with a sign.
    Error::custom(format!(
        "{kind} index out of bounds ({}). Length is {len}.",
        index as i32
    ))
}

impl Vm {
    fn frame(&self) -> Result<&Frame> {
        self.frames.last().ok_or_else(Error::stack)
    }

    fn pop(&mut self) -> Result<Value> {
        self.stack.pop().ok_or_else(Error::stack)
    }

    fn pop_ref(&mut self) -> Result<Place> {
        match self.pop()? {
            Value::Ref(p) => Ok(*p),
            _ => Err(Error::null_pointer()),
        }
    }

    /// Runs `f` with the value at a place.
    pub(super) fn with<R>(&self, place: &Place, f: impl FnOnce(&Value) -> Result<R>) -> Result<R> {
        match &place.root {
            Root::Global(g) => f(part(
                self.globals.get(*g as usize).ok_or_else(out_of_range)?,
                &place.path,
            )?),
            Root::Stack(s) => f(part(
                self.stack.get(*s).ok_or_else(Error::stack)?,
                &place.path,
            )?),
            Root::Element(items, i) => {
                let items = items.borrow();
                f(part(
                    items.get(*i as usize).ok_or_else(out_of_range)?,
                    &place.path,
                )?)
            }
        }
    }

    /// Runs `f` with the value at a place, to change it.
    pub(super) fn with_mut<R>(
        &mut self,
        place: &Place,
        f: impl FnOnce(&mut Value) -> Result<R>,
    ) -> Result<R> {
        let path = &place.path;
        match &place.root {
            Root::Global(g) => f(part_mut(
                self.globals.get_mut(*g as usize).ok_or_else(out_of_range)?,
                path,
            )?),
            Root::Stack(s) => f(part_mut(
                self.stack.get_mut(*s).ok_or_else(Error::stack)?,
                path,
            )?),
            Root::Element(items, i) => {
                let mut items = items.borrow_mut();
                f(part_mut(
                    items.get_mut(*i as usize).ok_or_else(out_of_range)?,
                    path,
                )?)
            }
        }
    }

    pub(super) fn load(&self, place: &Place) -> Result<Value> {
        self.with(place, |v| Ok(v.clone()))
    }

    pub(super) fn store(&mut self, place: &Place, value: Value) -> Result<()> {
        // The old value is dropped after the place is free again.
        let old = self.with_mut(place, |v| Ok(std::mem::replace(v, value)))?;
        drop(old);
        Ok(())
    }

    /// Where a slot is on the stack.
    fn slot(&self, slot: i32) -> Result<usize> {
        let base = self.frame()?.base as i64;
        usize::try_from(base + slot as i64)
            .ok()
            .filter(|&i| i < self.stack.len())
            .ok_or_else(Error::stack)
    }

    /// A reference to a slot, or the one which the slot holds.
    fn slot_ref(&self, slot: i32) -> Result<Place> {
        let i = self.slot(slot)?;
        Ok(match &self.stack[i] {
            Value::Ref(p) => (**p).clone(),
            _ => Place {
                root: Root::Stack(i),
                path: vec![],
            },
        })
    }

    /// Runs a procedure until it returns, or until an error which it does not
    /// handle.
    pub(super) fn run(&mut self, host: &mut dyn Host, proc: u32) -> Result<()> {
        let rt = self.rt.clone();
        let (frames, handlers) = (self.frames.len(), self.handlers.len());
        let mut step = self.enter(&rt, host, proc);
        loop {
            if let Err(mut e) = step {
                if e.location.is_none() {
                    e.location = Some(self.location(&rt));
                }
                self.raise(e, handlers)?;
            }
            if self.frames.len() <= frames {
                return Ok(());
            }
            step = self.steps(&rt, host, frames);
        }
    }

    /// Where the script is.
    fn location(&self, rt: &Runtime) -> Location {
        let Some(frame) = self.frames.last() else {
            return Location::default();
        };
        let op = frame.pc.saturating_sub(1);
        let mut location = Location {
            proc: frame.proc,
            op,
            line: 0,
            column: 0,
        };
        if let ProcKind::Script { lines, .. } = &rt.program.procs[frame.proc as usize].kind {
            let next = lines.partition_point(|l| l.op <= op);
            if let Some(line) = next.checked_sub(1).map(|i| lines[i]) {
                (location.line, location.column) = (line.line, line.column);
            }
        }
        location
    }

    /// `ExceptionProc`: goes to the handler for an error, or gives it back.
    fn raise(&mut self, error: Error, floor: usize) -> Result<()> {
        while self.handlers.len() > floor {
            let Some(h) = self.handlers.last_mut() else {
                break;
            };
            self.stack.truncate(h.stack);
            self.frames.truncate(h.frames);
            let target = if let Some(t) = take(&mut h.finally) {
                self.pending = Some(error);
                t
            } else if let Some(t) = take(&mut h.except) {
                h.in_except = true;
                h.caught = Some(error);
                self.pending = None;
                t
            } else if let Some(t) = take(&mut h.finally2) {
                self.pending = Some(error);
                t
            } else {
                self.handlers.pop();
                continue;
            };
            if let Some(frame) = self.frames.last_mut() {
                frame.pc = target;
            }
            return Ok(());
        }
        self.pending = None;
        Err(error)
    }

    /// Calls a procedure whose arguments are on the stack.
    fn enter(&mut self, rt: &Rc<Runtime>, host: &mut dyn Host, proc: u32) -> Result<()> {
        let Some(p) = rt.program.procs.get(proc as usize) else {
            return Err(Error::new(ErrorCode::OutOfProcRange, ""));
        };
        let ProcKind::Script { locals, .. } = &p.kind else {
            return self.call_import(rt, host, p);
        };
        if self.stack.len() < p.params.len() {
            return Err(Error::stack());
        }
        if self.frames.len() >= MAX_FRAMES || self.stack.len() + locals.len() > MAX_STACK {
            return Err(Error::out_of_memory());
        }
        let base = self.stack.len();
        for &local in locals {
            let value = rt.default(local)?;
            self.stack.push(value);
        }
        self.frames.push(Frame { proc, pc: 0, base });
        Ok(())
    }

    fn call_import(&mut self, rt: &Rc<Runtime>, host: &mut dyn Host, p: &Proc) -> Result<()> {
        let ProcKind::Import(import) = &p.kind else {
            return Err(Error::mismatch());
        };
        let mut args = Vec::with_capacity(p.params.len());
        for _ in &p.params {
            args.push(self.pop()?);
        }
        if let Import::Builtin(b) = import {
            let types: Vec<TypeId> = p.params.iter().map(|p| p.ty).collect();
            let result = self.builtin(rt, host, *b, args, &types)?;
            if let Some(ty) = p.result {
                let base = rt.base(ty);
                self.stack.push(match result {
                    Value::Int(v) if base.is_int() || base == BaseType::WideChar => {
                        Value::Int(base.truncate(v))
                    }
                    Value::None => rt.default(ty)?,
                    v => rt.fit(v, ty)?,
                });
            }
            return Ok(());
        }

        // The host gets the values behind references, and gives new ones back.
        let mut places = vec![];
        for (i, param) in p.params.iter().enumerate() {
            if param.mode != Mode::In {
                let Value::Ref(place) = &args[i] else {
                    return Err(Error::null_pointer());
                };
                let place = (**place).clone();
                args[i] = self.load(&place)?;
                places.push((i, place));
            }
        }
        // The original has another error for the properties of nil than for its methods.
        let object = |args: &[Value], error: fn() -> Error| match args.first() {
            Some(Value::Object(o)) if !o.is_nil() => Ok(*o),
            _ => Err(error()),
        };
        let result = match import {
            Import::Builtin(_) => None,
            Import::Function(_) => host.call_function(self, p, &mut args)?,
            Import::Dll(d) => host.call_dll(self, d, p, &mut args)?,
            Import::Constructor { class, .. } => {
                Some(Value::Object(host.construct(self, class, p, &mut args)?))
            }
            Import::Method { class, .. } => {
                let object = object(&args, Error::null_pointer)?;
                host.call_method(self, object, class, p, &mut args[1..])?
            }
            Import::PropertyGet { class, name } => {
                let object = object(&args, Error::could_not_call)?;
                Some(host.get_property(self, object, class, name, &args[1..])?)
            }
            Import::PropertySet { class, name } => {
                let object = object(&args, Error::could_not_call)?;
                let value = args.pop().ok_or_else(Error::stack)?;
                let index = args.get(1..).ok_or_else(Error::stack)?;
                host.set_property(self, object, class, name, index, value)?;
                None
            }
            Import::InterfaceMethod {
                interface,
                index,
                safecall,
                ..
            } => {
                let Some(Value::Interface(Some(object))) = args.first().cloned() else {
                    return Err(Error::null_pointer());
                };
                let args = &mut args[1..];
                host.call_interface(self, &object, interface, *index, *safecall, p, args)?
            }
        };
        for (i, place) in places {
            let value = rt.fit(std::mem::take(&mut args[i]), p.params[i].ty)?;
            self.store(&place, value)?;
        }
        if let Some(ty) = p.result {
            self.stack.push(match result {
                Some(v) => rt.fit(v, ty)?,
                None => rt.default(ty)?,
            });
        }
        Ok(())
    }

    /// `ret`. A `finally` around it runs first, and then the instruction again.
    fn ret(&mut self, rt: &Runtime, frame: Frame) -> Result<()> {
        while let Some(h) = self.handlers.last_mut()
            && h.frames >= self.frames.len()
        {
            self.stack.truncate(h.stack);
            let target = take(&mut h.finally).or_else(|| take(&mut h.finally2));
            match target {
                Some(t) => {
                    h.exit = Some(frame.pc - 1);
                    self.jump(t);
                    return Ok(());
                }
                None => {
                    self.handlers.pop();
                }
            }
        }
        let p = &rt.program.procs[frame.proc as usize];
        let result = match p.result {
            Some(_) => Some(std::mem::take(&mut self.stack[frame.base])),
            None => None,
        };
        self.stack.truncate(frame.base - p.params.len());
        self.frames.pop();
        self.stack.extend(result);
        Ok(())
    }

    fn jump(&mut self, target: Target) {
        if let Some(frame) = self.frames.last_mut() {
            frame.pc = target;
        }
    }

    /// The instruction at the end of a part of a `try`.
    fn end_try(&mut self, part: u8) -> Result<()> {
        let frames = self.frames.len();
        let h = self.handlers.last_mut().filter(|h| h.frames == frames);
        let h = h.ok_or_else(out_of_range)?;
        let next = match part {
            0 => take(&mut h.finally).or_else(|| take(&mut h.finally2)),
            1 if self.pending.is_some() && h.except != NO_TARGET => {
                h.in_except = true;
                h.caught = self.pending.take();
                take(&mut h.except)
            }
            1 => take(&mut h.finally2),
            2 => {
                h.except = NO_TARGET;
                h.in_except = false;
                take(&mut h.finally2)
            }
            _ => None,
        };
        if let Some(t) = next {
            self.jump(t);
            return Ok(());
        }
        let target = h.exit.unwrap_or(h.end);
        self.handlers.pop();
        if part != 2
            && let Some(e) = self.pending.take()
        {
            return Err(e);
        }
        self.jump(target);
        Ok(())
    }

    /// `RaiseLastException`.
    pub(super) fn raise_last(&mut self) -> Result<()> {
        match self.handlers.last_mut() {
            Some(h) if h.in_except => match h.caught.clone() {
                Some(e) => Err(e),
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// Turns a reference to a variable into one to a field or an element.
    fn element(&self, mut place: Place, index: u32) -> Result<Place> {
        enum Step {
            Path,
            Items(Rc<RefCell<Vec<Value>>>),
        }
        let step = self.with(&place, |v| match v {
            Value::Record(v) if (index as usize) < v.len() => Ok(Step::Path),
            Value::Record(_) => Err(out_of_range()),
            Value::StaticArray(v) if (index as usize) < v.len() => Ok(Step::Path),
            Value::StaticArray(v) => Err(bad_index("Static array", index, v.len())),
            Value::Array(Some(v)) => {
                let len = v.borrow().len();
                if (index as usize) < len {
                    Ok(Step::Items(v.clone()))
                } else {
                    Err(bad_index("Array", index, len))
                }
            }
            Value::Array(None) => Err(bad_index("Array", index, 0)),
            _ => Err(Error::mismatch()),
        })?;
        Ok(match step {
            Step::Path => {
                place.path.push(index);
                place
            }
            Step::Items(items) => Place {
                root: Root::Element(items, index),
                path: vec![],
            },
        })
    }

    /// Runs instructions until the procedure at `floor` returns.
    fn steps(&mut self, rt: &Rc<Runtime>, host: &mut dyn Host, floor: usize) -> Result<()> {
        while self.frames.len() > floor {
            let depth = self.frames.len();
            let proc = &rt.program.procs[self.frame()?.proc as usize];
            let ProcKind::Script { code, .. } = &proc.kind else {
                return Err(Error::mismatch());
            };
            // The procedure is the same until a call or a return.
            while self.frames.len() == depth {
                let Some(frame) = self.frames.last_mut() else {
                    return Ok(());
                };
                let Some(op) = code.get(frame.pc as usize) else {
                    return Err(out_of_range());
                };
                frame.pc += 1;
                let frame = *frame;
                self.step(rt, host, proc, frame, op)?;
                if matches!(op, Op::Ret | Op::Call(_)) {
                    break;
                }
            }
        }
        Ok(())
    }

    #[inline]
    fn step(
        &mut self,
        rt: &Rc<Runtime>,
        host: &mut dyn Host,
        proc: &Proc,
        frame: Frame,
        op: &Op,
    ) -> Result<()> {
        if self.stack.len() >= MAX_STACK {
            return Err(Error::out_of_memory());
        }
        match *op {
            Op::Const(c) => {
                let value = rt.constant(&rt.program.consts[c as usize])?;
                self.stack.push(value);
            }
            Op::LoadSlot(s) => {
                let value = match &self.stack[self.slot(s)?] {
                    Value::Ref(p) => self.load(p)?,
                    v => v.clone(),
                };
                self.stack.push(value);
            }
            Op::StoreSlot(s) => {
                let value = self.pop()?;
                let place = self.slot_ref(s)?;
                self.store(&place, value)?;
            }
            Op::RefSlot(s) => {
                let place = self.slot_ref(s)?;
                self.stack.push(place.into());
            }
            Op::SetSlot(s) => {
                let value = self.pop()?;
                let slot = self.slot(s)?;
                self.stack[slot] = value;
            }
            Op::LoadGlobal(g) => self.stack.push(self.globals[g as usize].clone()),
            Op::StoreGlobal(g) => {
                let value = self.pop()?;
                self.globals[g as usize] = value;
            }
            Op::RefGlobal(g) => {
                self.stack.push(
                    Place {
                        root: Root::Global(g),
                        path: vec![],
                    }
                    .into(),
                );
            }
            Op::RefField(i) | Op::RefElem(i) => {
                let place = self.pop_ref()?;
                let place = self.element(place, i)?;
                self.stack.push(place.into());
            }
            Op::RefElemDyn => {
                let Value::Int(i) = self.pop()? else {
                    return Err(Error::mismatch());
                };
                let place = self.pop_ref()?;
                let place = self.element(place, i as u32)?;
                self.stack.push(place.into());
            }
            Op::Field(i) => {
                let value = self.pop()?;
                let value = part(&value, &[i])?.clone();
                self.stack.push(value);
            }
            Op::LoadRef => {
                let place = self.pop_ref()?;
                let value = self.load(&place)?;
                self.stack.push(value);
            }
            Op::StoreRef => {
                let value = self.pop()?;
                let place = self.pop_ref()?;
                self.store(&place, value)?;
            }
            Op::Convert { from, to } => {
                let value = self.pop()?;
                let value = match (&value, rt.ty(to)) {
                    (Value::Object(o), Type::Interface { name, guid }) => {
                        let found = match o.is_nil() {
                            true => None,
                            false => host.object_interface(*o, name, guid),
                        };
                        let error = Error::new(ErrorCode::InterfaceNotSupported, "");
                        Value::Interface(Some(found.ok_or(error)?))
                    }
                    _ => rt.convert(value, from, to)?,
                };
                self.stack.push(value);
            }
            Op::New(ty) => {
                let value = rt.default(ty)?;
                self.stack.push(value);
            }
            Op::Pop => {
                self.pop()?;
            }
            Op::Dup => {
                let value = self.stack.last().ok_or_else(Error::stack)?.clone();
                self.stack.push(value);
            }
            Op::Bin { op, left, right } => {
                let b = self.pop()?;
                let a = self.pop()?;
                let value = rt.calc(op, a, left, b, right)?;
                self.stack.push(value);
            }
            Op::Cmp { op, left, right } => {
                let b = self.pop()?;
                let a = self.pop()?;
                let value = rt.compare(op, a, left, b, right)?;
                self.stack.push(value.into());
            }
            Op::Is(ty) => {
                let value = self.pop()?;
                let is = self.is_instance(rt, host, &value, ty)?;
                self.stack.push(is.into());
            }
            Op::CheckClass(ty) => {
                let value = self.pop()?;
                let nil = value.as_object().is_some_and(|o| o.is_nil());
                if !nil && !self.is_instance(rt, host, &value, ty)? {
                    return Err(Error::mismatch());
                }
                self.stack.push(value);
            }
            Op::Cast { from: _, to } => {
                let value = self.pop()?;
                let value = self.cast(rt, host, value, to)?;
                self.stack.push(value);
            }
            Op::Neg(ty) => {
                let value = self.pop()?;
                self.stack.push(rt.neg(value, ty)?);
            }
            Op::BoolNot => {
                let value = self.pop()?;
                self.stack.push(rt.bool_not(value)?);
            }
            Op::IntNot(ty) => {
                let value = self.pop()?;
                self.stack.push(rt.int_not(value, ty)?);
            }
            Op::Jump(t) => self.jump(t),
            Op::JumpIfTrue(t) | Op::JumpIfFalse(t) => {
                let Value::Int(v) = self.pop()? else {
                    return Err(Error::new(ErrorCode::InvalidType, ""));
                };
                if (v != 0) == matches!(op, Op::JumpIfTrue(_)) {
                    self.jump(t);
                }
            }
            Op::Call(p) => self.enter(rt, host, p)?,
            Op::CallPtr { args, result } => self.call_pointer(rt, host, args as usize, result)?,
            Op::Ret => self.ret(rt, frame)?,
            Op::MakeArray { ty: _, len } => {
                let at = self
                    .stack
                    .len()
                    .checked_sub(len as usize)
                    .ok_or_else(Error::stack)?;
                let items = self.stack.split_off(at);
                self.stack.push(Value::array(items));
            }
            Op::AddSlot(s, n) => {
                let ty = match (&proc.kind, usize::try_from(s)) {
                    (ProcKind::Script { locals, .. }, Ok(s)) => locals.get(s).copied(),
                    _ => proc.params.get((-1 - s as i64) as usize).map(|p| p.ty),
                };
                let base = rt.base(ty.ok_or_else(Error::stack)?);
                let place = self.slot_ref(s)?;
                self.with_mut(&place, |v| match v {
                    Value::Int(v) => {
                        *v = base.truncate(v.wrapping_add(n as i64));
                        Ok(())
                    }
                    _ => Err(Error::mismatch()),
                })?;
            }
            Op::Try {
                finally,
                except,
                finally2,
                end,
            } => self.handlers.push(Handler {
                frames: self.frames.len(),
                stack: self.stack.len(),
                finally,
                except,
                finally2,
                end,
                exit: None,
                in_except: false,
                caught: None,
            }),
            Op::EndTry(part) => self.end_try(part)?,
        }
        Ok(())
    }

    fn is_instance(
        &self,
        rt: &Runtime,
        host: &mut dyn Host,
        value: &Value,
        ty: TypeId,
    ) -> Result<bool> {
        match (value, rt.ty(ty)) {
            (Value::Object(o), Type::Class(class)) => {
                Ok(!o.is_nil() && host.is_instance(*o, class))
            }
            _ => Err(Error::mismatch()),
        }
    }

    /// `CastProc`.
    fn cast(&self, rt: &Runtime, host: &mut dyn Host, value: Value, to: TypeId) -> Result<Value> {
        match (&value, rt.ty(to)) {
            (Value::Interface(i), Type::Interface { name, guid }) => {
                let found = i.as_ref().and_then(|i| host.query_interface(i, name, guid));
                let found = found.ok_or_else(|| Error::custom("Cannot cast an interface"))?;
                Ok(Value::Interface(Some(found)))
            }
            (Value::Object(o), Type::Interface { name, guid }) => {
                let found = if o.is_nil() {
                    None
                } else {
                    host.object_interface(*o, name, guid)
                };
                let found = found.ok_or_else(|| Error::custom("Cannot cast an interface"))?;
                Ok(Value::Interface(Some(found)))
            }
            (Value::Object(o), Type::Class(class)) => {
                if o.is_nil() || host.is_instance(*o, class) {
                    Ok(value)
                } else {
                    Err(Error::custom("Cannot cast an object"))
                }
            }
            _ => Err(Error::mismatch()),
        }
    }

    /// Calls the procedure pointer on the stack.
    fn call_pointer(
        &mut self,
        rt: &Rc<Runtime>,
        host: &mut dyn Host,
        count: usize,
        result: bool,
    ) -> Result<()> {
        let Value::Proc(pointer) = self.pop()? else {
            return Err(Error::mismatch());
        };
        match pointer {
            ProcRef::Nil => Err(Error::null_pointer()),
            ProcRef::Script(p) => {
                // The types were the same when the pointer was taken, but a number
                // can become a pointer as well.
                let proc = rt.program.procs.get(p as usize);
                let fits = proc.is_some_and(|p| {
                    p.params.len() == count
                        && p.result.is_some() == result
                        && matches!(p.kind, ProcKind::Script { .. })
                });
                if fits {
                    self.enter(rt, host, p)
                } else {
                    Err(Error::mismatch())
                }
            }
            ProcRef::Host(id) => {
                let mut args = vec![];
                let mut places = vec![];
                for i in 0..count {
                    let mut value = self.pop()?;
                    if let Value::Ref(place) = &value {
                        let place = (**place).clone();
                        value = self.load(&place)?;
                        places.push((i, place));
                    }
                    args.push(value);
                }
                let value = host.call_proc(self, id, &mut args)?;
                for (i, place) in places {
                    self.store(&place, std::mem::take(&mut args[i]))?;
                }
                if result {
                    self.stack.push(value.unwrap_or(Value::Int(0)));
                }
                Ok(())
            }
        }
    }
}
