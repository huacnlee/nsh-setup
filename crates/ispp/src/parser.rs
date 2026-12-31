// Portions ported from Inno Setup (ISPP.Parser.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Parsing and evaluation of expressions.

use std::{cmp::Ordering, rc::Rc};

use crate::{
    OptionSet,
    consts::*,
    engine::Engine,
    ident::{CallCtx, Grouping, IdentKind, IdentSrc},
    strutil::{compare_text, parse_i64, same_text, to_utf16},
    tokenizer::{EXPRESSION_START, Tok, Tokenizer},
    value::{Result, Value},
};

/// Source of the parser options. Directives use the current ones of the preprocessor, which may change
/// during evaluation; macros use those from when they were defined.
#[derive(Clone, Copy)]
pub(crate) enum ParserOpts {
    Live(usize),
    Fixed(OptionSet),
}

impl ParserOpts {
    pub(crate) fn get(self, e: &Engine<'_>) -> OptionSet {
        match self {
            ParserOpts::Live(pp) => e.pps[pp].opts.parser,
            ParserOpts::Fixed(o) => o,
        }
    }
}

pub(crate) struct Parser {
    pub(crate) tok: Tokenizer,
    idents: IdentSrc,
    opts: ParserOpts,
}

#[derive(Clone, Copy, PartialEq)]
enum ShortCircuit {
    None,
    /// Controlled by option `B`; the result is already known to be this value.
    Standard(bool),
    /// Controlled by option `M`; skipped if the left side is 0.
    Optional,
}

const PRECEDENCE: [(&[Tok], ShortCircuit); 10] = [
    (&[Tok::Or], ShortCircuit::Standard(true)),
    (&[Tok::And], ShortCircuit::Standard(false)),
    (&[Tok::BwOr], ShortCircuit::None),
    (&[Tok::Xor], ShortCircuit::None),
    (&[Tok::BwAnd], ShortCircuit::None),
    (&[Tok::Equal, Tok::NotEqual], ShortCircuit::None),
    (
        &[Tok::Less, Tok::LessEqual, Tok::Greater, Tok::GreaterEqual],
        ShortCircuit::None,
    ),
    (&[Tok::Shl, Tok::Shr], ShortCircuit::Optional),
    (&[Tok::Add, Tok::Subtract], ShortCircuit::None),
    (&[Tok::Mul, Tok::Div, Tok::Mod], ShortCircuit::Optional),
];

/// Parses and evaluates a whole expression, and returns its r-value.
pub(crate) fn parse(
    e: &mut Engine<'_>,
    idents: IdentSrc,
    text: Rc<[u16]>,
    offset: usize,
    opts: ParserOpts,
) -> Result<Value> {
    Parser::new(e, idents, text, offset, opts).evaluate(e)
}

pub(crate) fn parse_str(
    e: &mut Engine<'_>,
    idents: IdentSrc,
    text: &str,
    offset: usize,
    opts: ParserOpts,
) -> Result<Rc<str>> {
    let mut p = Parser::new(e, idents, to_utf16(text).into(), offset, opts);
    let s = p.str_expr(e, true)?;
    p.tok.end_of_expr()?;
    Ok(s)
}

impl Parser {
    pub(crate) fn new(
        e: &Engine<'_>,
        idents: IdentSrc,
        text: Rc<[u16]>,
        offset: usize,
        opts: ParserOpts,
    ) -> Self {
        let escapes = !opts.get(e).has('P');
        Parser {
            tok: Tokenizer::new(text, escapes, Some(offset)),
            idents,
            opts,
        }
    }

    fn error<T>(&self, msg: impl Into<String>) -> Result<T> {
        self.tok.error(msg)
    }

    pub(crate) fn evaluate(&mut self, e: &mut Engine<'_>) -> Result<Value> {
        let v = self.sequential(e, true)?.rvalue();
        self.tok.end_of_expr()?;
        Ok(v)
    }

    /// Evaluates an expression. With `stop_on_comma`, a comma is not part of it.
    pub(crate) fn expr(&mut self, e: &mut Engine<'_>, stop_on_comma: bool) -> Result<Value> {
        if stop_on_comma {
            self.assignment(e, true)
        } else {
            self.sequential(e, true)
        }
    }

    pub(crate) fn int_expr(&mut self, e: &mut Engine<'_>, stop_on_comma: bool) -> Result<i64> {
        match self.expr(e, stop_on_comma)?.rvalue() {
            Value::Int(i) => Ok(i),
            _ => self.error(INTEGER_EXPECTED),
        }
    }

    pub(crate) fn i32_expr(&mut self, e: &mut Engine<'_>, stop_on_comma: bool) -> Result<i32> {
        let v = self.int_expr(e, stop_on_comma)?;
        i32::try_from(v).or_else(|_| self.error(RANGE_CHECK_ERROR))
    }

    pub(crate) fn str_expr(&mut self, e: &mut Engine<'_>, stop_on_comma: bool) -> Result<Rc<str>> {
        match self.expr(e, stop_on_comma)?.rvalue() {
            Value::Null => Ok("".into()),
            Value::Str(s) => Ok(s),
            _ => self.error(STRING_EXPECTED),
        }
    }

    pub(crate) fn sequential(&mut self, e: &mut Engine<'_>, eval: bool) -> Result<Value> {
        let mut v = self.assignment(e, eval)?;
        while self.tok.peek()? == Tok::Comma {
            self.tok.next()?;
            v = self.assignment(e, eval)?;
        }
        Ok(v)
    }

    fn assignment(&mut self, e: &mut Engine<'_>, eval: bool) -> Result<Value> {
        let mut v = self.conditional(e, eval)?;
        while let Some(op) = self.tok.peek()?.assign_operator() {
            self.tok.next()?;
            if !eval {
                self.assignment(e, eval)?;
                continue;
            }
            self.check_lvalue(&v)?;
            let right = self.assignment(e, eval)?;
            let Some(slot) = v.target() else {
                return self.error(LVALUE_REQUIRED);
            };
            match op {
                None => {
                    let r = right.rvalue();
                    slot.replace(r);
                    v = Value::Ref(slot);
                }
                Some(op) => {
                    v = self.operation(&v, &right, op)?;
                    slot.replace(v.clone());
                }
            }
        }
        Ok(v)
    }

    fn conditional(&mut self, e: &mut Engine<'_>, eval: bool) -> Result<Value> {
        let mut v = self.chain(e, 0, eval)?;
        while self.tok.peek()? == Tok::Question {
            self.tok.next()?;
            let cond = eval && v.rvalue().as_bool();
            let t = self.sequential(e, eval && cond)?;
            self.tok.expect(&[Tok::Colon])?;
            let f = self.conditional(e, eval && !cond)?;
            if eval {
                v = if cond { t } else { f };
            }
        }
        Ok(v)
    }

    fn chain(&mut self, e: &mut Engine<'_>, level: usize, mut eval: bool) -> Result<Value> {
        let Some(&(operators, circuit)) = PRECEDENCE.get(level) else {
            return self.factor(e, eval);
        };
        let mut v = self.chain(e, level + 1, eval)?;
        while operators.contains(&self.tok.peek()?) {
            if eval && circuit != ShortCircuit::None {
                // Strings do not short-circuit
                let truth = match v.rvalue() {
                    Value::Str(_) => None,
                    r => Some(r.as_bool()),
                };
                let opts = self.opts.get(e);
                let decided = match circuit {
                    ShortCircuit::Standard(value) if opts.has('B') => Some(value),
                    ShortCircuit::Optional if opts.has('M') => Some(false),
                    _ => None,
                };
                if truth.is_some() && truth == decided {
                    eval = false;
                }
            }
            let op = self.tok.next()?;
            let right = self.chain(e, level + 1, eval)?;
            if eval {
                v = self.operation(&v, &right, op)?;
            }
        }
        Ok(v)
    }

    fn check_lvalue(&self, v: &Value) -> Result<()> {
        if matches!(v, Value::Ref(_)) {
            Ok(())
        } else {
            self.error(LVALUE_REQUIRED)
        }
    }

    fn inc_dec(&mut self, v: &Value, op: Tok, postfix: bool) -> Result<Value> {
        let Some(slot) = v.target() else {
            return self.error(LVALUE_REQUIRED);
        };
        let old = v.rvalue();
        let step = Value::Int(if op == Tok::Dec { -1 } else { 1 });
        let new = self.operation(&old, &step, Tok::Add)?;
        slot.replace(new);
        Ok(if postfix { old } else { Value::Ref(slot) })
    }

    fn operation(&self, a: &Value, b: &Value, op: Tok) -> Result<Value> {
        let (mut a, mut b) = (a.rvalue(), b.rvalue());
        let coerce = |null: &mut Value, other: &Value| {
            if matches!(null, Value::Null) {
                match other {
                    Value::Null | Value::Int(_) => *null = Value::Int(0),
                    Value::Str(_) => *null = Value::str(""),
                    _ => {}
                }
            }
        };
        coerce(&mut a, &b);
        coerce(&mut b, &a);
        let compare = |o: Ordering| match op {
            Tok::Greater => Some(o.is_gt()),
            Tok::Less => Some(o.is_lt()),
            Tok::GreaterEqual => Some(o.is_ge()),
            Tok::LessEqual => Some(o.is_le()),
            Tok::Equal => Some(o.is_eq()),
            Tok::NotEqual => Some(o.is_ne()),
            _ => None,
        };
        match (&a, &b) {
            (Value::Str(a), Value::Str(b)) => {
                if op == Tok::Add {
                    return Ok(Value::str([&**a, &**b].concat()));
                }
                match compare(compare_text(a, b)) {
                    Some(r) => Ok(Value::bool(r)),
                    None => self.error(OPERATOR_NOT_APPLICABLE),
                }
            }
            (&Value::Int(a), &Value::Int(b)) => {
                if let Some(r) = compare(a.cmp(&b)) {
                    return Ok(Value::bool(r));
                }
                if matches!(op, Tok::Div | Tok::Mod) {
                    if b == 0 {
                        return self.error("Division by zero");
                    }
                    let r = if op == Tok::Div {
                        a.checked_div(b)
                    } else {
                        a.checked_rem(b)
                    };
                    return r
                        .map(Value::Int)
                        .map_or_else(|| self.error("Integer overflow"), Ok);
                }
                Ok(Value::Int(match op {
                    Tok::Add => a.wrapping_add(b),
                    Tok::Subtract => a.wrapping_sub(b),
                    Tok::Mul => a.wrapping_mul(b),
                    Tok::BwOr => a | b,
                    Tok::BwAnd => a & b,
                    Tok::Xor => a ^ b,
                    // Shift counts are taken modulo 64, and a right shift is logical
                    Tok::Shl => a.wrapping_shl(b as u32),
                    Tok::Shr => (a as u64).wrapping_shr(b as u32) as i64,
                    Tok::Or => (a != 0 || b != 0).into(),
                    Tok::And => (a != 0 && b != 0).into(),
                    _ => return self.error(OPERATOR_NOT_APPLICABLE),
                }))
            }
            _ => self.error(OPERATOR_NOT_APPLICABLE),
        }
    }

    fn unary(&self, op: Tok, v: &Value) -> Result<Value> {
        let a = match v.rvalue() {
            Value::Null => 0,
            Value::Int(i) => i,
            _ => return self.error(WRONG_UNARY_OPERATOR),
        };
        Ok(match op {
            Tok::Not => Value::bool(a == 0),
            Tok::BwNot => Value::Int(!a),
            Tok::Subtract => Value::Int(a.wrapping_neg()),
            _ => Value::Int(a),
        })
    }

    fn factor(&mut self, e: &mut Engine<'_>, eval: bool) -> Result<Value> {
        e.check_stack()?;
        let mut v = Value::Special;
        match self.tok.expect(EXPRESSION_START)? {
            Tok::OpenParen => {
                v = self.sequential(e, eval)?;
                self.tok.expect(&[Tok::CloseParen])?;
            }
            Tok::Ptr => {
                self.tok.expect(&[Tok::Ident])?;
                if eval {
                    let name = self.tok.token_string().to_owned();
                    let IdentKind::Ctx { ctx, .. } = self.idents.clone().get_ident(e, &name)?
                    else {
                        return self.error("Variable, macro, or function required");
                    };
                    v = Value::Ctx(ctx);
                }
            }
            Tok::Ident => v = self.identifier(e, eval)?,
            Tok::Number => {
                if eval {
                    let s = self.tok.token_string();
                    match parse_i64(s) {
                        Some(i) => v = Value::Int(i),
                        None => return self.error(msg!(CANNOT_CONVERT_TO_INTEGER, s)),
                    }
                }
            }
            Tok::Str => {
                if eval {
                    v = Value::str(self.tok.token_string());
                }
            }
            op @ (Tok::Inc | Tok::Dec) => {
                v = self.factor(e, eval)?;
                if eval {
                    self.check_lvalue(&v)?;
                    v = self.inc_dec(&v, op, false)?;
                }
            }
            op => {
                let operand = self.factor(e, eval)?;
                if eval {
                    v = self.unary(op, &operand)?;
                }
            }
        }
        while let op @ (Tok::Inc | Tok::Dec) = self.tok.peek()? {
            if eval {
                self.check_lvalue(&v)?;
                v = self.inc_dec(&v, op, true)?;
            }
            self.tok.next()?;
        }
        Ok(v)
    }

    fn identifier(&mut self, e: &mut Engine<'_>, eval: bool) -> Result<Value> {
        let name = self.tok.token_string().to_owned();
        let src = self.idents.clone();
        match src.get_ident(e, &name)? {
            IdentKind::Unknown => {
                if same_text(&name, "SysPath") && e.host.system_dir().is_none() {
                    return self.error("SysPath is only available on Windows");
                }
                let text = msg!(UNDECLARED_IDENTIFIER, name);
                if !self.opts.get(e).has('U')
                    || matches!(
                        self.tok.peek()?,
                        Tok::OpenParen | Tok::OpenBracket | Tok::OpenBrace
                    )
                {
                    return self.error(text);
                }
                if !eval {
                    return Ok(Value::Special);
                }
                e.warning_msg(e.current(), &text)?;
                Ok(Value::Null)
            }
            IdentKind::Ctx { ctx, .. } => {
                let r = self.call(e, &ctx, eval);
                ctx.release(e);
                r
            }
            kind => {
                let paren = self.tok.peek()? == Tok::OpenParen;
                if paren {
                    self.tok.next()?;
                }
                self.tok.expect(&[Tok::Ident])?;
                let mut v = Value::Special;
                if eval {
                    let arg = self.tok.token_string().to_owned();
                    v = match kind {
                        IdentKind::Defined => Value::bool(src.defined(e, &arg)),
                        IdentKind::TypeOf => Value::Int(src.type_of(e, &arg).into()),
                        _ => Value::Int(src.dim_of(e, &arg).into()),
                    };
                }
                if paren {
                    self.tok.expect(&[Tok::CloseParen])?;
                }
                Ok(v)
            }
        }
    }

    fn call(&mut self, e: &mut Engine<'_>, ctx: &CallCtx, eval: bool) -> Result<Value> {
        self.populate(e, ctx, eval)?;
        if eval {
            ctx.call(e)
        } else {
            Ok(Value::Special)
        }
    }

    /// Parses the actual arguments and hands each to the call context.
    fn populate(&mut self, e: &mut Engine<'_>, ctx: &CallCtx, eval: bool) -> Result<()> {
        let (open, close) = match ctx.grouping() {
            Grouping::None => return self.tok.peek().map(drop),
            Grouping::Parens => (Tok::OpenParen, Tok::CloseParen),
            Grouping::Brackets => (Tok::OpenBracket, Tok::CloseBracket),
        };
        if self.tok.peek()? != open {
            return Ok(());
        }
        self.tok.next()?;
        let mut named: Option<bool> = None;
        let mut name = String::new();
        let mut value = Value::Null;
        let mut found = false;
        let mut t = self.tok.peek()?;
        loop {
            match t {
                Tok::Comma => {
                    self.tok.next()?;
                    ctx.add(
                        e,
                        &std::mem::take(&mut name),
                        std::mem::replace(&mut value, Value::Null),
                    )?;
                    t = self.tok.peek()?;
                    continue;
                }
                Tok::CloseParen | Tok::CloseBracket | Tok::CloseBrace => {
                    self.tok.expect(&[close])?;
                    if found {
                        ctx.add(e, &name, value)?;
                    }
                    return Ok(());
                }
                _ => {}
            }
            let mut is_named = false;
            if t == Tok::Ident {
                self.tok.store();
                self.tok.next()?;
                let ident = self.tok.token_string().to_owned();
                if self.tok.peek()? == Tok::Assign {
                    is_named = true;
                    name = ident;
                }
            }
            if named.is_some_and(|n| n != is_named) {
                return self.error(ACTUAL_PARAMS_NAMING_CONFLICT);
            }
            named = Some(is_named);
            if is_named {
                self.tok.next()?;
            } else {
                name.clear();
                if t == Tok::Ident {
                    self.tok.restore();
                }
            }
            value = self.assignment(e, eval)?;
            self.tok.store();
            t = self.tok.expect(&[Tok::Comma, close])?;
            self.tok.restore();
            found = true;
        }
    }
}
