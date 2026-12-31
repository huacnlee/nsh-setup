// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! The virtual machine which runs a [`Program`].
//!
//! It behaves as `TPSExec` in `uPSRuntime.pas`, but has its own instructions. Whatever is not of
//! the language itself goes to a [`Host`].

mod builtins;
mod error;
mod exec;
mod host;
mod number;
mod ops;
mod value;
mod variant;

use std::rc::Rc;

pub use self::{
    error::{Error, ErrorCode, Location, error_text},
    host::{CodePage, Host, NoHost},
    value::{
        AnyValue, Elements, InterfaceRef, ObjectRef, Place, ProcRef, Value, Variant, VariantArray,
    },
};
use self::{
    exec::{Frame, Handler},
    ops::Runtime,
};
use crate::bytecode::{LoadError, Mode, Proc, ProcId, ProcKind, Program};

/// A script which is ready to run, with its variables.
#[cfg_attr(feature = "compiler", doc = "```")]
#[cfg_attr(not(feature = "compiler"), doc = "```ignore")]
/// use pascal_script::{
///     compiler::{Exports, Registry, compile},
///     vm::{NoHost, Value, Vm},
/// };
///
/// let source = "function Twice(S: String): String; begin Result := S + S; end;";
/// let compiled = compile(&Registry::new(false), source, &Exports::new()).unwrap();
/// let mut vm = Vm::new(compiled.program, &mut NoHost).unwrap();
/// let result = vm.call_by_name(&mut NoHost, "Twice", &mut [Value::from("ab")]).unwrap();
/// assert_eq!(result.unwrap().as_string().unwrap(), "abab");
/// ```
#[derive(Debug)]
pub struct Vm {
    rt: Rc<Runtime>,
    globals: Vec<Value>,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    handlers: Vec<Handler>,
    /// The error which no handler has taken yet (`ExEx`).
    pending: Option<Error>,
    /// The last error when no handler is there (`LastEx`).
    last: Option<Error>,
    /// How many calls of the host lie within each other.
    depth: u32,
}

/// Why a program cannot run.
#[derive(Clone, Debug, PartialEq)]
pub enum StartError {
    /// The bytes are not a program.
    Load(LoadError),
    /// The host does not have something which the program needs.
    Link(Error),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::Load(e) => e.fmt(f),
            StartError::Link(e) => write!(f, "Script error: {}", e.message()),
        }
    }
}

impl std::error::Error for StartError {}

impl From<LoadError> for StartError {
    fn from(e: LoadError) -> Self {
        StartError::Load(e)
    }
}

impl Vm {
    /// Gets a program ready to run.
    pub fn new(program: Program, host: &mut dyn Host) -> Result<Self, StartError> {
        program.validate()?;
        for proc in &program.procs {
            if let ProcKind::Import(import) = &proc.kind {
                host.link(proc, import).map_err(StartError::Link)?;
            }
        }
        let rt = Runtime::new(program, CodePage::default());
        let globals = rt
            .program
            .globals
            .iter()
            .map(|g| rt.default(g.ty))
            .collect::<Result<_, _>>();
        Ok(Vm {
            globals: globals.map_err(StartError::Link)?,
            rt: Rc::new(rt),
            stack: vec![],
            frames: vec![],
            handlers: vec![],
            pending: None,
            last: None,
            depth: 0,
        })
    }

    /// Gets a program ready to run from its bytes.
    pub fn from_bytes(bytes: &[u8], host: &mut dyn Host) -> Result<Self, StartError> {
        Self::new(Program::from_bytes(bytes)?, host)
    }

    /// Sets how `AnsiString` and `String` convert. It is code page 1252 at first.
    pub fn set_code_page(&mut self, code_page: CodePage) {
        self.rt.code_page.set(code_page);
    }

    /// The program.
    pub fn program(&self) -> &Program {
        &self.rt.program
    }

    /// The program, for hosts that need it while the script runs.
    pub fn shared_program(&self) -> Rc<Program> {
        self.rt.program.clone()
    }

    /// The procedures of the script with their numbers. The first one is the main
    /// block, `!MAIN`.
    pub fn procs(&self) -> impl Iterator<Item = (ProcId, &Proc)> {
        self.program().script_procs()
    }

    /// The procedure of the script with this name in any case.
    pub fn find_proc(&self, name: &str) -> Option<ProcId> {
        self.program().find_proc(name)
    }

    /// The number of a global variable.
    fn find_global(&self, name: &str) -> Option<usize> {
        self.program()
            .globals
            .iter()
            .position(|g| g.name.eq_ignore_ascii_case(name))
    }

    /// The value of a global variable.
    pub fn global(&self, name: &str) -> Option<Value> {
        self.find_global(name).map(|i| self.globals[i].clone())
    }

    /// Sets a global variable, such as `WizardForm`. False if the script has no
    /// variable with this name.
    pub fn set_global(&mut self, name: &str, value: Value) -> Result<bool, Error> {
        let Some(i) = self.find_global(name) else {
            return Ok(false);
        };
        self.globals[i] = self.rt.fit(value, self.program().globals[i].ty)?;
        Ok(true)
    }

    /// The error which the script is handling, as `ExceptionType` and
    /// `ExceptionParam` see it: within `except` the one which it caught.
    pub fn last_error(&self) -> Option<&Error> {
        match self.handlers.last() {
            Some(h) => h.caught.as_ref(),
            None => self.last.as_ref(),
        }
    }

    /// The text for `GetExceptionMessage`.
    pub fn exception_message(&self) -> String {
        match self.last_error() {
            Some(e) => e.message(),
            None => "(There is no current exception)".into(),
        }
    }

    /// Runs the main block.
    pub fn run_main(&mut self, host: &mut dyn Host) -> Result<(), Error> {
        self.call(host, ProcRef::Script(0), &mut []).map(|_| ())
    }

    /// Calls a procedure by its name.
    pub fn call_by_name(
        &mut self,
        host: &mut dyn Host,
        name: &str,
        args: &mut [Value],
    ) -> Result<Option<Value>, Error> {
        match self.find_proc(name) {
            Some(p) => self.call(host, ProcRef::Script(p), args),
            None => Err(Error::new(ErrorCode::CouldNotCallProc, name)),
        }
    }

    /// Calls the procedures for an event: those with the attribute
    /// `<event('name')>` in the order of the source, then the one which has the
    /// name itself. `each` gets every result, and false stops.
    pub fn call_event(
        &mut self,
        host: &mut dyn Host,
        name: &str,
        args: &mut [Value],
        mut each: impl FnMut(Option<Value>) -> bool,
    ) -> Result<(), Error> {
        for proc in self.program().event_procs(name) {
            let result = self.call(host, ProcRef::Script(proc), args)?;
            if !each(result) {
                break;
            }
        }
        Ok(())
    }

    /// Calls a procedure pointer. This also works while the script waits for a
    /// function of the host, as for event handlers. What the procedure leaves in
    /// parameters by reference goes back into `args`.
    pub fn call(
        &mut self,
        host: &mut dyn Host,
        proc: ProcRef,
        args: &mut [Value],
    ) -> Result<Option<Value>, Error> {
        let index = match proc {
            ProcRef::Nil => return Err(Error::null_pointer()),
            ProcRef::Host(id) => return host.call_proc(self, id, args),
            ProcRef::Script(p) => p,
        };
        let rt = self.rt.clone();
        let Some(proc) = rt.program.procs.get(index as usize) else {
            return Err(Error::new(ErrorCode::OutOfProcRange, ""));
        };
        if proc.params.len() != args.len() {
            let text = match args.len() < proc.params.len() {
                true => "Not enough parameters",
                false => "Too many parameters",
            };
            return Err(Error::exception(text));
        }
        if self.depth >= exec::MAX_HOST_DEPTH {
            return Err(Error::out_of_memory());
        }
        // Variables for the parameters by reference, then the parameters.
        let cells = self.stack.len();
        for (param, arg) in proc.params.iter().zip(args.iter()) {
            let value = rt.fit(arg.clone(), param.ty);
            match value {
                Ok(value) => self.stack.push(value),
                Err(e) => {
                    self.stack.truncate(cells);
                    return Err(e);
                }
            }
        }
        let count = args.len();
        for i in (0..count).rev() {
            let value = match proc.params[i].mode {
                Mode::In => self.stack[cells + i].clone(),
                _ => value::Place {
                    root: value::Root::Stack(cells + i),
                    path: vec![],
                }
                .into(),
            };
            self.stack.push(value);
        }

        let pending = self.pending.take();
        let frames = self.frames.len();
        let handlers = self.handlers.len();
        self.depth += 1;
        let done = self.run(host, index);
        self.depth -= 1;
        self.frames.truncate(frames);
        self.handlers.truncate(handlers);
        self.pending = pending;

        for (i, param) in proc.params.iter().enumerate() {
            if param.mode != Mode::In
                && let Some(cell) = self.stack.get_mut(cells + i)
            {
                args[i] = std::mem::take(cell);
            }
        }
        let result = match done {
            Ok(()) if proc.result.is_some() => Ok(self.stack.pop()),
            Ok(()) => Ok(None),
            Err(e) => {
                self.last = Some(e.clone());
                Err(e)
            }
        };
        self.stack.truncate(cells);
        result
    }
}

impl From<Place> for Value {
    fn from(place: Place) -> Self {
        Value::Ref(Box::new(place))
    }
}
