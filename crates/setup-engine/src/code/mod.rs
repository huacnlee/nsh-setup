// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Calling functions of the script, and the functions that a script can call.

mod archive;
mod call;
pub(crate) mod classes;
mod dll;
mod download;
mod exec;
mod extract;
mod files;
mod forms;
mod hash;
mod ini;
mod messages;
mod native;
mod ole;
mod paths;
mod places;
mod registry;
mod strings;
mod system;
mod versions;
mod windows;
mod wizard;

use std::{collections::HashMap, rc::Rc, sync::LazyLock};

use pascal_script::{
    bytecode::{DllImport, Import, Proc},
    vm::{self, Host, InterfaceRef, ObjectRef, ProcRef, Value, Variant, Vm},
};
use setup_format::model::HeaderOptions;

use self::call::{Call, Function};
pub(crate) use self::files::system_text;
use crate::{
    Error, Result,
    app::{App, Cx},
};

impl From<Error> for vm::Error {
    fn from(error: Error) -> Self {
        Self::exception(error.text().to_owned()).with_payload(Rc::new(error))
    }
}

/// What the script has open.
#[derive(Debug, Default)]
pub struct State {
    /// The searches of `FindFirst`.
    finds: HashMap<i64, setup_win::files::Find>,
    /// The texts that numbers of the script lead to.
    texts: Vec<Rc<Vec<u16>>>,
    libraries: dll::Libraries,
    objects: classes::Objects,
    /// The trees of folders in windows.
    browsers: HashMap<setup_forms::Id, Rc<crate::browse::Browser>>,
    /// The properties without an effect that the log has named.
    quiet: std::collections::HashSet<(&'static str, String)>,
}

impl State {
    /// Whether something outside may call the script at any time.
    pub(crate) fn has_callbacks(&self) -> bool {
        dll::has_callbacks()
    }
}

/// Functions that need a wizard.
const ONLY_SETUP: &[&str] = &[
    "createcustompage",
    "createdownloadpage",
    "createextractionpage",
    "createinputdirpage",
    "createinputfilepage",
    "createinputoptionpage",
    "createinputquerypage",
    "createoutputmarqueeprogresspage",
    "createoutputmsgmemopage",
    "createoutputmsgpage",
    "createoutputprogresspage",
    "currentfilename",
    "currentsourcefilename",
    "downloadtemporaryfile",
    "downloadtemporaryfiledate",
    "downloadtemporaryfilesize",
    "downloadtemporaryfilewithissigverify",
    "execasoriginaluser",
    "extracttemporaryfile",
    "extracttemporaryfiles",
    "iscomponentselected",
    "istaskselected",
    "pagefromid",
    "pageindexfromid",
    "setdownloadcredentials",
    "shellexecasoriginaluser",
    "wizarddirvalue",
    "wizardgroupvalue",
    "wizardiscomponentselected",
    "wizardistaskselected",
    "wizardnoicons",
    "wizardselectcomponents",
    "wizardselectedcomponents",
    "wizardselectedtasks",
    "wizardselecttasks",
    "wizardsetuptype",
    "wizardsilent",
];

/// Functions that need an uninstaller.
const ONLY_UNINSTALL: &[&str] = &["uninstallsilent"];

/// The functions by their names in lower case.
static FUNCTIONS: LazyLock<HashMap<&str, Function>> = LazyLock::new(|| {
    [
        archive::TABLE,
        dll::TABLE,
        download::TABLE,
        exec::TABLE,
        extract::TABLE,
        files::TABLE,
        forms::TABLE,
        hash::TABLE,
        ini::TABLE,
        messages::TABLE,
        ole::TABLE,
        paths::TABLE,
        registry::TABLE,
        strings::TABLE,
        system::TABLE,
        versions::TABLE,
        windows::TABLE,
        wizard::TABLE,
    ]
    .into_iter()
    .flatten()
    .copied()
    .collect()
});

impl App {
    /// Fails when a function does not belong to this program.
    fn check_phase(&self, name: &str, key: &str) -> Result<()> {
        let phase = match self.is_uninstaller {
            true if ONLY_SETUP.contains(&key) => "Uninstall",
            false if ONLY_UNINSTALL.contains(&key) => "Setup",
            _ => return Ok(()),
        };
        Err(self.internal_error(format!("Cannot call \"{name}\" function during {phase}")))
    }
}

impl Host for App {
    fn link(&mut self, proc: &Proc, import: &Import) -> std::result::Result<(), vm::Error> {
        match import {
            Import::Dll(import) => self.link_dll(proc, import),
            _ => Ok(()),
        }
    }

    fn call_dll(
        &mut self,
        vm: &mut Vm,
        import: &DllImport,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        self.call_import(vm, import, proc, args)
    }

    fn unload_dll(&mut self, name: &str) -> std::result::Result<(), vm::Error> {
        self.unload(name);
        Ok(())
    }

    fn dll_last_error(&mut self) -> i32 {
        self.last_dll_error()
    }

    fn call_interface(
        &mut self,
        vm: &mut Vm,
        object: &InterfaceRef,
        _: &str,
        index: u32,
        safecall: bool,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        self.call_method_at(vm, object, index, safecall, proc, args)
    }

    fn query_interface(
        &mut self,
        object: &InterfaceRef,
        _: &str,
        guid: &[u8; 16],
    ) -> Option<InterfaceRef> {
        let object: &setup_win::ole::Object = object.downcast_ref()?;
        object.query(guid).map(InterfaceRef::new)
    }

    fn invoke(
        &mut self,
        _: &mut Vm,
        object: &InterfaceRef,
        name: &str,
        put: bool,
        args: Vec<Variant>,
    ) -> std::result::Result<Variant, vm::Error> {
        Self::invoke_member(object, name, put, &args)
    }

    fn call_function(
        &mut self,
        vm: &mut Vm,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        let key = proc.name.to_ascii_lowercase();
        self.check_phase(&proc.name, &key)?;
        let Some(function) = FUNCTIONS.get(key.as_str()) else {
            return Err(vm::Error::cannot_import(&proc.name));
        };
        let value = self.with_call(vm, &proc.name, args, |call| {
            if call.ui.get().is_touched {
                call.sync_wizard_form();
            }
            function(call)
        })?;
        Ok(match value {
            Value::None => None,
            value => Some(value),
        })
    }

    fn construct(
        &mut self,
        vm: &mut Vm,
        class: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<ObjectRef, vm::Error> {
        self.with_call(vm, &proc.name, args, |call| classes::construct(call, class))
    }

    fn call_method(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        let value = self.with_call(vm, &proc.name, args, |call| {
            classes::method(call, object, class)
        })?;
        Ok(match value {
            Value::None => None,
            value => Some(value),
        })
    }

    fn get_property(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        name: &str,
        index: &[Value],
    ) -> std::result::Result<Value, vm::Error> {
        self.with_call(vm, name, &mut index.to_vec(), |call| {
            classes::get(call, object, class)
        })
    }

    fn set_property(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        name: &str,
        index: &[Value],
        value: Value,
    ) -> std::result::Result<(), vm::Error> {
        let mut args = index.to_vec();
        args.push(value);
        self.with_call(vm, name, &mut args, |call| {
            classes::set(call, object, class)
        })
        .map(drop)
    }

    fn is_instance(&mut self, object: ObjectRef, class: &str) -> bool {
        self.is_of(object, class)
    }

    fn call_proc(
        &mut self,
        vm: &mut Vm,
        proc: u64,
        args: &mut [Value],
    ) -> std::result::Result<Option<Value>, vm::Error> {
        let sender = args.first().and_then(Value::as_object);
        let sender = sender.and_then(|sender| self.control_of(sender));
        let mut cx = Cx {
            app: self,
            vm: Some(vm),
        };
        cx.run_handler(proc, sender)?;
        Ok(None)
    }
}

impl App {
    /// Does something for the script, which may call the script again.
    fn with_call<T>(
        &mut self,
        vm: &mut Vm,
        name: &str,
        args: &mut [Value],
        act: impl FnOnce(&mut Call<'_>) -> std::result::Result<T, vm::Error>,
    ) -> std::result::Result<T, vm::Error> {
        dll::set_running(self, vm);
        let value = act(&mut Call {
            cx: Cx {
                app: self,
                vm: Some(vm),
            },
            name,
            args,
        })?;
        self.finish_callbacks()?;
        Ok(value)
    }
}

/// Turns an error of the script into one of the engine.
pub fn script_error(error: &vm::Error) -> Error {
    let payload = error
        .payload
        .as_ref()
        .and_then(|payload| payload.downcast_ref());
    match payload {
        Some(Error::Abort) => Error::Abort,
        _ => Error::Message(error.to_string()),
    }
}

/// Like [`script_error`], for a function that the script gave to another function, which then fails with the same text.
fn callback_error(error: &vm::Error) -> Error {
    match script_error(error) {
        Error::Abort => Error::Abort,
        Error::Message(_) => Error::Message(error.message()),
    }
}

/// Calls a function of the script that hears of progress. It returns false to stop.
fn report_progress(
    cx: &mut Cx<'_>,
    proc: ProcRef,
    [first, second]: [&str; 2],
    progress: i64,
    maximum: i64,
) -> Result<bool> {
    let Some(vm) = cx.vm.as_deref_mut() else {
        return Ok(true);
    };
    let mut arguments = [first.into(), second.into(), progress.into(), maximum.into()];
    let result = vm
        .call(&mut *cx.app, proc, &mut arguments)
        .map_err(|error| callback_error(&error))?;
    Ok(result.and_then(|value| value.as_bool()).unwrap_or_default())
}

impl Cx<'_> {
    /// Whether the script has a function for an event.
    pub fn has_event(&self, name: &str) -> bool {
        self.vm
            .as_ref()
            .is_some_and(|vm| !vm.program().event_procs(name).is_empty())
    }

    /// Calls all functions for an event. `each` gets their results, and true stops.
    fn call_all(
        &mut self,
        name: &str,
        arguments: &mut [Value],
        mut each: impl FnMut(Option<Value>) -> bool,
    ) -> Result<()> {
        let procs = match &self.vm {
            Some(vm) => vm.program().event_procs(name),
            None => return Ok(()),
        };
        for proc in procs {
            if each(self.call_script(ProcRef::Script(proc), arguments)?) {
                break;
            }
        }
        Ok(())
    }

    /// Notes who runs the script, for timers and DLLs that call it.
    pub(crate) fn set_script_running(&mut self) {
        if let Some(vm) = self.vm.as_deref_mut() {
            dll::set_running(self.app, vm);
        }
    }

    /// Calls a procedure of the script, with controls that show the state of the wizard. What the script changes in
    /// them goes back to the wizard.
    pub(crate) fn call_script(
        &mut self,
        proc: ProcRef,
        arguments: &mut [Value],
    ) -> Result<Option<Value>> {
        self.sync_wizard_form();
        let Some(vm) = self.vm.as_deref_mut() else {
            return Ok(None);
        };
        dll::set_running(self.app, vm);
        let result = vm
            .call(&mut *self.app, proc, arguments)
            .map_err(|error| script_error(&error));
        if self.ui.get().is_touched {
            self.sync_wizard_form();
        }
        result
    }

    /// Creates the objects of the window that the program has, and lets the script use them.
    pub(crate) fn create_wizard_objects(&mut self) -> Result<()> {
        let forms = {
            let forms = self.ui.get();
            let wizard = forms.wizard.as_ref().map(|form| form.form);
            let uninstaller = forms.uninstaller.as_ref().map(|form| form.form);
            [
                ("WizardForm", wizard),
                ("UninstallProgressForm", uninstaller),
            ]
        };
        for (name, form) in forms {
            let Some(form) = form else {
                continue;
            };
            let object = self.create_objects(form);
            if let Some(vm) = self.vm.as_deref_mut() {
                vm.set_global(name, Value::Object(object))
                    .map_err(|error| script_error(&error))?;
            }
        }
        let list = self
            .ui
            .get()
            .wizard
            .as_ref()
            .map(|form| form.components_list);
        if let Some(list) = list {
            let options = self.setup.header.options;
            let is_flat = options.contains(HeaderOptions::FLAT_COMPONENTS_LIST);
            self.store_property(list, "flat", is_flat.into());
        }
        self.create_page_objects();
        Ok(())
    }

    /// Calls the procedures for an event, if there are any.
    pub fn run_event(&mut self, name: &str, arguments: &[Value]) -> Result<()> {
        self.call_all(name, &mut arguments.to_vec(), |_| false)
    }

    /// Like [`run_event`](Self::run_event), but keeps what the procedures leave in parameters by reference.
    pub fn run_event_mut(&mut self, name: &str, arguments: &mut [Value]) -> Result<()> {
        self.call_all(name, arguments, |_| false)
    }

    /// Calls the functions for an event until one returns `stop`. Returns the last result, or `default` without any.
    pub fn run_boolean_event(
        &mut self,
        name: &str,
        arguments: &[Value],
        stop: bool,
        default: bool,
    ) -> Result<bool> {
        let mut answer = default;
        self.call_all(name, &mut arguments.to_vec(), |result| {
            answer = result
                .and_then(|result| result.as_bool())
                .unwrap_or_default();
            answer == stop
        })?;
        Ok(answer)
    }

    /// Calls the functions for an event until one returns something other than 0.
    pub fn run_integer_event(
        &mut self,
        name: &str,
        arguments: &[Value],
        default: i32,
    ) -> Result<i32> {
        let mut answer = default;
        self.call_all(name, &mut arguments.to_vec(), |result| {
            answer = result
                .and_then(|result| result.as_int())
                .unwrap_or_default() as i32;
            answer != 0
        })?;
        Ok(answer)
    }

    /// Calls the functions for an event until one returns a text that is not empty.
    pub fn run_string_event(
        &mut self,
        name: &str,
        arguments: &mut [Value],
        default: &str,
    ) -> Result<String> {
        let mut answer = default.to_owned();
        self.call_all(name, arguments, |result| {
            answer = result
                .and_then(|result| result.as_string())
                .unwrap_or_default();
            !answer.is_empty()
        })?;
        Ok(answer)
    }

    /// Calls the function of the script that an entry names.
    pub fn run_function(&mut self, name: &str, arguments: &[Value]) -> Result<Option<Value>> {
        let Some(vm) = self.vm.as_deref_mut() else {
            return Err(self.internal_error("The installer has no script"));
        };
        if vm.find_proc(name).is_none() {
            return Err("Script error: Could not call proc".into());
        }
        if self.app.ui.get().is_touched {
            self.sync_wizard_form();
        }
        let Some(vm) = self.vm.as_deref_mut() else {
            return Ok(None);
        };
        dll::set_running(self.app, vm);
        vm.call_by_name(&mut *self.app, name, &mut arguments.to_vec())
            .map_err(|error| script_error(&error))
    }
}
