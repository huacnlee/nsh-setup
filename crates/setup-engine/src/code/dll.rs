// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions of DLLs, and functions of the script that DLLs call.

use std::{cell::Cell, collections::HashMap, rc::Rc};

use pascal_script::{
    bytecode::{CallConv, DllImport, DllScope, Mode, Param, Proc, Type, TypeId},
    vm::{self, ProcRef, Value, Vm},
};
use setup_win::{
    Code, control_windows,
    library::{self, Function as Address, Incoming, Library, Returned},
    timers,
};

use super::{
    call::{Answer, Call, Function, answer},
    native::{self, Kind, Memory, Target, Types},
};
use crate::{
    Result,
    app::{App, Cx},
    path,
};

/// `ERROR_MOD_NOT_FOUND`
const MODULE_NOT_FOUND: Code = Code(126);
/// `ERROR_ACCESS_DENIED`
const ACCESS_DENIED: Code = Code(5);

/// Whether a call would give a window of ours another procedure. That would run on the thread of the window, where no
/// script does, and the window would not work any more.
fn replaces_window_procedure(import: &DllImport, args: &[Value]) -> bool {
    const PROCEDURE: i64 = -4;
    let names = [
        "SetWindowLongA",
        "SetWindowLongW",
        "SetWindowLongPtrA",
        "SetWindowLongPtrW",
    ];
    let number = |index: usize| args.get(index).and_then(Value::as_int);
    names.contains(&import.function.as_str())
        && number(1).is_some_and(|index| index as i32 == PROCEDURE as i32)
        && number(0).is_some_and(|window| timers::is_of_other_thread(window as isize))
}

/// A function that the script imports.
#[derive(Clone, Debug)]
enum Imported {
    /// It is found with the first call.
    Later {
        dll: String,
    },
    Found {
        dll: String,
        address: Address,
    },
    /// It was not found, and is not looked for again.
    Failed,
}

/// The DLLs of the script.
#[derive(Debug, Default)]
pub(super) struct Libraries {
    /// By their names as the script gives them.
    loaded: HashMap<String, Library>,
    /// By the names of the procedures.
    imports: HashMap<String, Imported>,
    last_error: Code,
    /// The error of a function that a DLL called. It goes on when the script does.
    pub(super) failure: Option<vm::Error>,
}

impl Libraries {
    fn find(
        &mut self,
        dll: &str,
        function: &str,
        altered: bool,
    ) -> std::result::Result<Address, Code> {
        if dll.is_empty() {
            return Err(MODULE_NOT_FOUND);
        }
        let library = match self.loaded.get(dll) {
            Some(library) => *library,
            None => {
                let library = library::load_with_messages(dll, altered)?;
                self.loaded.insert(dll.to_owned(), library);
                library
            }
        };
        let found = library::function(library, function)?;
        let name = path::name(dll).to_ascii_lowercase();
        let is_user = matches!(name.as_str(), "user32" | "user32.dll");
        let replacement = is_user
            .then(|| {
                timers::replacement(function).or_else(|| control_windows::replacement(function))
            })
            .flatten();
        Ok(replacement.unwrap_or(found))
    }
}

thread_local! {
    /// Who runs the script, for DLLs that call it.
    static RUNNING: Cell<Option<(*mut App, *mut Vm)>> = const { Cell::new(None) };

    /// Whether something outside may call the script at any time, as a timer does.
    static HAS_CALLBACKS: Cell<bool> = const { Cell::new(false) };
}

/// Notes that something outside may ask for the script or its controls at any time.
pub(super) fn expect_calls() {
    HAS_CALLBACKS.set(true);
}

/// Does something for a call from outside. Returns nothing if no script runs on this thread.
pub(super) fn with_running<T>(work: impl FnOnce(&mut App, &mut Vm) -> T) -> Option<T> {
    let (app, vm) = RUNNING.get()?;
    // SAFETY: the script runs on this thread, and waits for the function that called this.
    unsafe { Some(work(&mut *app, &mut *vm)) }
}

/// Keeps an error for the script, which goes on with it after the call of the DLL.
pub(super) fn fail(error: vm::Error) {
    with_running(|app, _| app.code.libraries.failure.get_or_insert(error).clone());
}

/// Whether the script gave one of its procedures to Windows or a DLL.
pub(super) fn has_callbacks() -> bool {
    HAS_CALLBACKS.get()
}

/// Remembers who runs the script.
pub(super) fn set_running(app: &mut App, vm: &mut Vm) {
    RUNNING.set(Some((&raw mut *app, &raw mut *vm)));
}

impl App {
    /// Unloads what the script has loaded, and closes what it left open.
    pub fn close_script(&mut self) {
        RUNNING.set(None);
        for library in std::mem::take(&mut self.code)
            .libraries
            .loaded
            .into_values()
        {
            // SAFETY: the script does not run anymore.
            unsafe { library::free(library) };
        }
    }

    /// The path of the DLL, or an empty text for the DLL of another program.
    fn dll_path(&mut self, import: &DllImport) -> Result<String> {
        let is_elsewhere = match import.scope {
            DllScope::Both => false,
            DllScope::SetupOnly => self.is_uninstaller,
            DllScope::UninstallOnly => !self.is_uninstaller,
        };
        if is_elsewhere || (self.is_uninstaller && !import.files.is_empty()) {
            return Ok(String::new());
        }
        let mut cx = Cx {
            app: self,
            vm: None,
        };
        if import.files.is_empty() {
            return cx.expand(&import.dll);
        }
        let mut first = None;
        for name in &import.files {
            let name = cx.expand(name)?;
            let path = path::add_backslash(&cx.temp_dir) + &name;
            if !setup_win::files::file_exists(&path) {
                cx.extract_temporary_file(&name)?;
            }
            first.get_or_insert(path);
        }
        Ok(first.unwrap_or_default())
    }

    pub(super) fn link_dll(
        &mut self,
        proc: &Proc,
        import: &DllImport,
    ) -> std::result::Result<(), vm::Error> {
        self.log("-- DLL function import --");
        let scope = match import.scope {
            DllScope::Both => "",
            DllScope::SetupOnly => "setup:",
            DllScope::UninstallOnly => "uninstall:",
        };
        let spelled = match import.files.is_empty() {
            true => import.dll.clone(),
            false => format!("files:{}", import.files.join(",")),
        };
        self.log(format!(
            "Function and DLL name: {}@{scope}{spelled}",
            import.function
        ));
        let dll = self.dll_path(import)?;
        if dll.is_empty() {
            self.log("Skipping.");
        } else {
            self.log(format!("Importing the DLL function. Dest DLL name: {dll}"));
        }
        let imported = if import.delay_load || dll.is_empty() {
            Imported::Later { dll: dll.clone() }
        } else {
            let found =
                self.code
                    .libraries
                    .find(&dll, &import.function, import.altered_search_path);
            match found {
                Ok(address) => Imported::Found {
                    dll: dll.clone(),
                    address,
                },
                Err(code) => {
                    self.log(format!(
                        "Failed to import the DLL function ({}).",
                        code.0 as i32
                    ));
                    return Err(vm::Error::cannot_import(format!("dll:<utf8>{dll}")));
                }
            }
        };
        if !dll.is_empty() {
            let is_delayed = if import.delay_load { "Yes" } else { "No" };
            self.log(format!(
                "Successfully imported the DLL function. Delay loaded? {is_delayed}"
            ));
        }
        let imports = &mut self.code.libraries.imports;
        imports.insert(proc.name.to_ascii_lowercase(), imported);
        Ok(())
    }

    /// Finds the function of an import, and loads its DLL if necessary.
    fn imported(&mut self, proc: &Proc, import: &DllImport) -> Option<Address> {
        let key = proc.name.to_ascii_lowercase();
        let libraries = &mut self.code.libraries;
        let dll = match libraries.imports.get(&key)? {
            Imported::Found { address, .. } => return Some(*address),
            Imported::Failed => return None,
            Imported::Later { dll } => dll.clone(),
        };
        let found = libraries.find(&dll, &import.function, import.altered_search_path);
        let imported = match found {
            Ok(address) => Imported::Found { dll, address },
            Err(_) => Imported::Failed,
        };
        libraries.imports.insert(key, imported);
        found.ok()
    }

    pub(super) fn call_import(
        &mut self,
        vm: &mut Vm,
        import: &DllImport,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        let Some(function) = self.imported(proc, import) else {
            return Err(vm::Error::could_not_call());
        };
        if replaces_window_procedure(import, args) {
            self.log("The procedure of a window of Setup cannot be replaced");
            self.code.libraries.last_error = ACCESS_DENIED;
            return Ok(Some(0.into()));
        }
        let program = vm.shared_program();
        set_running(self, vm);
        let target = Target {
            function,
            object: None,
            params: &proc.params,
            result: proc.result,
            is_c: matches!(import.conv, CallConv::Cdecl | CallConv::Stdcall),
            safecall: false,
        };
        // SAFETY: the script says what the function takes.
        let (result, error) = unsafe {
            native::call(Types(&program.types), &target, args, &mut |proc| {
                method(proc)
            })?
        };
        self.code.libraries.last_error = error;
        self.finish_callbacks()?;
        Ok(result)
    }

    /// Goes on with the error of a function that a DLL called.
    pub(super) fn finish_callbacks(&mut self) -> std::result::Result<(), vm::Error> {
        self.code.libraries.failure.take().map_or(Ok(()), Err)
    }

    pub(super) fn unload(&mut self, name: &str) {
        let libraries = &mut self.code.libraries;
        for import in libraries.imports.values_mut() {
            if let Imported::Found { dll, .. } = import
                && dll == name
            {
                *import = Imported::Later { dll: dll.clone() };
            }
        }
        if let Some(library) = libraries.loaded.remove(name) {
            // SAFETY: the script says that it does not need the DLL anymore.
            unsafe { library::free(library) };
        }
    }

    pub(super) fn last_dll_error(&self) -> i32 {
        self.code.libraries.last_error.0 as i32
    }
}

/// A procedure of the script that a DLL can call.
struct Callback {
    proc: ProcRef,
    params: Vec<Param>,
    result: Option<TypeId>,
    /// Whether the first argument is for a method, and means nothing here.
    is_method: bool,
}

/// Makes a function that calls a procedure of the script. It lives until the program ends.
fn new_callback(proc: ProcRef, is_method: bool) -> std::result::Result<usize, vm::Error> {
    let ProcRef::Script(id) = proc else {
        return Err(vm::Error::could_not_call());
    };
    let Some((_, vm)) = RUNNING.get() else {
        return Err(vm::Error::could_not_call());
    };
    // SAFETY: the script is running, as it calls this.
    let program = unsafe { (*vm).shared_program() };
    let declaration = &program.procs[id as usize];
    HAS_CALLBACKS.set(true);
    let callback = Box::new(Callback {
        proc,
        params: declaration.params.clone(),
        result: declaration.result,
        is_method,
    });
    library::create_callback(run, Box::leak(callback) as *const Callback as usize)
        .map_err(|code| vm::Error::exception(code.describe()))
}

/// A method of Delphi for a procedure pointer: the address of a function, and that of its object.
fn method(proc: ProcRef) -> std::result::Result<[u64; 2], vm::Error> {
    match proc {
        ProcRef::Nil => Ok([0, 0]),
        proc => Ok([new_callback(proc, true)? as u64, 0]),
    }
}

/// Runs the procedure of a callback.
extern "system" fn run(context: usize, incoming: Incoming) -> Returned {
    // The script belongs to one thread.
    let Some((app, vm)) = RUNNING.get() else {
        return Returned::default();
    };
    // SAFETY: the callback is never freed. The script runs on this thread, and waits for the function that called this.
    let (callback, app, vm) = unsafe { (&*(context as *const Callback), &mut *app, &mut *vm) };
    if app.code.libraries.failure.is_some() {
        return Returned::default();
    }
    let program = vm.shared_program();
    // SAFETY: the DLL calls the procedure as the script declares it.
    match unsafe { callback.run(app, vm, Types(&program.types), incoming) } {
        Ok(returned) => returned,
        Err(error) => {
            app.code.libraries.failure = Some(error);
            Returned::default()
        }
    }
}

impl Callback {
    /// # Safety
    /// The caller must have passed the arguments that the script declares.
    unsafe fn run(
        &self,
        app: &mut App,
        vm: &mut Vm,
        types: Types<'_>,
        incoming: Incoming,
    ) -> std::result::Result<Returned, vm::Error> {
        let memory = Memory::new(types);
        let mut next = usize::from(self.is_method);
        let mut take = || {
            next += 1;
            next - 1
        };
        // SAFETY: as the caller says.
        unsafe {
            let result_place = self
                .result
                .filter(|&ty| types.returns_by_address(ty))
                .map(|_| incoming.integer(take()) as *mut u8);
            let mut references = Vec::new();
            let mut args = Vec::new();
            for param in &self.params {
                let index = take();
                let kind = match param.mode {
                    Mode::In => types.kind(param.ty, !self.is_method),
                    _ => Kind::Address,
                };
                let place = match kind {
                    Kind::Single | Kind::Double => incoming.real(index),
                    _ => incoming.integer(index),
                };
                let from = match kind {
                    Kind::Address => place as *const u8,
                    _ => (&raw const place).cast(),
                };
                let value = match from.is_null() {
                    true => read_empty(&memory, param.ty)?,
                    false => memory.read(param.ty, &Value::None, from)?,
                };
                if param.mode != Mode::In && !from.is_null() {
                    references.push((args.len(), param.ty, from.cast_mut()));
                }
                args.push(value);
            }
            let result = vm.call(app, self.proc, &mut args)?;
            for (index, ty, place) in references {
                give(types, ty, &args[index], place)?;
            }
            let (Some(ty), Some(result)) = (self.result, result) else {
                return Ok(Returned::default());
            };
            if let Some(place) = result_place {
                give(types, ty, &result, place)?;
                return Ok(Returned {
                    integer: place as u64,
                    real: 0,
                });
            }
            let mut place = 0_u64;
            Memory::giving_away(types).write(ty, &result, (&raw mut place).cast())?;
            // As in the original, the caller takes the register that it needs.
            Ok(Returned {
                integer: place,
                real: place,
            })
        }
    }
}

/// The empty value of a type.
fn read_empty(memory: &Memory<'_>, ty: TypeId) -> std::result::Result<Value, vm::Error> {
    let zeros = vec![0_u64; memory.types.size(ty).div_ceil(8).max(1)];
    // SAFETY: zeros are an empty value of any type.
    unsafe { memory.read(ty, &Value::None, zeros.as_ptr().cast()) }
}

/// Puts a value where the caller wants it, and lets go of what was there.
unsafe fn give(
    types: Types<'_>,
    ty: TypeId,
    value: &Value,
    place: *mut u8,
) -> std::result::Result<(), vm::Error> {
    // SAFETY: the caller has a valid value there.
    unsafe {
        match types.get(ty) {
            Type::WideString => {
                setup_win::ole::free_text(place.cast::<*mut u16>().read_unaligned())
            }
            Type::Variant => setup_win::ole::clear(place),
            Type::Interface { .. } => drop(setup_win::ole::Object::from_raw(
                place.cast::<*mut std::ffi::c_void>().read_unaligned(),
            )),
            _ => {}
        }
        std::ptr::write_bytes(place, 0, types.size(ty));
        Memory::giving_away(types).write(ty, value, place)
    }
}

fn create_callback(call: &mut Call<'_>) -> Answer {
    match call.proc(0) {
        ProcRef::Nil => Err(call.internal_error("Invalid Method value").into()),
        proc => answer(new_callback(proc, false)? as i64),
    }
}

/// Keeps a text at its address, so that numbers can lead to it.
fn string_to_integer(call: &mut Call<'_>) -> Answer {
    static EMPTY: u16 = 0;
    let text = Rc::new(call.units(0));
    call.set(0, Value::Wide(text.clone()));
    let address = match text.is_empty() {
        true => &raw const EMPTY,
        false => native::wide_address(&text),
    };
    call.code.texts.push(text);
    answer(address as i64)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("createcallback", create_callback),
    ("caststringtointeger", string_to_integer),
    ("castintegertostring", |c| {
        // SAFETY: the script says that a text is there.
        let text = unsafe { setup_win::ole::zero_text(c.long(0) as *const u16) };
        answer(Value::Wide(Rc::new(text)))
    }),
];
