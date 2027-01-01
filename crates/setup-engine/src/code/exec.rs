// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions that run programs.

use std::rc::Rc;

use pascal_script::vm::{self, ProcRef, Value};
use setup_win::{
    Code,
    process::{Command, Output, Wait},
    spawn::Client,
};

use super::call::{Answer, Call, Function, answer, texts};
use crate::{
    app::{App, Cx},
    path,
    wizard::Step,
};

const ACCESS_DENIED: Code = Code(5);

impl App {
    /// Whether a file is the installer, which scripts may not touch before the installation starts.
    pub(super) fn is_running_exe(&self, file: &str) -> bool {
        (self.is_uninstaller || self.wizard.step < Step::Install)
            && path::same(
                &path::expand_or_empty(&path::to_normal(file)),
                &self.original_exe,
            )
    }
}

/// Writes the lines into the log, or keeps them when the script wants them.
struct Lines<'c, 'a> {
    cx: &'c mut Cx<'a>,
    keeps: bool,
    output: Vec<String>,
    errors: Vec<String>,
    failed: bool,
}

impl Output for Lines<'_, '_> {
    fn line(&mut self, text: &str, error: bool, _: bool) {
        self.failed |= error;
        if self.keeps && !error {
            self.output.push(text.to_owned());
        } else {
            self.cx.log(text);
        }
    }

    fn error_line(&mut self, text: &str, _: bool) {
        self.errors.push(text.to_owned());
    }

    fn separate(&self) -> bool {
        self.keeps
    }
}

/// Gives the lines to a function of the script.
struct Event<'c, 'a> {
    cx: &'c mut Cx<'a>,
    proc: ProcRef,
    result: Result<(), vm::Error>,
}

impl Output for Event<'_, '_> {
    fn line(&mut self, text: &str, error: bool, first: bool) {
        if let (Ok(()), Some(vm)) = (&self.result, self.cx.vm.as_deref_mut()) {
            let mut arguments = [text.into(), error.into(), first.into()];
            self.result = vm
                .call(&mut *self.cx.app, self.proc, &mut arguments)
                .map(drop);
        }
    }
}

fn wait(number: i32) -> Wait {
    match number {
        1 => Wait::UntilTerminated,
        2 => Wait::UntilIdle,
        _ => Wait::No,
    }
}

/// Sets the code at `index`, and returns whether there was no error.
fn finish(call: &mut Call<'_>, index: usize, result: Result<u32, Code>) -> Answer {
    let code = match result {
        Ok(code) => code,
        Err(code) => code.0,
    };
    call.set(index, code as i32);
    answer(result.is_ok())
}

/// The process that runs programs as the original user, if that is not this one and the script wants that user.
fn original_user(call: &Call<'_>, is_wanted: bool) -> Option<Rc<Client>> {
    call.original_user.clone().filter(|_| is_wanted)
}

fn exec(call: &mut Call<'_>, kind: Kind) -> Answer {
    let filename = call.text(0);
    let command = Command {
        filename: &filename,
        parameters: &call.text(1),
        directory: &call.text(2),
        show: call.int(3),
        wait: wait(call.int(4)),
        hide_console: matches!(kind, Kind::Log | Kind::Capture),
        native_files: call.system.is_64bit()
            && call.name.to_ascii_lowercase().ends_with("withnativesysdir"),
    };
    if command.hide_console && command.wait != Wait::UntilTerminated {
        let text = format!(
            "Must call \"{}\" function with Wait = ewWaitUntilTerminated",
            call.name
        );
        return Err(call.internal_error(text).into());
    }
    if call.is_running_exe(&filename) {
        return finish(call, 5, Err(ACCESS_DENIED));
    }
    let ui = call.ui.clone();
    let mut idle = || {
        ui.process();
    };
    let on_log = match kind {
        Kind::Log => call.proc(6),
        _ => ProcRef::Nil,
    };
    let is_logging = call.log_file.is_active();
    if let Some(client) = original_user(call, kind == Kind::OriginalUser) {
        let result = client.run(&command, None, &mut idle);
        let result = result.map_err(|error| call.spawn_error(error))?;
        return finish(call, 5, result);
    }
    let result = match (kind, on_log) {
        (Kind::Log, ProcRef::Nil) if !is_logging => command.run(None, &mut idle),
        (Kind::Plain | Kind::OriginalUser, _) => command.run(None, &mut idle),
        (Kind::Log, proc) if proc != ProcRef::Nil => {
            let mut event = Event {
                cx: &mut call.cx,
                proc,
                result: Ok(()),
            };
            let result = command.run(Some(&mut event), &mut idle);
            event.result?;
            result
        }
        (_, _) => {
            let mut lines = Lines {
                cx: &mut call.cx,
                keeps: kind == Kind::Capture,
                output: Vec::new(),
                errors: Vec::new(),
                failed: false,
            };
            let result = command.run(Some(&mut lines), &mut idle);
            let output = Value::record(vec![
                texts(lines.output),
                texts(lines.errors),
                lines.failed.into(),
            ]);
            if kind == Kind::Capture {
                call.set(6, output);
            }
            result
        }
    };
    finish(call, 5, result)
}

/// What becomes of the output.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Kind {
    Plain,
    /// As `Plain`, but as the user who started the installer.
    OriginalUser,
    Log,
    Capture,
}

fn open(call: &mut Call<'_>, as_original_user: bool) -> Answer {
    let filename = call.text(1);
    if call.is_running_exe(&filename) {
        return finish(call, 6, Err(ACCESS_DENIED));
    }
    let command = Command {
        filename: &filename,
        parameters: &call.text(2),
        directory: &call.text(3),
        show: call.int(4),
        wait: wait(call.int(5)),
        hide_console: false,
        native_files: false,
    };
    let ui = call.ui.clone();
    let mut idle = || {
        ui.process();
    };
    let verb = call.text(0);
    let result = match original_user(call, as_original_user) {
        Some(client) => client
            .run(&command, Some(&verb), &mut idle)
            .map_err(|error| call.spawn_error(error))?,
        None => command.open(&verb, &mut idle),
    };
    finish(call, 6, result)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("exec", |c| exec(c, Kind::Plain)),
    ("execwithnativesysdir", |c| exec(c, Kind::Plain)),
    ("execandlogoutput", |c| exec(c, Kind::Log)),
    ("execandlogoutputwithnativesysdir", |c| exec(c, Kind::Log)),
    ("execandcaptureoutput", |c| exec(c, Kind::Capture)),
    ("execandcaptureoutputwithnativesysdir", |c| {
        exec(c, Kind::Capture)
    }),
    ("execasoriginaluser", |c| exec(c, Kind::OriginalUser)),
    ("shellexec", |c| open(c, false)),
    ("shellexecasoriginaluser", |c| open(c, true)),
];
