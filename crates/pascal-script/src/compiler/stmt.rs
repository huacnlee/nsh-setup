// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! Statements, after `ProcessSub` in `uPSCompiler.pas`.

use super::{
    Compiler,
    codegen::PENDING,
    consts::{Bin, Data, Value},
    expr::{Node, NodeKind, Root, Var, Wanted},
    lexer::Token,
    messages::{Error, Position},
    parse::MAX_CHAIN,
    types::{Kind, TypeId},
};
use crate::{
    base::BaseType,
    bytecode::{BinOp, CmpOp, Line, NO_TARGET, Op},
};

/// Where a statement is (`TSubType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// The body of the script.
    Main,
    /// The body of a procedure.
    Proc,
    /// `begin` ... `end` within a body.
    Sub,
    /// One statement.
    One,
    /// One statement after which `else` may follow.
    OneIf,
    CaseElse,
    Repeat,
    Try,
    /// The part after `except` or `finally`.
    TryEnd,
}

impl Block {
    fn is_one(self) -> bool {
        matches!(self, Block::One | Block::OneIf)
    }
}

/// The jumps out of a loop which wait for their target.
#[derive(Default)]
pub(crate) struct Loop {
    breaks: Vec<usize>,
    continues: Vec<usize>,
}

/// What `Break` and `Continue` have to leave.
#[derive(Clone, Copy, Default)]
pub(crate) struct Nesting {
    tries: u32,
    handlers: u32,
}

impl Compiler {
    fn mark_line(&mut self) {
        let pos = self.lex.position();
        let (line, column) = self.line_column(pos.offset);
        let op = self.here();
        let lines = &mut self.current_mut().lines;
        match lines.last_mut() {
            Some(last) if last.op == op => *last = Line { op, line, column },
            _ => lines.push(Line { op, line, column }),
        }
    }

    /// A number which grows with the source, to see which labels lie within a
    /// block.
    fn mark(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    /// `HasInvalidJumps`: a jump into or out of the block which began at
    /// `start`.
    fn check_jumps(&mut self, start: u32) -> Option<()> {
        let proc = self.current();
        let within = |seq: u32| seq >= start;
        let invalid = proc.gotos.iter().any(|g| {
            within(g.seq)
                != proc.labels[g.label]
                    .place
                    .is_some_and(|(seq, _)| within(seq))
        });
        if invalid {
            self.fail(Error::InvalidJump)
        } else {
            Some(())
        }
    }

    /// `ProcessSub`: the statements of a block.
    pub(crate) fn block(&mut self, block: Block) -> Option<()> {
        self.nested(|c| c.block_inner(block))
    }

    fn block_inner(&mut self, block: Block) -> Option<()> {
        if matches!(block, Block::Proc | Block::Main | Block::Sub) {
            self.next();
        }
        loop {
            match self.token() {
                Token::Goto => self.goto()?,
                Token::With => self.with()?,
                Token::Try => self.try_block()?,
                Token::Finally | Token::Except => {
                    if matches!(block, Block::Try | Block::TryEnd) {
                        break;
                    }
                    return self.fail(Error::EndExpected);
                }
                Token::Begin => {
                    self.block(Block::Sub)?;
                    self.next();
                }
                Token::Semicolon => {
                    if block.is_one() {
                        break;
                    }
                    self.next();
                    continue;
                }
                Token::Until => {
                    self.mark_line();
                    if block == Block::Repeat {
                        break;
                    }
                    return self.fail(Error::IdentifierExpected);
                }
                Token::Else => {
                    if block == Block::OneIf {
                        break;
                    }
                    return self.fail(Error::IdentifierExpected);
                }
                Token::Repeat => self.repeat()?,
                Token::For => self.for_loop()?,
                Token::While => self.while_loop()?,
                Token::Exit => {
                    self.mark_line();
                    self.emit(Op::Ret);
                    self.next();
                }
                Token::Case => self.case()?,
                Token::If => self.if_else()?,
                Token::OpenRound | Token::Identifier => {
                    if !self.label()? {
                        match self.lex.text.as_str() {
                            "BREAK" => self.leave_loop(false)?,
                            "CONTINUE" => self.leave_loop(true)?,
                            _ => self.simple_statement()?,
                        }
                    }
                }
                Token::End => {
                    if matches!(block, Block::Repeat | Block::Try) {
                        return self.fail(Error::IdentifierExpected);
                    }
                    break;
                }
                Token::Eof => return self.fail(Error::UnexpectedEndOfFile),
                _ => return self.fail(Error::IdentifierExpected),
            }
            if block.is_one() {
                break;
            }
        }
        match block {
            Block::Main | Block::Proc => {
                self.mark_line();
                self.emit(Op::Ret);
                self.next();
                if block == Block::Main {
                    self.expect(Token::Period, Error::PeriodExpected)
                } else {
                    self.expect(Token::Semicolon, Error::SemicolonExpected)
                }
            }
            Block::One | Block::OneIf
                if !matches!(self.token(), Token::Else | Token::End | Token::Semicolon) =>
            {
                self.fail(Error::SemicolonExpected)
            }
            _ => Some(()),
        }
    }

    /// `_ProcessLabel`: whether a label stands here.
    fn label(&mut self) -> Option<bool> {
        let name = &self.lex.text;
        let found = self.current().labels.iter().position(|l| l.name == *name);
        let Some(i) = found else { return Some(false) };
        let place = (self.mark(), self.here());
        self.current_mut().labels[i].place = Some(place);
        self.next();
        self.expect(Token::Colon, Error::ColonExpected)?;
        Some(true)
    }

    fn goto(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let name = &self.lex.text;
        let found = self.current().labels.iter().position(|l| l.name == *name);
        let Some(label) = found else {
            return self.fail(Error::UnknownIdentifier(self.lex.original.clone()));
        };
        self.next();
        let op = self.emit(Op::Jump(PENDING));
        let seq = self.mark();
        self.current_mut()
            .gotos
            .push(super::Goto { op, label, seq });
        Some(())
    }

    fn leave_loop(&mut self, next: bool) -> Option<()> {
        if self.loops.is_none() {
            return self.fail(Error::NotInLoop);
        }
        // As the original: the first of these ends the block of the `try` and
        // goes on after it, so that the jump out of the loop is not reached.
        for _ in 0..self.nesting.handlers {
            self.emit(Op::EndTry(1));
        }
        for _ in 0..self.nesting.tries {
            self.emit(Op::EndTry(0));
            self.emit(Op::EndTry(1));
        }
        let jump = self.emit(Op::Jump(PENDING));
        if let Some(l) = &mut self.loops {
            if next {
                l.continues.push(jump)
            } else {
                l.breaks.push(jump)
            }
        }
        self.next();
        Some(())
    }

    /// `ProcessIdentifier`: an assignment or a call.
    fn simple_statement(&mut self) -> Option<()> {
        self.mark_line();
        let target = self.calc()?;
        match &target.kind {
            NodeKind::Var(v) => {
                self.expect(Token::Assignment, Error::AssignmentExpected)?;
                let value = self.calc()?;
                self.gen_assign(v, &value)
            }
            NodeKind::Call(c) => self.gen_call(c, false).map(|_| ()),
            _ => self.fail(Error::VariableExpected),
        }
    }

    /// Runs the body of a loop. Gives the jumps out of it.
    fn loop_body(&mut self, block: Block) -> Option<Loop> {
        let outer = self.loops.replace(Loop::default());
        let nesting = std::mem::take(&mut self.nesting);
        let done = self.block(block);
        self.nesting = nesting;
        let inner = std::mem::replace(&mut self.loops, outer);
        done?;
        inner
    }

    fn end_loop(&mut self, jumps: Loop, next: u32) {
        for j in jumps.breaks {
            self.patch_here(j);
        }
        for j in jumps.continues {
            self.patch(j, next);
        }
    }

    fn condition(&mut self, x: &Node) -> Option<()> {
        self.gen_to(x, self.env.bool_type)
    }

    fn while_loop(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let x = self.calc()?;
        if !self.is(Token::Do) {
            return self.fail(Error::DoExpected);
        }
        let start = self.here();
        self.condition(&x)?;
        self.next();
        let leave = self.emit(Op::JumpIfFalse(PENDING));
        let mark = self.mark();
        let jumps = self.loop_body(Block::One)?;
        self.mark_line();
        self.emit(Op::Jump(start));
        self.patch_here(leave);
        self.end_loop(jumps, start);
        self.check_jumps(mark)
    }

    fn repeat(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let start = self.here();
        let mark = self.mark();
        let jumps = self.loop_body(Block::Repeat)?;
        self.next();
        let x = self.calc()?;
        let next = self.here();
        self.condition(&x)?;
        self.emit(Op::JumpIfFalse(start));
        self.end_loop(jumps, next);
        self.check_jumps(mark)
    }

    fn for_loop(&mut self) -> Option<()> {
        use BaseType::*;
        self.mark_line();
        self.next();
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let x = self.get_identifier(Wanted::Variable)?;
        let counts =
            |b: Option<BaseType>| b.is_some_and(|b| b.is_int() || matches!(b, Variant | Enum));
        let Some(ty) = self.type_of(&x).filter(|&t| counts(Some(self.env.base(t)))) else {
            return self.fail(Error::TypeMismatch);
        };
        self.expect(Token::Assignment, Error::AssignmentExpected)?;
        let NodeKind::Var(var) = &x.kind else {
            return self.fail(Error::VariableExpected);
        };
        let first = self.calc()?;
        let down = match self.token() {
            Token::To => false,
            Token::DownTo => true,
            _ => return self.fail(Error::ToExpected),
        };
        self.next();
        let last = self.calc()?;
        if !counts(self.base_of(&last)) {
            return self.fail(Error::TypeMismatch);
        }
        self.expect(Token::Do, Error::DoExpected)?;
        self.gen_assign(var, &first)?;

        let start = self.here();
        self.gen_own(&x, None)?;
        let right = self.gen_own(&last, None)?;
        let (left, right) = (self.lower(ty), self.lower(right));
        self.emit(Op::Cmp {
            op: if down { CmpOp::Ge } else { CmpOp::Le },
            left,
            right,
        });
        let empty = self.emit(Op::JumpIfFalse(PENDING));
        let mark = self.mark();
        let jumps = self.loop_body(Block::One)?;

        // The counter does not run over the end of its type.
        let next = self.here();
        let mut leave = None;
        if let Some(limit) = self.limit(ty, down) {
            self.gen_own(&x, None)?;
            self.gen_own(
                &Node::new(Position::default(), NodeKind::Const(limit)),
                None,
            )?;
            self.emit(Op::Cmp {
                op: CmpOp::Eq,
                left,
                right: left,
            });
            leave = Some(self.emit(Op::JumpIfTrue(PENDING)));
        }
        self.gen_step(var, ty, down)?;
        self.emit(Op::Jump(start));
        self.patch_here(empty);
        if let Some(leave) = leave {
            self.patch_here(leave);
        }
        self.end_loop(jumps, next);
        self.check_jumps(mark)
    }

    /// The last value which a counter can have.
    fn limit(&self, ty: TypeId, down: bool) -> Option<Value> {
        use BaseType::*;
        let base = self.env.base(ty);
        let (low, high) = match base {
            Enum => match self.env.get(ty).kind {
                Kind::Enum { high } => (0, high as i64),
                _ => return None,
            },
            U8 | U16 | U32 | U64 => (0, base.truncate(-1)),
            S8 => (i8::MIN as i64, i8::MAX as i64),
            S16 => (i16::MIN as i64, i16::MAX as i64),
            S32 => (i32::MIN as i64, i32::MAX as i64),
            S64 => (i64::MIN, i64::MAX),
            _ => return None,
        };
        Some(Value {
            ty,
            data: Data::Int(if down { low } else { high }),
        })
    }

    fn gen_step(&mut self, var: &Var, ty: TypeId, down: bool) -> Option<()> {
        let base = self.env.base(ty);
        if let (Root::Slot(slot), true) = (var.root, var.path.is_empty())
            && base != BaseType::Variant
        {
            self.emit(Op::AddSlot(slot, if down { -1 } else { 1 }));
            return Some(());
        }
        self.gen_ref(var)?;
        self.emit(Op::Dup);
        self.emit(Op::LoadRef);
        let s32 = self.env.base_type(BaseType::S32);
        let one = Node::new(Position::default(), NodeKind::Const(Value::int(s32, 1)));
        self.gen_own(&one, None)?;
        let (left, right) = (self.lower(ty), self.lower(s32));
        self.emit(Op::Bin {
            op: if down { BinOp::Sub } else { BinOp::Add },
            left,
            right,
        });
        self.emit(Op::StoreRef);
        Some(())
    }

    fn if_else(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let x = self.calc()?;
        if !self.is(Token::Then) {
            return self.fail(Error::ThenExpected);
        }
        self.condition(&x)?;
        let skip = self.emit(Op::JumpIfFalse(PENDING));
        self.next();
        self.block(Block::OneIf)?;
        if self.accept(Token::Else) {
            let end = self.emit(Op::Jump(PENDING));
            self.patch_here(skip);
            self.block(Block::One)?;
            self.patch_here(end);
        } else {
            self.patch_here(skip);
        }
        Some(())
    }

    fn case(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let x = self.calc()?;
        if !self.is(Token::Of) {
            return self.fail(Error::OfExpected);
        }
        let Some(ty) = self.type_of(&x) else {
            return self.fail(Error::TypeMismatch);
        };
        self.next();
        let temp = self.temp(ty);
        self.gen_to(&x, ty)?;
        self.emit(Op::StoreSlot(temp));
        let mark = self.mark();
        let bool_type = self.env.bool_type;
        let mut ends = vec![];
        loop {
            let mut test: Option<Node> = None;
            let mut count = 0;
            loop {
                let bin = |c: &Self, op, a: Node, b: Node| {
                    Node::new(
                        c.pos(),
                        NodeKind::Bin(op, bool_type, Box::new(a), Box::new(b)),
                    )
                };
                let value =
                    |c: &Self| Node::new(c.pos(), NodeKind::Var(Var::new(Root::Slot(temp), ty)));
                let low = self.calc()?;
                let one = if self.accept(Token::TwoDots) {
                    let high = self.calc()?;
                    let above = bin(self, Bin::Ge, value(self), low);
                    let below = bin(self, Bin::Le, value(self), high);
                    bin(self, Bin::And, above, below)
                } else {
                    bin(self, Bin::Eq, low, value(self))
                };
                test = Some(match test {
                    Some(t) => bin(self, Bin::Or, t, one),
                    None => one,
                });
                count += 1;
                if count > MAX_CHAIN {
                    return self.fail(Error::Internal("Expression too long".into()));
                }
                if self.is(Token::Colon) {
                    break;
                }
                self.expect(Token::Comma, Error::ColonExpected)?;
            }
            self.next();
            self.condition(&test?)?;
            let skip = self.emit(Op::JumpIfFalse(PENDING));
            self.block(Block::OneIf)?;
            ends.push(self.emit(Op::Jump(PENDING)));
            self.patch_here(skip);
            self.accept(Token::Semicolon);
            if self.accept(Token::Else) {
                self.block(Block::CaseElse)?;
                self.accept(Token::Semicolon);
                if !self.is(Token::End) {
                    return self.fail(Error::EndExpected);
                }
            }
            if self.accept(Token::End) {
                break;
            }
        }
        for end in ends {
            self.patch_here(end);
        }
        self.check_jumps(mark)
    }

    fn with(&mut self) -> Option<()> {
        self.mark_line();
        self.next();
        let outer = self.with.len();
        let done = self.with_inner();
        self.with.truncate(outer);
        done
    }

    fn with_inner(&mut self) -> Option<()> {
        // The names of the first variable are not known within the second one.
        let mut items = vec![];
        loop {
            let x = self.get_identifier(Wanted::Any)?;
            let ty = self
                .type_of(&x)
                .filter(|&t| matches!(self.env.base(t), BaseType::Record | BaseType::Class));
            let Some(ty) = ty else {
                return self.fail(Error::ClassTypeExpected);
            };
            let slot = self.temp_any();
            match &x.kind {
                NodeKind::Var(v) => self.gen_ref(v)?,
                _ => {
                    self.gen_own(&x, Some(ty))?;
                }
            }
            self.emit(Op::SetSlot(slot));
            items.push((slot, ty));
            if self.accept(Token::Do) {
                break;
            }
            self.expect(Token::Comma, Error::DoExpected)?;
        }
        self.with.extend(items);
        let mark = self.mark();
        self.block(Block::One)?;
        self.check_jumps(mark)
    }

    /// One part of a `try`.
    fn try_part(&mut self, block: Block) -> Option<()> {
        let mark = self.mark();
        let nesting = self.nesting;
        if block == Block::Try {
            self.nesting.tries += 1;
        } else {
            self.nesting.handlers += 1;
        }
        let done = self.block(block);
        self.nesting = nesting;
        done?;
        self.check_jumps(mark)
    }

    fn try_block(&mut self) -> Option<()> {
        self.next();
        let mut targets = [NO_TARGET; 4];
        let at = self.emit(Op::Ret);
        self.try_part(Block::Try)?;
        self.emit(Op::EndTry(0));
        let first = self.token();
        self.next();
        // Which target a part has, and how it ends.
        let parts = if first == Token::Except {
            [(1, 2), (2, 3)]
        } else {
            [(0, 1), (1, 2)]
        };
        let second = if first == Token::Except {
            Token::Finally
        } else {
            Token::Except
        };
        targets[parts[0].0] = self.here();
        self.try_part(Block::TryEnd)?;
        self.emit(Op::EndTry(parts[0].1));
        if self.accept(second) {
            targets[parts[1].0] = self.here();
            self.try_part(Block::TryEnd)?;
            self.emit(Op::EndTry(parts[1].1));
        }
        self.expect(Token::End, Error::EndExpected)?;
        targets[3] = self.here();
        let [finally, except, finally2, end] = targets;
        self.current_mut().code[at] = Op::Try {
            finally,
            except,
            finally2,
            end,
        };
        Some(())
    }
}
