// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
//
// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The compiler for `[Code]`, after `uPSCompiler.pas` and `Compiler.ScriptCompiler.pas` (Inno
//! Setup).
//!
//! ```
//! use pascal_script::compiler::{Exports, Registry, compile};
//!
//! let mut registry = Registry::new(false);
//! registry
//!     .add_function("procedure Log(const S: String);")
//!     .unwrap();
//! let compiled = compile(&registry, "begin Log('Hello'); end.", &Exports::new()).unwrap();
//! assert!(compiled.program.find_proc("!MAIN").is_some());
//! ```

mod codegen;
mod consts;
mod decl;
mod exports;
mod expr;
mod external;
mod lexer;
mod messages;
mod parse;
mod registry;
mod stmt;
mod types;

use std::{
    collections::{HashMap, HashSet},
    fmt,
};

pub use self::{
    exports::{Exports, Place},
    messages::{Message, MessageKind, Position},
    registry::{ClassBuilder, ConstValue, Registry, RegistryError},
    types::Access,
};
use self::{
    expr::Callee,
    lexer::Lexer,
    messages::Error,
    stmt::{Loop, Nesting},
    types::{Decl, Env, Kind, TypeId},
};
use crate::{
    base::BaseType,
    builtins::Builtin,
    bytecode::{self, Const, Global, Import, Line, Mode, Op, Param, Proc, ProcKind, Program},
};

/// The name of the main block.
pub(crate) const MAIN: &str = "!MAIN";

/// The stack for the parser, which calls itself for each level of nesting.
const STACK_SIZE: usize = 256 << 20;

struct GlobalVar {
    /// In capitals.
    name: String,
    original: String,
    ty: TypeId,
    used: bool,
    pos: Position,
    imported: bool,
}

struct LocalVar {
    /// In capitals.
    name: String,
    ty: TypeId,
    used: bool,
    pos: Position,
}

struct Label {
    /// In capitals.
    name: String,
    /// Its order in the source, and the instruction which it stands at.
    place: Option<(u32, u32)>,
}

struct Goto {
    op: usize,
    label: usize,
    /// Its order in the source.
    seq: u32,
}

/// A procedure of the script.
#[derive(Default)]
struct ScriptProc {
    /// In capitals.
    name: String,
    original: String,
    decl: Decl,
    vars: Vec<LocalVar>,
    /// The types of the variables which the compiler adds.
    temps: Vec<bytecode::TypeId>,
    labels: Vec<Label>,
    gotos: Vec<Goto>,
    code: Vec<Op>,
    lines: Vec<Line>,
    events: Vec<String>,
    forwarded: bool,
    result_used: bool,
    pos: Position,
}

/// Something outside of the script which the script calls.
struct ImportProc {
    import: Import,
    name: String,
    params: Vec<(String, Mode, TypeId)>,
    result: Option<TypeId>,
}

enum ProcEntry {
    Script(Box<ScriptProc>),
    Import(ImportProc),
}

/// The state of one compilation.
struct Compiler {
    lex: Lexer,
    env: Env,
    messages: Vec<Message>,
    /// The hints about functions which should not be used any more. The original
    /// gives them at once, before all other messages.
    hints: Vec<Message>,
    had_scan_error: bool,
    /// Whether the error has no place, as `CompileErrorKind::Unplaced`.
    is_unplaced: bool,
    depth: u32,
    seq: u32,
    vars: Vec<GlobalVar>,
    var_names: HashMap<String, usize>,
    procs: Vec<ProcEntry>,
    proc_names: HashMap<String, usize>,
    /// The registered functions which the script has named, in capitals.
    used_regs: HashSet<String>,
    imports: HashMap<String, usize>,
    /// The procedure which the statements belong to.
    current: usize,
    /// The variables of the `with` statements around: the slot and the type.
    with: Vec<(i32, TypeId)>,
    loops: Option<Loop>,
    nesting: Nesting,
    types: Vec<bytecode::Type>,
    lowered: HashMap<TypeId, bytecode::TypeId>,
    consts: Vec<Const>,
    const_index: HashMap<String, u32>,
    line_starts: Vec<usize>,
    source: Vec<u8>,
    exports: Exports,
}

impl Compiler {
    fn new(source: &[u8], env: Env) -> Self {
        let starts = source
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| i + 1);
        let main = ScriptProc {
            name: MAIN.into(),
            original: MAIN.into(),
            ..Default::default()
        };
        let mut c = Compiler {
            lex: Lexer::new(source),
            env,
            messages: vec![],
            hints: vec![],
            had_scan_error: false,
            is_unplaced: false,
            depth: 0,
            seq: 0,
            vars: vec![],
            var_names: HashMap::new(),
            procs: vec![ProcEntry::Script(Box::new(main))],
            proc_names: HashMap::from([(MAIN.into(), 0)]),
            used_regs: HashSet::new(),
            imports: HashMap::new(),
            current: 0,
            with: vec![],
            loops: None,
            nesting: Nesting::default(),
            types: vec![],
            lowered: HashMap::new(),
            consts: vec![],
            const_index: HashMap::new(),
            line_starts: std::iter::once(0).chain(starts).collect(),
            source: source.to_vec(),
            exports: Exports::default(),
        };
        c.next();
        c
    }

    fn script(&self, index: usize) -> &ScriptProc {
        match &self.procs[index] {
            ProcEntry::Script(p) => p,
            ProcEntry::Import(_) => unreachable!("only scripts are looked up by index"),
        }
    }

    fn script_mut(&mut self, index: usize) -> &mut ScriptProc {
        match &mut self.procs[index] {
            ProcEntry::Script(p) => p,
            ProcEntry::Import(_) => unreachable!("only scripts are looked up by index"),
        }
    }

    fn current(&self) -> &ScriptProc {
        self.script(self.current)
    }

    fn current_mut(&mut self) -> &mut ScriptProc {
        self.script_mut(self.current)
    }

    fn scripts(&self) -> impl Iterator<Item = &ScriptProc> {
        self.procs.iter().filter_map(|p| match p {
            ProcEntry::Script(p) => Some(&**p),
            ProcEntry::Import(_) => None,
        })
    }

    /// Whether a procedure with this name in capitals is there. A registered
    /// function counts only when the script has used it.
    fn has_proc(&self, name: &str) -> bool {
        self.proc_names.contains_key(name) || self.used_regs.contains(name)
    }

    /// `FindProc`. The name is in capitals.
    fn find_proc(&mut self, name: &str) -> Option<Callee> {
        if let Some(&p) = self.proc_names.get(name) {
            return Some(Callee::Script(p));
        }
        let reg = self.env.find_proc(name)?;
        if self.used_regs.insert(name.to_string())
            && let Some(text) = self.env.procs[reg].hint.clone()
        {
            let pos = self.lex.position();
            self.hints.push(Message {
                kind: MessageKind::Hint,
                text,
                pos,
            });
        }
        Some(Callee::Reg(reg))
    }

    /// The registered function for one of the language itself.
    fn builtin_proc(&mut self, builtin: Builtin) -> usize {
        // `Registry::new` registers them first and in this order.
        let index = builtin as usize;
        let name = self.env.procs[index].original.to_ascii_uppercase();
        self.used_regs.insert(name);
        index
    }

    fn add_global(&mut self, original: &str, ty: TypeId, pos: Position, imported: bool) {
        let name = original.to_ascii_uppercase();
        self.var_names
            .entry(name.clone())
            .or_insert(self.vars.len());
        self.vars.push(GlobalVar {
            name,
            original: original.to_string(),
            ty,
            used: imported,
            pos,
            imported,
        });
    }

    // The program

    fn intern_type(&mut self, ty: bytecode::Type) -> bytecode::TypeId {
        let index = self.types.iter().position(|t| *t == ty).unwrap_or_else(|| {
            self.types.push(ty);
            self.types.len() - 1
        });
        index as bytecode::TypeId
    }

    /// The type of the program for a type of the source.
    fn lower(&mut self, ty: TypeId) -> bytecode::TypeId {
        use bytecode::Type;
        let ty = self.env.resolve(ty);
        if let Some(&t) = self.lowered.get(&ty) {
            return t;
        }
        // Two types with parts are never the same, even if they look the same.
        let own = |c: &mut Self, t| {
            c.types.push(t);
            c.types.len() as bytecode::TypeId - 1
        };
        let index = match self.env.get(ty).kind.clone() {
            Kind::Record { fields } => {
                let fields = fields.iter().map(|f| self.lower(f.ty)).collect();
                own(self, Type::Record(fields))
            }
            Kind::Array { elem } => {
                let elem = self.lower(elem);
                own(self, Type::Array(elem))
            }
            Kind::StaticArray { elem, start, len } => {
                let elem = self.lower(elem);
                own(self, Type::StaticArray { elem, start, len })
            }
            Kind::Set { .. } => own(
                self,
                Type::Set {
                    bits: self.env.set_bits(ty),
                },
            ),
            Kind::Enum { high } => self.intern_type(match high {
                _ if ty == self.env.bool_type => Type::Boolean,
                0..=0xFF => Type::U8,
                0x100..=0xFFFF => Type::U16,
                _ => Type::U32,
            }),
            Kind::Proc { .. } => self.intern_type(Type::ProcPtr),
            Kind::Class(c) => self.intern_type(Type::Class(self.env.classes[c].original.clone())),
            Kind::Interface(i) => {
                let def = &self.env.interfaces[i];
                let ty = Type::Interface {
                    name: def.original.clone(),
                    guid: def.guid,
                };
                self.intern_type(ty)
            }
            Kind::Plain | Kind::Link(_) => {
                let ty = match self.env.base(ty) {
                    BaseType::U8 => Type::U8,
                    BaseType::S8 => Type::S8,
                    BaseType::U16 => Type::U16,
                    BaseType::S16 => Type::S16,
                    BaseType::S32 => Type::S32,
                    BaseType::S64 => Type::S64,
                    BaseType::U64 => Type::U64,
                    BaseType::Single => Type::Single,
                    BaseType::Double => Type::Double,
                    BaseType::Extended => Type::Extended,
                    BaseType::Currency => Type::Currency,
                    BaseType::String => Type::AnsiString,
                    BaseType::PChar => Type::PChar,
                    BaseType::Char => Type::AnsiChar,
                    BaseType::WideChar => Type::WideChar,
                    BaseType::WideString => Type::WideString,
                    BaseType::UnicodeString => Type::UnicodeString,
                    BaseType::Variant | BaseType::NotificationVariant => Type::Variant,
                    BaseType::ProcPtr => Type::ProcPtr,
                    BaseType::Pointer => Type::Any,
                    // A type as a value is a number.
                    _ => Type::U32,
                };
                self.intern_type(ty)
            }
        };
        self.lowered.insert(ty, index);
        index
    }

    fn intern_const(&mut self, c: Const) -> u32 {
        let next = self.consts.len() as u32;
        let index = *self.const_index.entry(format!("{c:?}")).or_insert(next);
        if index == next {
            self.consts.push(c);
        }
        index
    }

    /// The line and the column of a place, both counted from 1. The column is in
    /// units of UTF-16.
    fn line_column(&self, offset: u32) -> (u32, u32) {
        let offset = (offset as usize).min(self.source.len());
        let line = self.line_starts.partition_point(|&s| s <= offset);
        let start = self.line_starts[line - 1];
        let before = std::string::String::from_utf8_lossy(&self.source[start..offset]);
        (line as u32, before.encode_utf16().count() as u32 + 1)
    }

    fn finish_messages(&mut self) -> Vec<Message> {
        let mut all = std::mem::take(&mut self.hints);
        all.append(&mut self.messages);
        for m in &mut all {
            (m.pos.row, m.pos.col) = self.line_column(m.pos.offset);
        }
        all
    }

    fn build(&mut self) -> Program {
        let mut procs = vec![];
        for entry in std::mem::take(&mut self.procs) {
            procs.push(match entry {
                ProcEntry::Script(p) => self.build_script(*p),
                ProcEntry::Import(p) => Proc {
                    name: p.name,
                    params: p
                        .params
                        .into_iter()
                        .map(|(name, mode, ty)| Param {
                            name,
                            mode,
                            ty: self.lower(ty),
                        })
                        .collect(),
                    result: p.result.map(|t| self.lower(t)),
                    events: vec![],
                    kind: ProcKind::Import(p.import),
                },
            });
        }
        let vars = std::mem::take(&mut self.vars);
        let globals = vars
            .into_iter()
            .map(|v| Global {
                name: v.original,
                ty: self.lower(v.ty),
                imported: v.imported,
            })
            .collect();
        Program {
            is_64bit: self.env.is_64bit,
            types: std::mem::take(&mut self.types),
            consts: std::mem::take(&mut self.consts),
            globals,
            procs,
        }
    }

    fn build_script(&mut self, p: ScriptProc) -> Proc {
        let result = p.decl.result.map(|t| self.lower(t));
        let vars: Vec<_> = p.vars.iter().map(|v| self.lower(v.ty)).collect();
        let mut code = p.code;
        for goto in &p.gotos {
            if let Some((_, target)) = p.labels[goto.label].place {
                code[goto.op] = Op::Jump(target);
            }
        }
        if code.is_empty() {
            code.push(Op::Ret);
        }
        Proc {
            name: p.original,
            params: p
                .decl
                .params
                .into_iter()
                .map(|p| Param {
                    name: p.name,
                    mode: p.mode,
                    ty: self.lower(p.ty.unwrap_or_default()),
                })
                .collect(),
            result,
            events: p.events,
            kind: ProcKind::Script {
                locals: result.into_iter().chain(vars).chain(p.temps).collect(),
                code,
                lines: p.lines,
            },
        }
    }
}

/// A compiled script, and the hints and warnings about it.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The program.
    pub program: Program,
    /// The hints and warnings, in the order in which Inno Setup shows them.
    pub messages: Vec<Message>,
}

/// Why a script does not compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    /// The hints which came up before the error.
    pub hints: Vec<Message>,
    /// The error itself.
    pub kind: CompileErrorKind,
}

/// The error in a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileErrorKind {
    /// An error in the source.
    Source(Message),
    /// An error in the source whose place the original does not know either.
    Unplaced(String),
    /// Something outside of the source needs a function which is not there or has
    /// other parameters, such as a `Check:` parameter.
    Export {
        /// The message.
        text: String,
        /// Where the function is needed.
        place: Place,
    },
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            CompileErrorKind::Source(m) => write!(f, "Column {}:\r\n{}", m.pos.col, m.text),
            CompileErrorKind::Unplaced(text) | CompileErrorKind::Export { text, .. } => {
                f.write_str(text)
            }
        }
    }
}

impl std::error::Error for CompileError {}

/// Compiles a script. `exports` are the functions which the host calls.
pub fn compile(
    registry: &Registry,
    source: &str,
    exports: &Exports,
) -> Result<Compiled, CompileError> {
    let env = registry.env().clone();
    let exports = exports.clone();
    let run = move || compile_here(env, source.as_bytes(), exports);
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, run);
        match thread.map(|t| t.join()) {
            Ok(Ok(result)) => result,
            Ok(Err(panic)) => std::panic::resume_unwind(panic),
            Err(e) => Err(CompileError {
                hints: vec![],
                kind: CompileErrorKind::Source(Message {
                    kind: MessageKind::Error,
                    text: Error::Internal(e.to_string()).to_string(),
                    pos: Position {
                        offset: 0,
                        row: 1,
                        col: 1,
                    },
                }),
            }),
        }
    })
}

fn compile_here(env: Env, source: &[u8], exports: Exports) -> Result<Compiled, CompileError> {
    let mut c = Compiler::new(source, env);
    c.exports = exports;
    for v in std::mem::take(&mut c.env.vars) {
        c.add_global(&v.original, v.ty, Position::default(), true);
    }
    let mut program = None;
    let mut export = Ok(());
    if c.script_text().is_some() {
        export = c.exports_from_host();
        if export.is_ok() {
            export = c.exports.check();
        }
        let built = c.build();
        match built.validate() {
            Ok(()) => program = Some(built),
            Err(e) => c.report(Error::Internal(e.to_string())),
        }
    }
    let mut messages = c.finish_messages();
    if let Some(i) = messages.iter().position(|m| m.kind == MessageKind::Error) {
        let message = messages.remove(i);
        let kind = if c.is_unplaced {
            CompileErrorKind::Unplaced(message.text)
        } else {
            CompileErrorKind::Source(message)
        };
        messages.truncate(i);
        return Err(CompileError {
            hints: messages,
            kind,
        });
    }
    match (program, export) {
        (_, Err((text, place))) => {
            let kind = CompileErrorKind::Export { text, place };
            Err(CompileError {
                hints: messages,
                kind,
            })
        }
        (Some(program), Ok(())) => Ok(Compiled { program, messages }),
        (None, Ok(())) => {
            let pos = Position {
                offset: 0,
                row: 1,
                col: 1,
            };
            let text = Error::Internal("no message".into()).to_string();
            let message = Message {
                kind: MessageKind::Error,
                text,
                pos,
            };
            Err(CompileError {
                hints: messages,
                kind: CompileErrorKind::Source(message),
            })
        }
    }
}
