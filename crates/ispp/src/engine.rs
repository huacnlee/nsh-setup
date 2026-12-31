// Portions ported from Inno Setup (ISPP.Preprocessor.pas, ISPP.Preprocess.pas, ISPP.Sessions.pas,
// ISPP.Stack.pas, Compiler.SetupCompiler.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The body of the preprocessor: lines, directives, include files and messages.

use std::{cell::RefCell, collections::BTreeSet, io, rc::Rc};

use crate::{
    Builtins, Error, ErrorKind, Line, OptionSet, Options, Output,
    consts::*,
    datetime::DateTime,
    funcs,
    host::{BOM, Host, Message},
    ident::{Body, IdentKind, IdentManager, IdentSrc, LOCAL, Macro, Param, Scope},
    parser::{Parser, ParserOpts, parse_str},
    path,
    strutil::{
        add_period, from_utf16, same_path, same_text, split_lines, to_utf16, trim, trim_right,
    },
    tokenizer::Tok,
    value::{Exc, Result, Typ, Value},
};

const BUILTINS_NAME: &str = "ISPPBuiltins.iss";
const BUILTINS: &str = include_str!("ISPPBuiltins.iss");

#[derive(Clone)]
pub(crate) struct Opts {
    pub(crate) parser: OptionSet,
    pub(crate) options: OptionSet,
    verbose_level: i32,
    inline_start: Vec<u16>,
    inline_end: Vec<u16>,
    span_symbol: u16,
}

/// A line of output and its origin (an index in `Preproc::includes`, and a line number).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutLine {
    pub(crate) text: String,
    pub(crate) file: usize,
    pub(crate) line: u32,
}

#[derive(Clone, Copy)]
struct Block {
    state: bool,
    fired: bool,
    had_else: bool,
}

/// Stack of conditionals: one for whole-line directives, and one for the inline directives of each line.
#[derive(Default)]
struct CondStack(Vec<Block>);

impl CondStack {
    fn include(&self) -> bool {
        self.0.iter().all(|b| b.state)
    }

    fn outer_include(&self) -> bool {
        self.0.iter().rev().skip(1).all(|b| b.state)
    }

    fn fired(&self) -> bool {
        self.0.last().is_some_and(|b| b.fired)
    }

    fn push(&mut self, eval: bool) {
        self.0.push(Block {
            state: eval,
            fired: eval,
            had_else: false,
        });
    }

    fn else_if(&mut self, eval: bool) -> std::result::Result<(), &'static str> {
        let b = self.0.last_mut().ok_or(ELSE_WITHOUT_IF)?;
        if b.had_else {
            return Err(ELIF_AFTER_ELSE);
        }
        b.state = !b.fired && eval;
        b.fired |= eval;
        Ok(())
    }

    fn else_(&mut self) -> std::result::Result<(), &'static str> {
        let b = self.0.last_mut().ok_or(ELSE_WITHOUT_IF)?;
        if b.had_else {
            return Err(DOUBLE_ELSE);
        }
        *b = Block {
            state: !b.fired,
            fired: true,
            had_else: true,
        };
        Ok(())
    }
}

/// A preprocessor: that of the main script, or of a file processed with `#file`.
pub(crate) struct Preproc {
    pub(crate) opts: Opts,
    pub(crate) counter: i32,
    current_file: usize,
    current_line: u32,
    default_scope: Scope,
    /// Files being included (full paths), with their default scopes.
    file_stack: Vec<(String, Scope)>,
    /// All files included so far; 0 is the main file.
    includes: Vec<Rc<str>>,
    include_path: String,
    insertion_point: Option<usize>,
    main_counter: u32,
    pub(crate) output: Vec<OutLine>,
    queued: Vec<u16>,
    queued_count: u32,
    cond: CondStack,
    in_proc_body: bool,
    procs: Vec<(String, Body)>,
}

impl Preproc {
    fn new(opts: Opts, file_name: &str, include_path: String) -> Self {
        Preproc {
            opts,
            counter: 0,
            current_file: 0,
            current_line: 0,
            default_scope: Scope::Any,
            file_stack: Vec::new(),
            includes: vec![file_name.into()],
            include_path,
            insertion_point: None,
            main_counter: 0,
            output: Vec::new(),
            queued: Vec::new(),
            queued_count: 0,
            cond: CondStack::default(),
            in_proc_body: false,
            procs: Vec::new(),
        }
    }

    fn file_name(&self) -> &Rc<str> {
        &self.includes[self.current_file]
    }

    pub(crate) fn default_scope(&self) -> Scope {
        self.file_stack.last().map_or(self.default_scope, |f| f.1)
    }

    pub(crate) fn set_default_scope(&mut self, scope: Scope) {
        *self
            .file_stack
            .last_mut()
            .map_or(&mut self.default_scope, |f| &mut f.1) = scope.or_public();
    }

    pub(crate) fn find_proc(&self, name: &str) -> Option<Body> {
        self.procs
            .iter()
            .find(|(n, _)| same_text(n, name))
            .map(|(_, b)| b.clone())
    }

    /// Current value of a predefined variable.
    pub(crate) fn predefined(&self, name: &str, version: u32) -> Option<Value> {
        let is = |n| same_text(name, n);
        let file = || self.file_name();
        if is("__FILENAME__") || is("__FILE__") {
            return Some(Value::str(path::extract_name(file())));
        }
        if is("__PATHFILENAME__") {
            return Some(Value::Str(file().clone()));
        }
        if is("__DIR__") {
            return Some(Value::str(path::extract_dir(file())));
        }
        if is("__LINE__") {
            return Some(Value::Int(self.current_line.into()));
        }
        if is("PREPROCVER") {
            return Some(Value::Int(version.into()));
        }
        if is("__INCLUDE__") {
            return Some(Value::str(self.include_path.as_str()));
        }
        let upper = name.to_ascii_uppercase();
        let option = |prefix| {
            let mut c = upper.strip_prefix(prefix)?.strip_suffix("__")?.chars();
            c.next()
                .filter(|x| x.is_ascii_uppercase() && c.next().is_none())
        };
        let set = option("__OPT_").is_some_and(|c| self.opts.options.has(c))
            || option("__POPT_").is_some_and(|c| self.opts.parser.has(c));
        set.then_some(Value::Null)
    }

    fn emit(&mut self, line: OutLine) -> Result<()> {
        let at = self.insertion_point;
        let mut body = match self.procs.last() {
            Some((_, b)) if self.in_proc_body => Some(b.borrow_mut()),
            _ => None,
        };
        let dest = body.as_deref_mut().unwrap_or(&mut self.output);
        match at {
            Some(i) if i > dest.len() => Err(Exc::Other {
                class: "EStringListError",
                msg: format!("List index out of bounds ({i})"),
            }),
            Some(i) => {
                dest.insert(i, line);
                self.insertion_point = Some(i + 1);
                Ok(())
            }
            None => {
                dest.push(line);
                Ok(())
            }
        }
    }
}

/// A resource held by the script. Its handle is its index plus 1.
pub(crate) enum Handle {
    Find {
        names: Vec<String>,
        index: usize,
    },
    File {
        path: String,
        text: Vec<char>,
        pos: usize,
    },
    Date(DateTime),
}

pub(crate) struct Engine<'h> {
    pub(crate) host: &'h mut dyn Host,
    /// Stack of preprocessors. 0 is the main one, followed by those of `#file`.
    pub(crate) pps: Vec<Preproc>,
    pub(crate) idents: IdentManager,
    pub(crate) version: u32,
    pub(crate) source_path: String,
    compiler_path: String,
    pub(crate) temp_files: BTreeSet<String>,
    pub(crate) handles: Vec<Option<Handle>>,
    loaded: Vec<(String, Rc<Vec<String>>)>,
    included_files: Vec<String>,
    /// The first error reported by a callback of the compiler. It goes before the preprocessor's own errors.
    fatal: Option<Error>,
    aborted: bool,
    stack_base: usize,
    stack_limit: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmd {
    Error,
    If,
    IfDef,
    IfNDef,
    IfExist,
    IfNExist,
    ElseIf,
    Else,
    EndIf,
    Define,
    Undef,
    Include,
    ErrorDir,
    Pragma,
    Emit,
    Env,
    File,
    Expr,
    Insert,
    Append,
    Dim,
    Sub,
    EndSub,
    For,
    ReDim,
}

/// Names and single-character forms of the directives. The order decides which one matches first.
const COMMANDS: &[(Cmd, &str, Option<char>)] = &[
    (Cmd::If, "if", Some('?')),
    (Cmd::IfDef, "ifdef", None),
    (Cmd::IfNDef, "ifndef", None),
    (Cmd::IfExist, "ifexist", None),
    (Cmd::IfNExist, "ifnexist", None),
    (Cmd::ElseIf, "elif", None),
    (Cmd::Else, "else", Some('^')),
    (Cmd::EndIf, "endif", Some('.')),
    (Cmd::Define, "define", Some(':')),
    (Cmd::Undef, "undef", None),
    (Cmd::Include, "include", Some('+')),
    (Cmd::ErrorDir, "error", None),
    (Cmd::Pragma, "pragma", None),
    (Cmd::Emit, "emit", Some('=')),
    (Cmd::Env, "env", Some('%')),
    (Cmd::File, "file", None),
    (Cmd::Expr, "expr", Some('!')),
    (Cmd::Insert, "insert", None),
    (Cmd::Append, "append", None),
    (Cmd::Dim, "dim", None),
    (Cmd::Sub, "sub", None),
    (Cmd::EndSub, "endsub", None),
    (Cmd::For, "for", None),
    (Cmd::ReDim, "redim", None),
    (Cmd::Emit, "echo", None),
    (Cmd::Expr, "call", None),
];

impl Cmd {
    fn name(self) -> &'static str {
        COMMANDS.iter().find(|c| c.0 == self).map_or("", |c| c.1)
    }

    fn is_if(self) -> bool {
        matches!(
            self,
            Cmd::If | Cmd::IfDef | Cmd::IfNDef | Cmd::IfExist | Cmd::IfNExist
        )
    }

    /// Recognizes the directive that `text` starts with. Returns it and its length.
    fn parse(text: &[u16], extra_terminator: u16) -> (Cmd, usize) {
        for &(cmd, name, short) in COMMANDS {
            if short.is_some_and(|c| text.first() == Some(&(c as u16))) {
                return (cmd, 1);
            }
            let n = name.len();
            let matches = text.len() >= n
                && text
                    .iter()
                    .zip(name.bytes())
                    .all(|(&a, b)| u8::try_from(a).is_ok_and(|a| a.eq_ignore_ascii_case(&b)));
            if matches
                && text
                    .get(n)
                    .is_none_or(|&c| c <= 32 || c == extra_terminator)
            {
                return (cmd, n);
            }
        }
        (Cmd::Error, 0)
    }
}

fn is_blank(c: u16) -> bool {
    (1..=32).contains(&c)
}

fn blanks(s: &[u16]) -> usize {
    s.iter().take_while(|&&c| is_blank(c)).count()
}

/// Cuts at the first NUL, as with a `PChar`.
fn cut(s: &[u16]) -> &[u16] {
    s.split(|&c| c == 0).next().unwrap_or(s)
}

fn find(s: &[u16], needle: &[u16]) -> Option<usize> {
    s.windows(needle.len()).position(|w| w == needle)
}

fn check_reserved(name: &str) -> Result<String> {
    let upper = name.to_ascii_uppercase();
    if [LOCAL, "GLOBAL", "INT", "STR", "ANY"].contains(&upper.as_str()) {
        let msg = msg!(EXPECTED_BUT_FOUND, "Identifier", format!("'{upper}'"));
        return Err(Exc::Parse { msg, pos: 0 });
    }
    Ok(name.to_owned())
}

impl<'h> Engine<'h> {
    fn new(host: &'h mut dyn Host, o: &Options, stack_base: usize) -> Self {
        let dir = |p: &str| path::add_backslash(&host.expand_path(p));
        let (source_path, compiler_path) = (dir(&o.source_path), dir(&o.compiler_path));
        let include_path = match &o.include_path {
            Some(p) => p.clone(),
            None => path::remove_backslash_unless_root(&compiler_path).to_owned(),
        };
        let opts = Opts {
            parser: o.parser_options,
            options: o.options,
            verbose_level: o.verbose_level,
            inline_start: to_utf16(&o.inline_start),
            inline_end: to_utf16(&o.inline_end),
            span_symbol: o.span_symbol.map_or(0, |c| c as u16),
        };
        Engine {
            host,
            pps: vec![Preproc::new(opts, &o.file_name, include_path)],
            idents: IdentManager::default(),
            version: o.compiler_version,
            source_path,
            compiler_path,
            temp_files: BTreeSet::new(),
            handles: Vec::new(),
            loaded: Vec::new(),
            included_files: Vec::new(),
            fatal: None,
            aborted: false,
            stack_base,
            stack_limit: o.stack_limit,
        }
    }

    // ---- Messages and errors ----

    /// The active preprocessor (the top of the stack).
    pub(crate) fn current(&self) -> usize {
        self.pps.len() - 1
    }

    /// Checks that recursion has not used up the allowed stack.
    pub(crate) fn check_stack(&self) -> Result<()> {
        if stack_address().abs_diff(self.stack_base) > self.stack_limit {
            return Err(Exc::Other {
                class: "EStackOverflow",
                msg: "Stack overflow".into(),
            });
        }
        Ok(())
    }

    pub(crate) fn error(&self, pp: usize, msg: &str) -> Exc {
        self.error_at(pp, msg, 0)
    }

    fn error_at(&self, pp: usize, msg: &str, col: u32) -> Exc {
        let p = &self.pps[pp];
        let file = p.file_name().to_string();
        Exc::Preproc {
            msg: add_period(msg),
            file,
            line: p.current_line,
            col,
        }
    }

    fn set_fatal(&mut self, pp: usize, message: String) {
        if self.fatal.is_none() {
            let p = &self.pps[pp];
            self.fatal = Some(Error {
                kind: ErrorKind::Preprocess,
                message,
                file: p.file_name().to_string(),
                line: p.current_line,
                column: 0,
            });
        }
    }

    fn send_msg(&mut self, pp: usize, msg: &str, warning: bool) -> Result<()> {
        if self.aborted {
            return Err(self.error(pp, "StatusProc failed"));
        }
        let p = &self.pps[pp];
        let file = p.file_name().to_string();
        let line = p.current_line;
        let prefix = if warning { "Warning: " } else { "" };
        let text = match (line, path::extract_name(&file)) {
            (0, _) => format!("{prefix}{msg}"),
            (_, _) if file.is_empty() => format!("Line {line}: {prefix}{msg}"),
            (_, name) => format!("Line {line} of {name}: {prefix}{msg}"),
        };
        if self.host.message(&Message {
            text,
            warning,
            file,
            line,
        }) {
            return Ok(());
        }
        self.aborted = true;
        Err(self.error(pp, "StatusProc failed"))
    }

    pub(crate) fn status_msg(&mut self, pp: usize, msg: &str) -> Result<()> {
        self.send_msg(pp, msg, false)
    }

    pub(crate) fn warning_msg(&mut self, pp: usize, msg: &str) -> Result<()> {
        self.send_msg(pp, msg, true)
    }

    fn verbose_at(&mut self, pp: usize, level: i32, msg: impl FnOnce() -> String) -> Result<()> {
        let o = &self.pps[pp].opts;
        if o.options.has('V') && o.verbose_level >= level {
            self.status_msg(pp, &msg())?;
        }
        Ok(())
    }

    pub(crate) fn verbose(&mut self, level: i32, msg: impl FnOnce() -> String) -> Result<()> {
        self.verbose_at(self.current(), level, msg)
    }

    // ---- Paths and files ----

    /// Expands a prefix such as `compiler:`, and puts `dir` before a relative path.
    pub(crate) fn prepend_dir_name(&mut self, pp: usize, name: &str, dir: &str) -> Result<String> {
        match path::prepend_dir_name(self.host, &self.compiler_path, name, dir) {
            Ok(p) => Ok(p),
            Err(m) => {
                self.set_fatal(pp, m);
                Err(self.error(pp, "PrependDirNameProc failed"))
            }
        }
    }

    pub(crate) fn file_exists(&self, name: &str) -> bool {
        !name.is_empty()
            && self
                .host
                .file_info(&self.host.expand_path(name))
                .is_ok_and(|i| !i.is_dir)
    }

    /// Whether the search for an include file ends at a name. As in `SearchPath` of Windows, this can be a directory.
    fn is_found(&self, name: &str) -> bool {
        self.host.file_info(name).is_ok()
    }

    /// Reads an include file by the compiler's rules. The same file is only read once.
    fn load_file(&mut self, pp: usize, name: &str) -> Result<Rc<Vec<String>>> {
        let name = self.host.expand_path(name);
        if let Some((_, l)) = self.loaded.iter().find(|(n, _)| same_path(n, &name)) {
            return Ok(l.clone());
        }
        if !self.host.reading_file(&name) {
            self.aborted = true;
            return Err(self.error(pp, "LoadFileProc failed"));
        }
        self.included_files.push(name.clone());
        let lines = self
            .host
            .read(&name)
            .map_err(|e| crate::system_message(&e))
            .and_then(|data| {
                let lines = split_lines(&decode_script(&data, self.host));
                match lines.iter().position(|l| l.contains('\0')) {
                    Some(i) => Err(msg!(ILLEGAL_NULL_CHAR, i + 1)),
                    None => Ok(Rc::new(lines)),
                }
            });
        match lines {
            Ok(l) => {
                self.loaded.push((name, l.clone()));
                Ok(l)
            }
            Err(e) => {
                self.set_fatal(pp, msg!(ERROR_OPENING_INCLUDE_FILE, name, e));
                Err(self.error(pp, "LoadFileProc failed"))
            }
        }
    }

    // ---- Main flow ----

    fn run(&mut self, lines: &[String], o: &Options) -> Result<()> {
        self.idents.begin_local();
        for f in funcs::FUNCTIONS {
            self.idents.define_function(f);
        }
        let mut predefined = vec![
            ("CompilerPath", Value::str(self.compiler_path.as_str())),
            ("SourcePath", Value::str(self.source_path.as_str())),
            ("Ver", Value::Int(o.compiler_version.into())),
        ];
        if let Some(d) = self.host.system_dir() {
            predefined.insert(2, ("SysPath", Value::str(d)));
        }
        for (name, v) in predefined {
            self.define_variable(name, None, v, Scope::Public)?;
        }
        for (name, value) in &o.definitions {
            let (name, v) = match value {
                Some(v) if !v.is_empty() => (name.as_str(), Value::str(v.as_str())),
                Some(_) => (name.as_str(), Value::Null),
                None => (trim(name), Value::Null),
            };
            self.define_variable(name, None, v, Scope::Public)?;
        }

        let default = format!("{}{BUILTINS_NAME}", self.compiler_path);
        match &o.builtins {
            Builtins::Auto if self.file_exists(&default) => self.include_builtins(&default)?,
            Builtins::Auto | Builtins::Embedded => {
                self.reset_current(0);
                self.feed_file(0, &default, &split_lines(BUILTINS))?;
            }
            Builtins::File(f) => {
                if self.file_exists(f) {
                    self.include_builtins(f)?;
                } else {
                    self.warning_msg(0, &msg!(FILE_NOT_FOUND, f))?;
                }
            }
            Builtins::None => {}
        }
        for f in o.include_files.iter().filter(|f| !f.is_empty()) {
            self.reset_current(0);
            self.include_file(0, f, false, false)?;
        }
        if o.has_open_include_files {
            return Err(Exc::Preproc {
                msg: "Preprocess function failed with code 1".into(),
                file: String::new(),
                line: 0,
                col: 0,
            });
        }

        self.queue_lines(0, lines)?;
        if self.pps[0].cond.0.is_empty() {
            Ok(())
        } else {
            Err(self.error(0, ENDIF_EXPECTED))
        }
    }

    fn reset_current(&mut self, pp: usize) {
        self.pps[pp].current_file = 0;
        self.pps[pp].current_line = 0;
    }

    fn include_builtins(&mut self, name: &str) -> Result<()> {
        self.reset_current(0);
        self.include_file(0, name, true, false)
    }

    /// Processes all lines of the main file.
    fn queue_lines(&mut self, pp: usize, lines: &[String]) -> Result<()> {
        for l in lines {
            let n = self.queue_line(pp, l, 0, self.pps[pp].main_counter)?;
            self.pps[pp].main_counter += n;
        }
        self.flush_queued_line(pp, 0, self.pps[pp].main_counter)
    }

    /// Handles line spanning. Returns the number of source lines that were completed.
    fn queue_line(&mut self, pp: usize, text: &str, file: usize, line: u32) -> Result<u32> {
        let w = to_utf16(text);
        let p = &mut self.pps[pp];
        if let [head @ .., blank, last] = w.as_slice()
            && *last == p.opts.span_symbol
            && *blank <= 32
        {
            let head = &w[..head.len() + 1];
            p.queued
                .extend(&head[head.iter().take_while(|&&c| c <= 32).count()..]);
            p.queued_count += 1;
            return Ok(0);
        }
        if p.queued_count == 0 {
            self.add_line(pp, &w, file, line)?;
            return Ok(1);
        }
        // Processing the line may reenter, so clear the queue first
        let mut full = std::mem::take(&mut p.queued);
        full.extend(&w[w.iter().take_while(|&&c| c <= 32).count()..]);
        let n = std::mem::take(&mut p.queued_count) + 1;
        self.add_line(pp, &full, file, line)?;
        Ok(n)
    }

    fn flush_queued_line(&mut self, pp: usize, file: usize, line: u32) -> Result<()> {
        let p = &mut self.pps[pp];
        if std::mem::take(&mut p.queued_count) > 0 {
            let full = std::mem::take(&mut p.queued);
            self.add_line(pp, &full, file, line)?;
        }
        Ok(())
    }

    /// Processes a line. `line` is the number of lines before it.
    fn add_line(&mut self, pp: usize, text: &[u16], file: usize, line: u32) -> Result<()> {
        self.add_line_at(pp, text, file, line + 1)
    }

    fn add_line_at(&mut self, pp: usize, text: &[u16], file: usize, line: u32) -> Result<()> {
        self.pps[pp].current_file = file;
        self.pps[pp].current_line = line;
        let emitted = self.process_line(pp, cut(text)).and_then(|out| {
            let Some(out) = out else { return Ok(()) };
            let mut rest = cut(&out);
            loop {
                let eol = |c: &u16| matches!(c, 10 | 13);
                let n = rest.iter().position(eol).unwrap_or(rest.len());
                self.pps[pp].emit(OutLine {
                    text: from_utf16(&rest[..n]),
                    file,
                    line,
                })?;
                rest = &rest[n..];
                rest = &rest[rest.iter().take_while(|c| eol(c)).count()..];
                if rest.is_empty() {
                    return Ok(());
                }
            }
        });
        emitted.map_err(|e| match e {
            Exc::Parse { msg, pos } => self.error_at(pp, &msg, pos),
            Exc::Preproc { .. } => e,
            Exc::Other { msg, .. } => self.error(pp, &msg),
        })
    }

    /// Returns the text to output, or `None` if the line gives no output.
    fn process_line(&mut self, pp: usize, text: &[u16]) -> Result<Option<Vec<u16>>> {
        let emit_empty = self.pps[pp].opts.options.has('E');
        if text.is_empty() {
            return Ok(emit_empty.then(Vec::new));
        }
        let start = blanks(text);
        let in_body = self.pps[pp].in_proc_body;
        if text.get(start) == Some(&(b'#' as u16)) {
            let start = start + 1;
            let start = start + blanks(&text[start..]);
            let (cmd, n) = Cmd::parse(&text[start..], 0);
            let offset = start + n;
            let params = &text[offset..];
            if in_body {
                return match cmd {
                    Cmd::Error => Err(self.error(pp, UNKNOWN_DIRECTIVE)),
                    Cmd::Sub => Err(self.error(pp, "Nested procedure declaration not allowed")),
                    Cmd::EndSub => {
                        self.command(pp, cmd, params, offset)?;
                        Ok(None)
                    }
                    _ => Ok(Some(text.to_vec())),
                };
            }
            if self.conditional(pp, None, cmd, params, offset)? || !self.pps[pp].cond.include() {
                return Ok(None);
            }
            return match cmd {
                Cmd::Emit | Cmd::Env => {
                    let s = self.command(pp, cmd, params, offset)?.text;
                    self.verbose_at(pp, 8, || msg!(LINE_EMITTED, s))?;
                    Ok(Some(to_utf16(&s)))
                }
                Cmd::File => Err(self.error(pp, FILE_ONLY_INLINE)),
                _ => self.command(pp, cmd, params, offset).map(|_| None),
            };
        }
        if in_body {
            let comment = text[start..].starts_with(&[47, 47]);
            let blank = start == text.len() && !emit_empty;
            return Ok((!comment && !blank).then(|| text.to_vec()));
        }
        if !self.pps[pp].cond.include() {
            return Ok(None);
        }
        match text.get(start) {
            None => Ok(emit_empty.then(|| text.to_vec())),
            Some(47) if text.get(start + 1) == Some(&47) => Ok(None),
            Some(59) => Ok(Some(text.to_vec())),
            Some(_) => self.inline_directives(pp, text).map(Some),
        }
    }

    /// Handles a conditional directive; returns `false` for any other. `inline` is the stack of inline
    /// conditionals, or `None` for a whole-line directive.
    fn conditional(
        &mut self,
        pp: usize,
        mut inline: Option<&mut CondStack>,
        cmd: Cmd,
        params: &[u16],
        offset: usize,
    ) -> Result<bool> {
        // Evaluation may run a procedure, which can change the stack of whole-line conditionals, so get it anew each time
        macro_rules! stack {
            () => {
                match inline.as_deref_mut() {
                    Some(s) => s,
                    None => &mut self.pps[pp].cond,
                }
            };
        }
        let (changed, text) = match cmd {
            c if c.is_if() => {
                let v = stack!().include() && self.command(pp, cmd, params, offset)?.truth;
                stack!().push(v);
                (Ok(()), STARTING_CONDITIONAL)
            }
            Cmd::ElseIf => {
                let v = stack!().fired()
                    || (stack!().outer_include() && self.command(pp, cmd, params, offset)?.truth);
                (stack!().else_if(v), UPDATING_CONDITIONAL_ELIF)
            }
            Cmd::Else => (stack!().else_(), UPDATING_CONDITIONAL_ELSE),
            Cmd::EndIf => (
                stack!().0.pop().map(drop).ok_or(ENDIF_WITHOUT_IF),
                FINISHED_CONDITIONAL,
            ),
            _ => return Ok(false),
        };
        changed.map_err(|m| self.error(pp, m))?;
        self.verbose_at(pp, 6, || text.to_owned())?;
        Ok(true)
    }

    fn inline_directives(&mut self, pp: usize, text: &[u16]) -> Result<Vec<u16>> {
        let mut stack = CondStack::default();
        let mut out = Vec::new();
        let mut done = 0;
        // Directives can change the delimiters, so read them anew each time
        while let Some(i) = find(&text[done..], &self.pps[pp].opts.inline_start) {
            if stack.include() {
                out.extend(&text[done..done + i]);
            }
            let start = done + i + self.pps[pp].opts.inline_start.len();
            let end = &self.pps[pp].opts.inline_end;
            let (cmd, n) = Cmd::parse(&text[start..], end[0]);
            let cmd = if cmd == Cmd::Error { Cmd::Emit } else { cmd };
            let offset = start + n;
            let Some(len) = find(&text[offset..], end) else {
                return Err(self.error(pp, UNTERMINATED_DIRECTIVE));
            };
            done = offset + len + end.len();
            let params = &text[offset..offset + len];
            if self.conditional(pp, Some(&mut stack), cmd, params, offset)? || !stack.include() {
                continue;
            }
            if matches!(
                cmd,
                Cmd::Include
                    | Cmd::Insert
                    | Cmd::Append
                    | Cmd::Dim
                    | Cmd::Sub
                    | Cmd::EndSub
                    | Cmd::ReDim
            ) {
                return Err(self.error(pp, &msg!(DIRECTIVE_CANNOT_BE_INLINE, cmd.name())));
            }
            let result = self.command(pp, cmd, params, offset)?;
            if matches!(cmd, Cmd::Emit | Cmd::Env | Cmd::File) {
                out.extend(result.text.encode_utf16());
            }
        }
        out.extend(&text[done..]);
        if stack.0.is_empty() {
            Ok(out)
        } else {
            Err(self.error(pp, ENDIF_EXPECTED))
        }
    }

    // ---- Directives ----

    fn command(
        &mut self,
        pp: usize,
        cmd: Cmd,
        params: &[u16],
        offset: usize,
    ) -> Result<CommandResult> {
        let src = IdentSrc::Preproc(pp);
        let params: Rc<[u16]> = params.into();
        let mut p = Parser::new(
            self,
            src.clone(),
            params.clone(),
            offset,
            ParserOpts::Live(pp),
        );
        let truth = |truth| {
            Ok(CommandResult {
                truth,
                text: String::new(),
            })
        };
        let text = |text| Ok(CommandResult { truth: false, text });
        match cmd {
            Cmd::Error => return Err(self.error(pp, UNKNOWN_DIRECTIVE)),
            Cmd::If | Cmd::ElseIf => {
                let v = p.evaluate(self)?;
                if matches!(v, Value::Null) {
                    self.warning_msg(pp, CONDITION_VOID)?;
                }
                return truth(v.as_bool());
            }
            Cmd::IfDef | Cmd::IfNDef => {
                p.tok.expect(&[Tok::Ident])?;
                let found = match src.get_ident(self, p.tok.token_string())? {
                    IdentKind::Unknown => false,
                    IdentKind::Ctx { func: false, .. } => true,
                    IdentKind::Ctx { func: true, .. } => {
                        self.warning_msg(pp, FUNC_IDENT_FOR_IFDEF)?;
                        true
                    }
                    _ => {
                        self.warning_msg(pp, SPEC_FUNC_IDENT_FOR_IFDEF)?;
                        false
                    }
                };
                p.tok.end_of_expr()?;
                return truth(found == (cmd == Cmd::IfDef));
            }
            Cmd::IfExist | Cmd::IfNExist => {
                let name = p.str_expr(self, false)?;
                let dir = self.source_path.clone();
                let name = self.prepend_dir_name(pp, &name, &dir)?;
                return truth(self.file_exists(&name) == (cmd == Cmd::IfExist));
            }
            Cmd::Define => self.define(pp, &mut p, offset)?,
            Cmd::Dim => self.dim(pp, &mut p, false)?,
            Cmd::ReDim => self.dim(pp, &mut p, true)?,
            Cmd::Undef => {
                let scope = self.scope(pp, &mut p)?;
                self.undefine(&check_reserved(p.tok.token_string())?, scope)?;
                p.tok.end_of_expr()?;
            }
            Cmd::Include => self.include_directive(pp, &params, offset)?,
            Cmd::ErrorDir => {
                let s = from_utf16(&params);
                let s = trim(&s);
                return Err(self.error(pp, if s.is_empty() { "Error" } else { s }));
            }
            Cmd::Pragma => {
                // Any error except that of #pragma error becomes a warning
                if let Err((e, catch)) = self.pragma(pp, &mut p) {
                    if !catch {
                        return Err(e);
                    }
                    self.warning_msg(pp, FAILED_TO_PARSE_PRAGMA)?;
                }
            }
            Cmd::Emit => return text(p.evaluate(self)?.to_str().to_string()),
            Cmd::Env => {
                p.tok.expect(&[Tok::Ident])?;
                let v = self.host.env_var(p.tok.token_string()).unwrap_or_default();
                p.tok.end_of_expr()?;
                return text(v);
            }
            Cmd::File => {
                let name = p.str_expr(self, false)?;
                return text(self.process_file(pp, &name)?);
            }
            Cmd::Expr => drop(p.evaluate(self)?),
            Cmd::Insert => {
                let n = p.i32_expr(self, false)?;
                let at = usize::try_from(n).ok();
                if at.is_some_and(|n| n > self.pps[pp].output.len()) {
                    return Err(self.error(pp, &msg!(INSERT_LINE_NO_TOO_BIG, n)));
                }
                // A negative number is the same as no insertion point
                self.pps[pp].insertion_point = at;
                self.verbose_at(pp, 2, || msg!(CHANGING_INSERTION_POINT, n))?;
            }
            Cmd::Append => {
                self.verbose_at(pp, 2, || RESETTING_INSERTION_POINT.to_owned())?;
                self.pps[pp].insertion_point = None;
            }
            Cmd::For => self.for_loop(&mut p)?,
            Cmd::Sub => {
                self.pps[pp].in_proc_body = true;
                p.tok.expect(&[Tok::Ident])?;
                let name = p.tok.token_string().to_owned();
                p.tok.end_of_expr()?;
                let first = OutLine {
                    text: "#define private".into(),
                    file: 0,
                    line: 0,
                };
                self.pps[pp]
                    .procs
                    .push((name, Rc::new(RefCell::new(vec![first]))));
            }
            Cmd::EndSub => {
                if !std::mem::take(&mut self.pps[pp].in_proc_body) {
                    return Err(self.error(pp, "'endsub' without 'sub'"));
                }
            }
            Cmd::Else | Cmd::EndIf => {}
        }
        truth(false)
    }

    /// Parses an optional scope keyword, which must be followed by one of `after`.
    fn scope_clause(&self, p: &mut Parser, after: &[Tok]) -> Result<Scope> {
        p.tok.expect(&[Tok::Ident])?;
        for (name, scope) in [
            ("public", Scope::Public),
            ("protected", Scope::Protected),
            ("private", Scope::Private),
        ] {
            if same_text(p.tok.token_string(), name) {
                p.tok.expect(after)?;
                return Ok(scope);
            }
        }
        Ok(Scope::Any)
    }

    fn scope(&self, pp: usize, p: &mut Parser) -> Result<Scope> {
        Ok(match self.scope_clause(p, &[Tok::Ident])? {
            Scope::Any => self.pps[pp].default_scope(),
            s => s,
        })
    }

    fn define(&mut self, pp: usize, p: &mut Parser, offset: usize) -> Result<()> {
        let mut scope = self.scope_clause(p, &[Tok::Eof, Tok::Ident, Tok::Semicolon])?;
        if scope == Scope::Any {
            scope = self.pps[pp].default_scope();
        } else if p.tok.token() != Tok::Ident {
            self.pps[pp].set_default_scope(scope);
            return Ok(());
        }
        let name = check_reserved(p.tok.token_string())?;
        if p.tok.at(0) == b'(' as u16 {
            p.tok.next()?;
            let params = self.formal_params(pp, p)?;
            p.tok.skip_controls();
            let expression = p.tok.rest();
            let expression = trim_right(&expression);
            if expression.is_empty() {
                return Err(self.error(pp, MACRO_EXPRESSION_EXPECTED));
            }
            let pre = &self.pps[pp];
            let m = Macro {
                name,
                expression: to_utf16(expression).into(),
                file: pre.file_name().clone(),
                line: pre.current_line,
                column: offset + p.tok.pos(),
                options: pre.opts.parser,
                params,
            };
            return self.define_macro(m, scope);
        }
        let mut index = None;
        if p.tok.peek()? == Tok::OpenBracket {
            p.tok.next()?;
            index = Some(p.i32_expr(self, true)?);
            p.tok.expect(&[Tok::CloseBracket])?;
        }
        let value = match p.tok.peek()? {
            Tok::Eof => Value::Null,
            t => {
                if t == Tok::Assign {
                    p.tok.next()?;
                }
                p.evaluate(self)?
            }
        };
        self.define_variable(&name, index, value, scope)
    }

    /// Parses the formal parameters after the opening parenthesis, including the closing one.
    fn formal_params(&mut self, pp: usize, p: &mut Parser) -> Result<Vec<Param>> {
        let mut params: Vec<Param> = Vec::new();
        while !matches!(p.tok.peek()?, Tok::Eof | Tok::CloseParen) {
            let mut param = Param {
                name: String::new(),
                typ: Typ::Special,
                type_defined: false,
                by_ref: false,
                func: false,
                array: false,
                default: None,
            };
            if p.tok.expect(&[Tok::Ident, Tok::Mul])? == Tok::Mul {
                param.by_ref = true;
                p.tok.expect(&[Tok::Ident])?;
            } else {
                let typ = p.tok.token_string().to_ascii_uppercase();
                if !matches!(
                    p.tok.peek()?,
                    Tok::Eof | Tok::Comma | Tok::CloseParen | Tok::Assign
                ) {
                    match typ.as_str() {
                        "ANY" => {}
                        "INT" => param.typ = Typ::Int,
                        "STR" => param.typ = Typ::Str,
                        "FUNC" => (param.typ, param.func) = (Typ::Ctx, true),
                        "ARRAY" => (param.typ, param.array) = (Typ::Ctx, true),
                        _ => return Err(self.error(pp, &msg!(INVALID_TYPE_ID, typ))),
                    }
                    param.type_defined = param.typ != Typ::Special;
                    if p.tok.expect(&[Tok::Ident, Tok::Mul])? == Tok::Mul {
                        param.by_ref = true;
                        p.tok.expect(&[Tok::Ident])?;
                    }
                }
            }
            param.name = check_reserved(p.tok.token_string())?;
            if p.tok.peek()? == Tok::Assign {
                if param.by_ref {
                    return Err(self.error(pp, BY_REF_NO_DEFAULT));
                }
                if param.func || param.array {
                    return Err(self.error(pp, FUNC_ARRAY_NO_DEFAULT));
                }
                p.tok.next()?;
                let v = match param.typ {
                    Typ::Int => Value::Int(p.int_expr(self, true)?),
                    Typ::Str => Value::Str(p.str_expr(self, true)?),
                    _ => p.expr(self, true)?.rvalue(),
                };
                param.typ = v.typ();
                param.default = Some(v);
            }
            params.push(param);
            // The original's parameter list grows by 4, and its capacity cannot exceed 255
            if params.len() == 252 {
                return Err(self.error(pp, TOO_MANY_FORMAL_PARAMS));
            }
            if p.tok.expect(&[Tok::Comma, Tok::CloseParen])? == Tok::CloseParen {
                break;
            }
        }
        if params.is_empty() {
            p.tok.expect(&[Tok::CloseParen])?;
        }
        Ok(params)
    }

    fn dim(&mut self, pp: usize, p: &mut Parser, redim: bool) -> Result<()> {
        let scope = self.scope(pp, p)?;
        let name = check_reserved(p.tok.token_string())?;
        p.tok.expect(&[Tok::OpenBracket])?;
        let n = p.i32_expr(self, true)?;
        p.tok.expect(&[Tok::CloseBracket])?;
        let mut values = Vec::new();
        // As in the original, "=" is not accepted; any other trailing text is ignored for compatibility
        if matches!(p.tok.peek()?, Tok::Assign | Tok::OpenBrace) {
            p.tok.expect(&[Tok::OpenBrace])?;
            loop {
                if values.len() as i64 >= n.into() {
                    return Err(Exc::ident(msg!(INDEX_OUT_OF_ARRAY, values.len(), name)));
                }
                values.push(p.expr(self, true)?.rvalue());
                if p.tok.peek()? != Tok::Comma {
                    break;
                }
                p.tok.next()?;
            }
            p.tok.expect(&[Tok::CloseBrace])?;
        }
        let resized = self.dim_variable(&name, n, scope, redim)?;
        if resized && !values.is_empty() {
            return p
                .tok
                .error("Initializers not allowed on #redim of existing array");
        }
        for (i, v) in (0..).zip(values) {
            self.define_variable(&name, Some(i), v, scope)?;
        }
        Ok(())
    }

    fn for_loop(&mut self, p: &mut Parser) -> Result<()> {
        p.tok.expect(&[Tok::OpenBrace])?;
        p.expr(self, false)?;
        p.tok.expect(&[Tok::Semicolon])?;
        let condition = p.tok.pos();
        p.sequential(self, false)?;
        p.tok.expect(&[Tok::Semicolon])?;
        let action = p.tok.pos();
        p.sequential(self, false)?;
        p.tok.expect(&[Tok::CloseBrace])?;
        let body = p.tok.pos();
        p.sequential(self, false)?;
        p.tok.end_of_expr()?;
        p.tok.set_pos(condition);
        while p.int_expr(self, false)? != 0 {
            p.tok.set_pos(body);
            p.sequential(self, true)?;
            p.tok.set_pos(action);
            p.sequential(self, true)?;
            p.tok.set_pos(condition);
        }
        Ok(())
    }

    /// The boolean with an error says whether it becomes a warning.
    fn pragma(&mut self, pp: usize, p: &mut Parser) -> std::result::Result<(), (Exc, bool)> {
        let message = self.pragma_command(pp, p).map_err(|e| (e, true))?;
        match message {
            Some(m) => Err((
                self.error(pp, if m.is_empty() { "Error" } else { &m }),
                false,
            )),
            None => Ok(()),
        }
    }

    /// For `#pragma error`, returns its message.
    fn pragma_command(&mut self, pp: usize, p: &mut Parser) -> Result<Option<String>> {
        fn string(e: &mut Engine<'_>, pp: usize, p: &mut Parser, empty: bool) -> Result<Rc<str>> {
            let s = p.str_expr(e, true)?;
            if s.is_empty() && !empty {
                return Err(e.error(pp, NON_EMPTY_STRING_EXPECTED));
            }
            p.tok.end_of_expr()?;
            Ok(s)
        }
        p.tok.expect(&[Tok::Ident])?;
        match p.tok.token_string().to_ascii_lowercase().as_str() {
            "include" => self.pps[pp].include_path = string(self, pp, p, true)?.to_string(),
            "inlinestart" => {
                self.pps[pp].opts.inline_start = to_utf16(&string(self, pp, p, false)?);
            }
            "inlineend" => self.pps[pp].opts.inline_end = to_utf16(&string(self, pp, p, false)?),
            "spansymbol" => {
                let s = string(self, pp, p, false)?;
                self.pps[pp].opts.span_symbol = s.encode_utf16().next().unwrap_or(0);
            }
            name @ ("parseroption" | "option") => {
                p.tok.expect(&[Tok::Subtract])?;
                loop {
                    p.tok.expect(&[Tok::Ident])?;
                    let option = match p.tok.token_string().as_bytes() {
                        [c] if c.is_ascii_alphabetic() => *c as char,
                        _ => return Err(self.error(pp, INVALID_OPTION_NAME)),
                    };
                    let on = p.tok.expect(&[Tok::Add, Tok::Subtract])? == Tok::Add;
                    let opts = &mut self.pps[pp].opts;
                    let set = if name == "option" {
                        &mut opts.options
                    } else {
                        &mut opts.parser
                    };
                    set.set(option, on);
                    let next = [Tok::Eof, Tok::Subtract, Tok::Semicolon];
                    if p.tok.expect(&next)? != Tok::Subtract {
                        break;
                    }
                }
            }
            "verboselevel" => {
                self.pps[pp].opts.options.set('V', true);
                let level = p.i32_expr(self, true)?;
                self.pps[pp].opts.verbose_level = level;
                self.verbose_at(pp, 0, || msg!(CHANGED_VERBOSE_LEVEL, level))?;
                p.tok.end_of_expr()?;
            }
            "warning" => {
                let s = string(self, pp, p, true)?;
                self.warning_msg(pp, &s)?;
            }
            "message" => {
                let s = string(self, pp, p, true)?;
                self.status_msg(pp, &s)?;
            }
            "error" => return Ok(Some(string(self, pp, p, true)?.to_string())),
            _ => self.warning_msg(pp, FAILED_TO_PARSE_PRAGMA)?,
        }
        Ok(None)
    }

    fn include_directive(&mut self, pp: usize, params: &[u16], offset: usize) -> Result<()> {
        let text = from_utf16(params);
        let name = trim(text.split(';').next().unwrap_or(""));
        if name.starts_with('<') && name.ends_with('>') {
            let inner = if name.len() > 1 {
                &name[1..name.len() - 1]
            } else {
                ""
            };
            return self.include_file(pp, inner, false, true);
        }
        let src = IdentSrc::Preproc(pp);
        let live = ParserOpts::Live(pp);
        let name = match parse_str(self, src.clone(), &text, offset, live) {
            Ok(n) => n,
            // File names often have backslashes: try again as a Pascal string
            Err(e) if self.pps[pp].opts.parser.has('P') => return Err(e),
            Err(e) => {
                self.pps[pp].opts.parser.set('P', true);
                let retry = parse_str(self, src, &text, offset, live);
                self.pps[pp].opts.parser.set('P', false);
                retry.map_err(|_| e)?
            }
        };
        self.include_file(pp, &name, false, false)
    }

    fn include_file(
        &mut self,
        pp: usize,
        name: &str,
        builtins: bool,
        include_path_only: bool,
    ) -> Result<()> {
        let mut name = self.prepend_dir_name(pp, name, "")?;
        let is_slash = |c: Option<&u8>| matches!(c, Some(b'\\' | b'/'));
        let b = name.as_bytes();
        let dot_relative = (b.starts_with(b".") && is_slash(b.get(1)))
            || (b.starts_with(b"..") && is_slash(b.get(2)));
        let mut dirs: Vec<String> = Vec::new();
        if dot_relative {
            // Relative to the directory of the current file
            let mut cur = path::extract_path(self.pps[pp].file_name()).to_owned();
            if cur.is_empty() {
                cur = self.source_path.clone();
            }
            name = path::combine(&cur, &name);
        } else if !path::is_rooted(&name) {
            let p = &self.pps[pp];
            let source = path::remove_backslash_unless_root(&self.source_path);
            if !include_path_only {
                dirs.extend(
                    p.file_stack
                        .iter()
                        .rev()
                        .map(|f| path::extract_dir(&f.0).to_owned()),
                );
                dirs.push(path::extract_dir(&p.includes[0]).to_owned());
                dirs.push(source.to_owned());
            }
            dirs.extend(p.include_path.split(';').map(str::to_owned));
            let env = self.host.env_var("INCLUDE").unwrap_or_default();
            dirs.extend(env.split(';').map(str::to_owned));
            if !include_path_only {
                dirs.push(path::remove_backslash_unless_root(&self.compiler_path).to_owned());
            }
        }
        let full = if name.is_empty() {
            None
        } else if path::is_rooted(&name) {
            Some(self.host.expand_path(&name))
        } else {
            dirs.iter()
                .filter(|d| !d.is_empty())
                .map(|d| self.host.expand_path(&path::combine(d, &name)))
                .find(|f| self.is_found(f))
        };
        let Some(full) = full.filter(|f| self.is_found(f)) else {
            return Err(self.error(pp, &msg!(FILE_NOT_FOUND, name)));
        };
        if self.pps[pp]
            .file_stack
            .iter()
            .any(|(f, _)| same_path(f, &full))
        {
            return Err(self.error(pp, &msg!(FILE_ALREADY_INCLUDED, full)));
        }
        if !builtins {
            self.status_msg(pp, &msg!(INCLUDING_FILE, full))?;
        }
        let lines = self.load_file(pp, &full)?;
        self.feed_file(pp, &full, &lines)
    }

    /// Processes lines with `name` as the current file.
    fn feed_file(&mut self, pp: usize, name: &str, lines: &[String]) -> Result<()> {
        let p = &mut self.pps[pp];
        p.file_stack.push((name.to_owned(), Scope::Public));
        p.includes.push(name.into());
        let file = p.includes.len() - 1;
        self.idents.begin_local();
        let result = (|| {
            let mut done = 0;
            for l in lines {
                done += self.queue_line(pp, l, file, done)?;
            }
            self.flush_queued_line(pp, file, done)
        })();
        self.idents.end_local();
        self.pps[pp].file_stack.pop();
        result
    }

    /// `#file`: processes a file on its own, saves the result to a temporary file and returns its name.
    fn process_file(&mut self, pp: usize, name: &str) -> Result<String> {
        let dir = self.source_path.clone();
        let name = self.prepend_dir_name(pp, name, &dir)?;
        if !self.file_exists(&name) {
            return Err(self.error(pp, &msg!(FILE_NOT_FOUND, name)));
        }
        let temp = self.host.create_temp_file(path::extract_name(&name))?;
        self.temp_files.insert(temp.clone());
        self.status_msg(pp, &msg!(PROCESSING_EXTERNAL_FILE, name))?;
        self.pps.push(Preproc::new(
            self.pps[pp].opts.clone(),
            &name,
            String::new(),
        ));
        self.idents.begin_local();
        let sub = self.current();
        let result = (|| {
            let data = self.host.read(&self.host.expand_path(&name))?;
            let lines = split_lines(&decode_script(&data, self.host));
            self.queue_lines(sub, &lines)?;
            self.save_output(sub, &temp)
        })();
        self.idents.end_local();
        self.pps.pop();
        result?;
        self.verbose_at(pp, 1, || msg!(TEMP_FILE_CREATED, temp))?;
        Ok(temp)
    }

    /// Writes the output so far to a file, as UTF-8 without a BOM.
    pub(crate) fn save_output(&mut self, pp: usize, name: &str) -> Result<()> {
        let text: String = self.pps[pp]
            .output
            .iter()
            .flat_map(|l| [l.text.as_str(), "\r\n"])
            .collect();
        Ok(self.host.write(name, text.as_bytes(), false)?)
    }

    /// Runs the body of a `#sub`.
    pub(crate) fn exec_proc(&mut self, pp: usize, body: &Body) -> Result<()> {
        let n = body.borrow().len();
        for i in 0..n {
            let l = body.borrow()[i].clone();
            self.add_line_at(pp, &to_utf16(&l.text), l.file, l.line)?;
        }
        Ok(())
    }

    fn into_error(self, e: Exc) -> Error {
        if self.aborted {
            let message = "Preprocessing was aborted".into();
            return Error {
                kind: ErrorKind::Aborted,
                message,
                file: String::new(),
                line: 0,
                column: 0,
            };
        }
        if let Some(f) = self.fatal {
            return f;
        }
        let (class, msg) = match e {
            Exc::Preproc {
                msg,
                file,
                line,
                col,
            } => {
                let kind = ErrorKind::Preprocess;
                return Error {
                    kind,
                    message: msg,
                    file,
                    line,
                    column: col,
                };
            }
            Exc::Parse { msg, .. } => ("EParsingError", msg),
            Exc::Other { class, msg } => (class, msg),
        };
        Error {
            kind: ErrorKind::Unexpected,
            message: format!(
                "Unexpected exception of class {class} in ISPP.\r\n\r\n{}",
                add_period(&msg)
            ),
            file: String::new(),
            line: 0,
            column: 0,
        }
    }
}

struct CommandResult {
    truth: bool,
    text: String,
}

/// Approximate address of the current stack frame.
#[inline(never)]
fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&raw const marker).addr()
}

/// Decodes a script file: UTF-8 if it has a BOM or is valid UTF-8 as a whole, else ANSI.
pub(crate) fn decode_script(data: &[u8], host: &dyn Host) -> String {
    match data.strip_prefix(BOM) {
        Some(d) => String::from_utf8_lossy(d).into_owned(),
        None => std::str::from_utf8(data).map_or_else(|_| host.decode_ansi(data), str::to_owned),
    }
}

/// Processes the lines of the main script.
pub(crate) fn run(
    lines: &[String],
    options: &Options,
    host: &mut dyn Host,
) -> std::result::Result<Output, Error> {
    let mut engine = Engine::new(host, options, stack_address());
    let result = engine.run(lines, options);
    // A compiler error that #pragma or the like caught still makes preprocessing fail
    let failed = engine.aborted || engine.fatal.is_some();
    match result {
        Ok(()) if !failed => {}
        r => {
            for f in std::mem::take(&mut engine.temp_files) {
                // A failed cleanup must not hide the actual error
                let _: io::Result<()> = engine.host.remove_file(&f);
            }
            return Err(engine.into_error(r.err().unwrap_or_else(|| Exc::other(""))));
        }
    }
    let main = engine.pps.swap_remove(0);
    Ok(Output {
        lines: main
            .output
            .into_iter()
            .map(|l| Line {
                text: l.text,
                file: l.file,
                line: l.line,
            })
            .collect(),
        files: main.includes.iter().map(|f| f.to_string()).collect(),
        included_files: engine.included_files,
        temp_files: engine.temp_files.into_iter().collect(),
        pass_to_compiler: main.opts.options.has('C'),
        options: main.opts.options,
        parser_options: main.opts.parser,
    })
}
