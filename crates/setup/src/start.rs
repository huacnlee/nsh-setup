// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Decides what this copy of the program is for.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

use setup_engine::{
    command_line::{self, SetupParameters, UninstallParameters},
    forms::{Screen, SharedForms},
    register_servers, setup, uninstall,
};
use setup_format::program::{MODE_OFFSET, Mode};
use setup_win::{
    dialogs::{self, Buttons, Kind},
    messages::Window,
    shell, system,
};

use crate::screen;

const FAILED: i32 = 1;

/// Reads the mode in the header of this program.
fn mode_in_file() -> std::io::Result<Mode> {
    let mut file = File::open(std::env::current_exe()?)?;
    let mut bytes = [0; 4];
    file.seek(SeekFrom::Start(MODE_OFFSET as u64))?;
    file.read_exact(&mut bytes)?;
    Ok(Mode::from_bytes(bytes))
}

fn mode(parameters: &[String]) -> std::io::Result<Mode> {
    let is = |parameter: &String, name: &str| parameter.eq_ignore_ascii_case(name);
    // The program in a signed uninstaller is one from its start. The loader wants it to install.
    let is_from_loader = parameters
        .first()
        .and_then(|first| first.get(..5))
        .is_some_and(|start| start.eq_ignore_ascii_case("/SL5="));
    if is_from_loader {
        return Ok(Mode::Installer);
    }
    for parameter in parameters {
        if is(parameter, "/UNINSTMODE") {
            return Ok(Mode::Uninstaller);
        }
        if is(parameter, "/REGSVRMODE") {
            return Ok(Mode::RegisterServers);
        }
    }
    mode_in_file()
}

fn show_error(caption: &str, text: &str) -> i32 {
    let kind = Kind::CriticalError;
    dialogs::message(Window(0), text, caption, kind, Buttons::OK, false);
    FAILED
}

/// Does the work, and returns the exit code.
pub(crate) fn run() -> i32 {
    // Shortcuts need it. An error shows as soon as one is created.
    let on_thread = |work: fn(Vec<String>, Box<dyn Screen>) -> i32, parameters| {
        screen::run(move |screen| {
            shell::initialize();
            work(parameters, screen)
        })
    };
    let command_line = system::command_line();
    let tail = String::from_utf16_lossy(command_line::tail(&command_line));
    let parameters = command_line::split(&tail);
    match mode(&parameters) {
        Ok(Mode::Installer) => on_thread(
            |parameters, screen| match SetupParameters::parse(&parameters) {
                Ok(parameters) => setup::run(parameters, screen),
                Err(error) => show_error("Setup", error.text()),
            },
            parameters,
        ),
        Ok(Mode::Uninstaller) => on_thread(
            |parameters, screen| uninstall::run(UninstallParameters::parse(&parameters), screen),
            parameters,
        ),
        Ok(Mode::RegisterServers) => {
            shell::initialize();
            let forms = SharedForms::new(None);
            match parameters.first().map(|first| first.to_uppercase()) {
                Some(first) if first == "/REG" => register_servers::run(true, forms),
                Some(first) if first == "/REGU" => register_servers::run(false, forms),
                _ => 0,
            }
        }
        Err(error) => show_error("Setup", &error.to_string()),
    }
}
