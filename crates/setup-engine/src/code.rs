// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Calling functions of the script.

use std::rc::Rc;

use pascal_script::vm::{self, Host, ProcRef, Value};

use crate::{
    Error, Result,
    app::{App, Cx},
};

impl From<Error> for vm::Error {
    fn from(error: Error) -> Self {
        Self::exception(error.text().to_owned()).with_payload(Rc::new(error))
    }
}

impl Host for App {}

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
        let Some(vm) = self.vm.as_deref_mut() else {
            return Ok(());
        };
        for proc in vm.program().event_procs(name) {
            let result = vm
                .call(&mut *self.app, ProcRef::Script(proc), arguments)
                .map_err(|error| script_error(&error))?;
            if each(result) {
                break;
            }
        }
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
        vm.call_by_name(&mut *self.app, name, &mut arguments.to_vec())
            .map_err(|error| script_error(&error))
    }
}
