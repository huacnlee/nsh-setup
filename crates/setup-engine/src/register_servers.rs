// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Registers DLLs after a restart, for an installation that could not replace them before.

use std::{fs, rc::Rc};

use setup_win::{
    dialogs::{Answer, Buttons, Kind},
    files,
    process::OwnedMutex,
};

use crate::{app::App, forms::SharedForms, path, system::System, uninstall_messages};

/// Does all registrations in the list next to this program, and deletes the program. `created_as_admin` is whether
/// an administrator installed the app.
pub fn run(created_as_admin: bool, ui: SharedForms) -> i32 {
    let system = match System::detect() {
        Ok(system) => system,
        Err(error) => {
            crate::setup::show_early_error("Setup", error.text());
            return 1;
        }
    };
    let mut app = App::new(system, ui);
    // Windows may start several of these programs at once.
    let _mutex = OwnedMutex::acquire("Inno-Setup-RegSvr-Mutex");
    let list = path::change_extension(&app.self_exe, ".lst");
    let messages = path::change_extension(&app.self_exe, ".msg");
    if let Ok(text) = fs::read_to_string(&list) {
        if let Ok(setup) = fs::read(&messages).and_then(|data| uninstall_messages::decode(&data)) {
            app.setup = Rc::new(setup);
            app.set_language(0);
        }
        for line in text.lines() {
            register(&mut app, line, created_as_admin);
        }
    }
    let _ = files::delete(&list);
    let _ = files::delete(&messages);
    delete_self(&mut app);
    0
}

fn register(app: &mut App, line: &str, created_as_admin: bool) {
    let mut characters = line.chars();
    let start = [(); 4].map(|()| characters.next().unwrap_or_default());
    let ['[', kind, quiet, ']'] = start else {
        return;
    };
    let file = characters.as_str();
    let result = match kind {
        's' | 'S' => app.register_server(false, kind == 'S', file),
        't' | 'T' => app.register_type_library(false, kind == 'T', file),
        _ => return,
    };
    // Without the rights of the administrator who installed the app, errors are expected.
    let is_quiet = quiet == 'q' || created_as_admin && !app.system.is_admin;
    if let Err(error) = result
        && !is_quiet
    {
        let error = app
            .messages
            .format("ErrorRegisterServer", &[&error.sentence()]);
        let text = format!("{}\r\n\r\n{error}", path::to_normal(file));
        app.message_box(&text, "", Kind::Error, Buttons::OK, Some(Answer::OK));
    }
}

/// Lets Windows delete this program at its next start.
fn delete_self(app: &mut App) {
    let own = app.self_exe.clone();
    let dir = path::dir_with_slash(&own).to_owned();
    for found in files::find(&format!("{dir}isRS-???.tmp")) {
        if !found.attributes.is_directory() {
            let file = format!("{dir}{}", found.name);
            app.strip_read_only(&file, found.attributes);
            let _ = files::delete(&file);
        }
    }
    // Without administrator rights the file stays, so the next one should have the same name.
    let renamed = (0..1000)
        .map(|number| format!("{dir}isRS-{number:03}.tmp"))
        .filter(|name| !files::dir_exists(name))
        .take(10)
        .find(|name| files::replace(&own, name).is_ok());
    let _ = files::replace_on_restart(renamed.as_deref().unwrap_or(&own), None);
}
