// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! Declarations and the whole script, after `uPSCompiler.pas`.

use super::{
    Compiler, Label, LocalVar, ProcEntry, ScriptProc, external,
    lexer::Token,
    messages::{Error, Note, Position},
    parse::{Attribute, Names},
    stmt::Block,
    types::{Decl, ParamDecl, RegProc, Source, TypeId},
};
use crate::bytecode::Mode;

/// How far a script has come: `program` and `uses` stand only at the start.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Start,
    Program,
    Uses,
}

impl Compiler {
    /// Compiles the whole script (`TPSPascalCompiler.Compile`).
    pub(crate) fn script_text(&mut self) -> Option<()> {
        let mut stage = Stage::Start;
        loop {
            match self.token() {
                Token::Eof => {
                    if self.had_scan_error {
                        return None;
                    }
                    break;
                }
                Token::Program if stage == Stage::Start => {
                    stage = Stage::Program;
                    self.next();
                    self.expect(Token::Identifier, Error::IdentifierExpected)?;
                    self.expect(Token::Semicolon, Error::SemicolonExpected)?;
                }
                Token::Uses if stage < Stage::Uses => {
                    stage = Stage::Uses;
                    self.uses()?;
                }
                Token::Procedure | Token::Function | Token::Less => {
                    stage = Stage::Uses;
                    let attr = self.read_attribute()?;
                    self.function(attr)?;
                }
                Token::Label => {
                    stage = Stage::Uses;
                    self.labels()?;
                }
                Token::Var => {
                    stage = Stage::Uses;
                    self.var_block(false)?;
                }
                Token::Const => {
                    stage = Stage::Uses;
                    self.const_block()?;
                }
                Token::Type => {
                    stage = Stage::Uses;
                    self.type_block()?;
                }
                Token::Begin => {
                    let pos = self.pos();
                    self.current_mut().pos = pos;
                    self.block(Block::Main)?;
                    break;
                }
                Token::End => {
                    self.next();
                    if !self.is(Token::Period) {
                        return self.fail(Error::PeriodExpected);
                    }
                    break;
                }
                _ => return self.fail(Error::BeginExpected),
            }
        }
        self.check_labels()?;
        let forward = self
            .scripts()
            .find(|p| p.forwarded)
            .map(|p| (p.pos, p.name.clone()));
        if let Some((pos, name)) = forward {
            return self.fail_at(pos, Error::UnsatisfiedForward(name));
        }
        self.check_exports()?;
        let unused = self
            .vars
            .iter()
            .filter(|v| !v.used)
            .map(|v| (v.pos, v.name.clone()));
        for (pos, name) in unused.collect::<Vec<_>>() {
            self.note(pos, Note::VariableNotUsed(name));
        }
        Some(())
    }

    /// `ProcessUses`. There is no unit but `System`, which has everything.
    fn uses(&mut self) -> Option<()> {
        self.next();
        let mut seen = vec!["System".to_string()];
        loop {
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let name = self.lex.text.clone();
            if seen.contains(&name) {
                return self.fail(Error::DuplicateIdentifier(name));
            }
            if name != "SYSTEM" {
                return self.fail(Error::UnknownIdentifier(String::new()));
            }
            if let Some(name) = self.env.first_registered.clone() {
                // The original registers everything of Inno Setup again here, which fails.
                return self.fail(Error::DuplicateIdentifier(name));
            }
            seen.push(name);
            self.next();
            if self.accept(Token::Semicolon) {
                return Some(());
            }
            self.expect(Token::Comma, Error::SemicolonExpected)?;
        }
    }

    /// `ProcessLabelForwards`.
    fn check_labels(&mut self) -> Option<()> {
        let unset = self.current().labels.iter().find(|l| l.place.is_none());
        match unset.map(|l| l.name.clone()) {
            Some(name) => self.fail(Error::UnsetLabel(name)),
            None => Some(()),
        }
    }

    /// `ProcessLabel`.
    fn labels(&mut self) -> Option<()> {
        self.next();
        loop {
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let name = self.lex.text.clone();
            let others = Names {
                vars: true,
                consts: true,
                procs: true,
                ..Names::default()
            };
            let proc = self.current();
            let duplicate =
                proc.name == name || self.is_duplicate(&name, others) || self.is_local(proc, &name);
            if duplicate {
                return self.fail(Error::DuplicateIdentifier(name));
            }
            self.next();
            self.current_mut().labels.push(Label { name, place: None });
            if self.accept(Token::Semicolon) {
                return Some(());
            }
            self.expect(Token::Comma, Error::CommaExpected)?;
        }
    }

    /// Whether a parameter, a variable or a label of the procedure has the name.
    fn is_local(&self, proc: &ScriptProc, name: &str) -> bool {
        proc.vars.iter().any(|v| v.name == name)
            || proc
                .decl
                .params
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(name))
            || proc.labels.iter().any(|l| l.name == name)
    }

    /// `DoVarBlock`.
    fn var_block(&mut self, local: bool) -> Option<()> {
        self.next();
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        while self.is(Token::Identifier) {
            // All names of a line have the place of the first one.
            let pos = self.pos();
            let mut names: Vec<String> = vec![];
            loop {
                if !self.is(Token::Identifier) {
                    return self.fail(Error::IdentifierExpected);
                }
                let name = &self.lex.text;
                let others = Names {
                    procs: true,
                    consts: true,
                    ..Names::default()
                };
                let duplicate = self.is_duplicate(name, others)
                    || names.iter().any(|n| n.eq_ignore_ascii_case(name))
                    || if local {
                        self.is_local(self.current(), name)
                    } else {
                        self.var_names.contains_key(name)
                    };
                if duplicate {
                    return self.fail(Error::DuplicateIdentifier(self.lex.original.clone()));
                }
                names.push(self.lex.original.clone());
                self.next();
                if !self.accept(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::Colon, Error::ColonExpected)?;
            let ty = self.read_type("")?;
            for name in names {
                if local {
                    let name = name.to_ascii_uppercase();
                    self.current_mut().vars.push(LocalVar {
                        name,
                        ty,
                        used: false,
                        pos,
                    });
                } else {
                    self.add_global(&name, ty, pos, false);
                }
            }
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
        }
        Some(())
    }

    /// `DoConstBlock`.
    fn const_block(&mut self) -> Option<()> {
        self.next();
        loop {
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let name = self.lex.original.clone();
            let others = Names {
                vars: true,
                procs: true,
                consts: true,
                ..Names::default()
            };
            if self.is_duplicate(&self.lex.text, others) {
                return self.fail(Error::DuplicateIdentifier(name));
            }
            self.next();
            self.expect(Token::Equal, Error::IsExpected)?;
            let value = self.read_constant()?;
            if !self.is(Token::Semicolon) {
                return self.fail(Error::SemicolonExpected);
            }
            self.env.push_const(&name, value);
            self.next();
            if !self.is(Token::Identifier) {
                return Some(());
            }
        }
    }

    /// `DoTypeBlock`.
    fn type_block(&mut self) -> Option<()> {
        self.next();
        loop {
            let attr = self.read_attribute()?;
            if matches!(self.token(), Token::Procedure | Token::Function) {
                return self.function(attr);
            }
            if !self.is(Token::Identifier) {
                return self.fail(Error::IdentifierExpected);
            }
            let name = self.lex.original.clone();
            let others = Names {
                types: true,
                procs: true,
                vars: true,
                ..Names::default()
            };
            if self.is_duplicate(&self.lex.text, others) {
                return self.fail(Error::DuplicateIdentifier(name));
            }
            self.next();
            self.expect(Token::Equal, Error::IsExpected)?;
            self.read_type(&name)?;
            if let Some(a) = attr {
                let text = format!("\"{}\" attribute cannot be used on types", a.name);
                return self.fail_at(a.pos, Error::Custom(text));
            }
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            if !matches!(self.token(), Token::Identifier | Token::Less) {
                return Some(());
            }
        }
    }

    /// The parameters of a procedure of the script.
    fn params(&mut self, function: &str, forward: Option<usize>) -> Option<Vec<ParamDecl>> {
        let mut params: Vec<ParamDecl> = vec![];
        if !self.accept(Token::OpenRound) || self.accept(Token::CloseRound) {
            return Some(params);
        }
        loop {
            let mode = match self.token() {
                Token::Const => Some(Mode::In),
                Token::Out => Some(Mode::Out),
                Token::Var => Some(Mode::InOut),
                _ => None,
            };
            if mode.is_some() {
                self.next();
            }
            let mode = mode.unwrap_or(Mode::In);
            let pos = self.pos();
            let mut names: Vec<String> = vec![];
            loop {
                if !self.is(Token::Identifier) {
                    return self.fail(Error::IdentifierExpected);
                }
                let name = &self.lex.text;
                let duplicate = name == "RESULT"
                    || name == function
                    || params.iter().any(|p| p.name.eq_ignore_ascii_case(name))
                    || names.iter().any(|n| n.eq_ignore_ascii_case(name))
                    // The parameters of the forward declaration do not count.
                    || forward.is_some_and(|f| {
                        let f = self.script(f);
                        f.vars.iter().any(|v| v.name == *name)
                            || f.labels.iter().any(|l| l.name == *name)
                    });
                if duplicate {
                    // The original does not name the ones after a comma.
                    let name = if names.is_empty() {
                        self.lex.original.clone()
                    } else {
                        String::new()
                    };
                    return self.fail(Error::DuplicateIdentifier(name));
                }
                names.push(self.lex.original.clone());
                self.next();
                if !self.accept(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::Colon, Error::ColonExpected)?;
            let ty = Some(self.read_type("")?);
            params.extend(names.into_iter().map(|name| ParamDecl {
                name,
                mode,
                ty,
                pos,
            }));
            if self.accept(Token::CloseRound) {
                return Some(params);
            }
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
        }
    }

    fn new_proc(
        &mut self,
        (original, name): (String, String),
        decl: Decl,
        pos: Position,
        attr: Option<Attribute>,
    ) -> Option<usize> {
        let index = self.procs.len();
        self.proc_names.insert(name.clone(), index);
        let proc = ScriptProc {
            name,
            original,
            decl,
            pos,
            ..Default::default()
        };
        self.procs.push(ProcEntry::Script(Box::new(proc)));
        self.apply_event(index, attr)?;
        Some(index)
    }

    /// `ProcessFunction`.
    fn function(&mut self, attr: Option<Attribute>) -> Option<()> {
        // After an attribute, everything else counts as `function`.
        let is_function = !self.is(Token::Procedure);
        self.next();
        if !self.is(Token::Identifier) {
            return self.fail(Error::IdentifierExpected);
        }
        let pos = self.pos();
        let names = (self.lex.original.clone(), self.lex.text.clone());
        let forward = self
            .proc_names
            .get(&names.1)
            .copied()
            .filter(|&p| self.script(p).forwarded);
        let all = Names {
            types: true,
            procs: true,
            vars: true,
            consts: true,
        };
        if forward.is_none() && self.is_duplicate(&names.1, all) {
            return self.fail(Error::DuplicateIdentifier(names.1));
        }
        self.next();
        let params = self.params(&names.1, forward)?;
        let mut result: Option<TypeId> = None;
        if is_function {
            self.expect(Token::Colon, Error::ColonExpected)?;
            result = Some(self.read_type("")?);
        }
        let decl = Decl { params, result };
        self.expect(Token::Semicolon, Error::SemicolonExpected)?;
        if forward.is_none() && self.accept(Token::External) {
            return self.external(names, decl, attr);
        }
        if self.is(Token::Forward) {
            if forward.is_some() {
                return self.fail(Error::BeginExpected);
            }
            self.next();
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
            let index = self.new_proc(names, decl, pos, attr)?;
            self.script_mut(index).forwarded = true;
            return Some(());
        }
        let index = match forward {
            None => self.new_proc(names, decl, pos, attr)?,
            Some(index) => {
                if !decl.same(&self.script(index).decl) {
                    return self.fail(Error::ForwardParameterMismatch);
                }
                self.script_mut(index).forwarded = false;
                index
            }
        };
        if self.accept(Token::Export) {
            self.expect(Token::Semicolon, Error::SemicolonExpected)?;
        }
        let main = std::mem::replace(&mut self.current, index);
        let done = self.function_body();
        self.current = main;
        done
    }

    fn function_body(&mut self) -> Option<()> {
        while !self.is(Token::Begin) {
            match self.token() {
                Token::Var => self.var_block(true)?,
                Token::Label => self.labels()?,
                _ => return self.fail(Error::BeginExpected),
            }
        }
        self.block(Block::Proc)?;
        let proc = self.current();
        let mut unused: Vec<_> = proc
            .vars
            .iter()
            .filter(|v| !v.used)
            .map(|v| (v.pos, v.name.clone()))
            .collect();
        if proc.decl.result.is_some() && !proc.result_used {
            unused.push((proc.pos, "Result".into()));
        }
        for (pos, name) in unused {
            self.note(pos, Note::VariableNotUsed(name));
        }
        self.check_labels()
    }

    fn external(
        &mut self,
        (original, name): (String, String),
        decl: Decl,
        attr: Option<Attribute>,
    ) -> Option<()> {
        if !self.is(Token::String) {
            return self.fail(Error::StringExpected);
        }
        // The text between the outer quotes, as it stands.
        let text = &self.lex.text;
        let spec = text.get(1..text.len().max(2) - 1).unwrap_or("").to_string();
        self.next();
        self.expect(Token::Semicolon, Error::SemicolonExpected)?;
        let import = match external::parse(&spec) {
            Ok(import) => import,
            Err(text) => return self.fail(Error::Custom(text.into())),
        };
        self.used_regs.insert(name.clone());
        let proc = RegProc {
            original,
            decl,
            source: Source::Dll(import),
            hint: None,
        };
        let reg = self.env.push_proc(&name, proc);
        // It is imported even if nothing calls it.
        self.import_registered(reg);
        if let Some(a) = attr {
            let text = format!(
                "\"{}\" attribute cannot be used on external function or procedure",
                a.name
            );
            return self.fail_at(a.pos, Error::Custom(text));
        }
        Some(())
    }
}
