// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! An uninstaller from its start to its end.
//!
//! A program cannot delete itself. So the first process copies itself to a temporary directory, and the copy does the
//! work. The first process stays until then, as Windows refreshes its list of apps when it ends.

use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    rc::Rc,
    time::{Duration, Instant},
};

use pascal_script::vm::Vm;
use setup_format::model::{CustomMessage, Setup};
use setup_win::{
    Code,
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files,
    messages::{self, Window},
    phases::{HiddenWindow, end_first},
    spawn,
    system::{self, Architecture},
    temp,
};

use crate::{
    Error, Result,
    app::{App, Cx, Installed, yes_no},
    command_line::{Mode, UninstallParameters},
    forms::{Screen, SharedForms},
    install::CODE_VERSION,
    path,
    setup::command_tail,
    system::System,
    undo::Uninstaller,
    uninstall_log::{Kind, LoadError, LogFlags, UninstallLog, read_flags},
    uninstall_messages,
};

const SHARE_NOTHING: u32 = 0;
const SHARE_READ: u32 = 1;

/// How far an uninstaller is, as scripts know it.
#[derive(Clone, Copy)]
enum Step {
    MutexCheck,
    Uninstall,
    PostUninstall,
    Done,
}

/// Runs an uninstaller, and returns its exit code. Its windows are shown on `screen`.
pub fn run(parameters: UninstallParameters, screen: Box<dyn Screen>) -> i32 {
    const FAILED: i32 = 1;
    let mode = parameters.mode();
    let system = match System::detect() {
        Ok(system) => system,
        Err(error) => {
            crate::setup::show_early_error("Uninstall", error.text());
            return FAILED;
        }
    };
    let mut app = App::new(system, SharedForms::new(Some(screen)));
    app.is_uninstaller = true;
    app.mode = mode;
    app.suppresses_message_boxes = parameters.suppresses_message_boxes();
    app.exit_code = FAILED;
    let exe = match &parameters.second_phase {
        Some(exe) => exe.clone(),
        None => app.self_exe.clone(),
    };
    app.uninstall_exe.clone_from(&exe);
    app.uninstaller_parameters
        .clone_from(&parameters.for_scripts);
    let result = Process {
        data_file: path::change_extension(&exe, ".dat"),
        message_file: path::change_extension(&exe, ".msg"),
        exe,
        parameters,
    }
    .run(&mut app);
    if let Err(error) = result {
        app.show_final_error(&error);
    }
    app.exit_code
}

struct Process {
    exe: String,
    data_file: String,
    message_file: String,
    parameters: UninstallParameters,
}

impl Process {
    fn run(self, app: &mut App) -> Result<()> {
        app.setup = Rc::new(self.read_messages(app)?);
        app.set_language(0);
        if !files::file_exists(&self.data_file) {
            let text = app.messages.format("UninstallNotFound", &[&self.data_file]);
            return Err(app.abort_with(&text));
        }
        if self.parameters.second_phase.is_some() {
            return self.run_second_phase(app);
        }
        if self.parameters.initial_window.is_none() && !app.system.is_admin {
            let mut file = self.open_data(app, SHARE_NOTHING, false)?;
            let flags = read_flags(&mut file).map_err(|error| self.load_error(app, &error))?;
            drop(file);
            if flags.intersects(LogFlags::ADMIN_INSTALLED | LogFlags::POWER_USER_INSTALLED) {
                let window = HiddenWindow::create();
                let tail = command_tail();
                let parameters = format!("/INITPROCWND=${:X} {tail}", window.number());
                app.exit_code = spawn::respawn(true, &self.exe, &parameters, None)
                    .map_err(|error| app.spawn_error(error))?
                    as i32;
                return Ok(());
            }
        }
        spawn::unblock();
        self.run_first_phase(app)
    }

    /// Reads the texts at the end of the program, or in the file next to a signed one.
    fn read_messages(&self, app: &App) -> Result<Setup> {
        let failed = |error: std::io::Error| app.io_error("ReadFile", &error);
        let mut program = File::options()
            .read(true)
            .share_mode(SHARE_READ)
            .open(&self.exe)
            .map_err(failed)?;
        uninstall_messages::read(&mut program)
            .or_else(|_| uninstall_messages::decode(&fs::read(&self.message_file)?))
            .map_err(failed)
    }

    fn open_data(&self, app: &App, share: u32, writes: bool) -> Result<File> {
        File::options()
            .read(true)
            .write(writes)
            .share_mode(share)
            .open(&self.data_file)
            .map_err(|error| {
                let text = app
                    .messages
                    .format("UninstallOpenError", &[&self.data_file]);
                app.last_error(&text, Code(error.raw_os_error().unwrap_or_default() as u32))
            })
    }

    fn load_error(&self, app: &App, error: &LoadError) -> Error {
        let name = match error {
            LoadError::Corrupt => "UninstallDataCorrupted",
            LoadError::Unsupported => "UninstallUnsupportedVer",
            LoadError::Io(error) => return app.io_error("ReadFile", error),
        };
        app.messages.error(name, &[&self.data_file])
    }

    fn run_first_phase(&self, app: &mut App) -> Result<()> {
        let error = |name: &str, code| app.last_error(app.messages.get(name), code);
        let dir = temp::create_directory("-uninstall.tmp", app.system.is_admin)
            .map_err(|code| error("LdrCannotCreateTemp", code))?
            .path;
        let copy = path::combine(&dir, "_unins.tmp");
        let result = files::copy(&self.exe, &copy, false)
            .map_err(|code| error("LdrCannotCreateTemp", code))
            .and_then(|()| {
                // The copy must not be read-only.
                let _ = files::set_attributes(&copy, files::Attributes(0x80));
                let window = HiddenWindow::create();
                let command_line = format!(
                    "\"{copy}\" /SECONDPHASE=\"{}\" /FIRSTPHASEWND=${:X} {}",
                    self.exe,
                    window.number(),
                    command_tail()
                );
                window
                    .run_second(&command_line)
                    .map_err(|code| error("LdrCannotExecTemp", code))
            });
        match result {
            // The next uninstaller deletes the directory.
            Ok(true) => {
                app.exit_code = 0;
                Ok(())
            }
            // The copy ended before it deleted anything, for example when the user did not confirm.
            result => {
                temp::delete_with_retries(&copy);
                let _ = files::remove_dir(&dir);
                result.map(|_| ())
            }
        }
    }

    fn run_second_phase(self, app: &mut App) -> Result<()> {
        app.open_log(&self.parameters.log, "Uninstall")?;
        let _ = std::env::set_current_dir(&app.system.system32);
        app.log_version();
        app.log(format!("Original Uninstall EXE: {}", self.exe));
        app.log(format!("Uninstall DAT: {}", self.data_file));
        let own = app.self_exe.clone();
        app.log(format!("Current Uninstall EXE: {own}"));
        app.log(format!("Uninstall command line: {}", command_tail()));
        app.log_system();

        let mut file = self.open_data(app, SHARE_NOTHING, false)?;
        let mut log =
            UninstallLog::load(&mut file).map_err(|error| self.load_error(app, &error))?;
        app.app_name.clone_from(&log.app_name);
        app.uninstaller_title = app
            .messages
            .format("UninstallAppFullTitle", &[&log.app_name]);
        let problem = if !app.system.machine.supports(Architecture::X86) {
            "WindowsVersionNotSupported"
        } else if log.flags.contains(LogFlags::WIN64) && !app.system.is_64bit() {
            "UninstallOnlyOnWin64"
        } else if log.flags.contains(LogFlags::ADMIN_INSTALLED) && !app.system.is_admin {
            "OnlyAdminCanUninstall"
        } else {
            ""
        };
        if !problem.is_empty() {
            let text = app.messages.get(problem).to_owned();
            return Err(app.abort_with(&text));
        }
        // While the file is open for writing, no second uninstaller of the app can run.
        drop(file);
        let file = self.open_data(app, SHARE_NOTHING, true)?;

        let Some(record) = log.latest(Kind::CompiledCode, CODE_VERSION) else {
            return Err(app.internal_error(
                "Cannot find utCompiledCode record for this version of the uninstaller",
            ));
        };
        let data = record.texts_wide(7);
        app.set_admin_install_mode(log.flags.contains(LogFlags::ADMIN_INSTALL_MODE));
        if log.is_64bit && !app.system.is_64bit() {
            return Err(app.internal_error(
                "Install was done in 64-bit mode but not running 64-bit Windows now",
            ));
        }
        app.is_64bit_install_mode = log.is_64bit;
        let parameters = &self.parameters;
        let guards = parameters.redirection_guard
            || log.flags.contains(LogFlags::REDIRECTION_GUARD) && !parameters.no_redirection_guard;
        app.enable_redirection_guard(guards);
        clean_up(app);
        app.create_temp_dir()?;

        let mut vm = None;
        let restarts = load_script(app, &log.app_id, &data)
            .map(|script| vm = script)
            .and_then(|()| self.uninstall(app, &mut vm, &mut log, file));
        drop(vm);
        app.close_script();
        app.remove_temp_dir();
        if restarts? {
            app.log("Restarting Windows.");
            if system::restart().is_err() {
                let text = app.messages.get("ErrorRestartingComputer").to_owned();
                app.message_box(&text, "", BoxKind::Error, Buttons::OK, Some(Answer::OK));
            }
        }
        Ok(())
    }

    /// Asks, and removes the app. Returns whether to restart Windows.
    fn uninstall(
        self,
        app: &mut App,
        vm: &mut Option<Vm>,
        log: &mut UninstallLog,
        file: File,
    ) -> Result<bool> {
        let mut cx = Cx {
            app,
            vm: vm.as_mut(),
        };
        let result = self.ask_and_undo(&mut cx, log, file);
        if let Err(error) = &result {
            cx.show_final_error(error);
        }
        cx.free_uninstall_form();
        if let Err(error) = cx.run_event("DeinitializeUninstall", &[]) {
            cx.log("DeinitializeUninstall raised an exception.");
            cx.show_error(&error);
        }
        // The error was shown already.
        result.map_err(|_| Error::Abort)
    }

    fn ask_and_undo(self, cx: &mut Cx<'_>, log: &mut UninstallLog, file: File) -> Result<bool> {
        let starts = cx
            .run_boolean_event("InitializeUninstall", &[], false, true)
            .inspect_err(|_| {
                cx.app
                    .log("InitializeUninstall raised an exception (fatal).");
            })?;
        if !starts {
            cx.log("InitializeUninstall returned False; aborting.");
            return Err(Error::Abort);
        }
        let name = log.app_name.clone();
        let message = |cx: &mut Cx<'_>, text: &str, kind, buttons: Buttons, default| {
            let text = cx.messages.format(text, &[&name]);
            cx.message_box(&text, "", kind, buttons, Some(default))
        };
        if cx.mode == Mode::Normal {
            let buttons = Buttons::YES_NO.with_default(2);
            let kind = BoxKind::Confirmation;
            if message(cx, "ConfirmUninstall", kind, buttons, Answer::YES) != Answer::YES {
                return Err(Error::Abort);
            }
        }
        cx.set_uninstall_step(Step::MutexCheck, true)?;
        while log.app_is_running() {
            let (kind, buttons) = (BoxKind::Error, Buttons::OK_CANCEL);
            let text = "UninstallAppRunningError";
            if message(cx, text, kind, buttons, Answer::CANCEL) != Answer::OK {
                return Err(Error::Abort);
            }
        }

        let ui = cx.ui.clone();
        cx.create_uninstall_form(&name);
        cx.create_wizard_objects()?;
        cx.run_event("InitializeUninstallProgressForm", &[])
            .inspect_err(|_| {
                cx.app
                    .log("InitializeUninstallProgressForm raised an exception (fatal).");
            })?;
        if cx.mode != Mode::VerySilent {
            cx.show_uninstall_form()?;
        }
        cx.set_uninstall_step(Step::Uninstall, true)?;

        let start = Instant::now();
        let no_restart = self.parameters.no_restart;
        let mut state = State {
            process: self,
            file: Some(file),
            shared: None,
            last_update: None,
        };
        let (removed_all, needs_restart) = log.undo(cx.app, Some(&mut state));
        cx.log(format!("Removed all? {}", yes_no(removed_all)));
        let mut needs_restart = needs_restart || log.flags.contains(LogFlags::ALWAYS_RESTART);
        if cx.has_event("UninstallNeedRestart") {
            if needs_restart {
                cx.log("Not calling UninstallNeedRestart because a restart has already been deemed necessary.");
            } else {
                match cx.run_boolean_event("UninstallNeedRestart", &[], true, false) {
                    Ok(true) => {
                        needs_restart = true;
                        cx.log("Will restart because UninstallNeedRestart returned True.");
                    }
                    Ok(false) => {}
                    Err(error) => {
                        cx.log("UninstallNeedRestart raised an exception.");
                        cx.show_error(&error);
                    }
                }
            }
        }
        cx.log(format!(
            "Need to restart Windows? {}",
            yes_no(needs_restart)
        ));
        if cx.mode != Mode::VerySilent {
            // The window would only flash otherwise.
            while start.elapsed() < Duration::from_secs(1) {
                ui.process();
                messages::sleep(10);
            }
        }
        cx.free_uninstall_form();
        cx.set_uninstall_step(Step::PostUninstall, false)?;

        let mut restarts = false;
        if !needs_restart {
            if cx.mode == Mode::Normal {
                let text = match removed_all {
                    true => "UninstalledAll",
                    false => "UninstalledMost",
                };
                let buttons = Buttons(Buttons::OK.0 | Buttons::SET_FOREGROUND);
                message(cx, text, BoxKind::Information, buttons, Answer::OK);
            }
        } else {
            let buttons = Buttons(Buttons::YES_NO.0 | Buttons::SET_FOREGROUND);
            let (text, kind) = ("UninstalledAndNeedsRestart", BoxKind::Confirmation);
            restarts = !no_restart
                && (cx.mode == Mode::VerySilent
                    || message(cx, text, kind, buttons, Answer::YES) == Answer::YES);
            if !restarts {
                cx.log("Will not restart Windows automatically.");
            }
        }
        cx.set_uninstall_step(Step::Done, false)?;
        Ok(restarts)
    }
}

impl Cx<'_> {
    fn set_uninstall_step(&mut self, step: Step, is_fatal: bool) -> Result<()> {
        let Err(error) = self.run_event("CurUninstallStepChanged", &[(step as i32).into()]) else {
            return Ok(());
        };
        if is_fatal {
            self.log("CurUninstallStepChanged raised an exception (fatal).");
            return Err(error);
        }
        self.log("CurUninstallStepChanged raised an exception.");
        self.show_error(&error);
        Ok(())
    }
}

/// Reads the script and what belongs to it from the log.
fn load_script(app: &mut App, app_id: &str, data: &[Vec<u16>]) -> Result<Option<Vm>> {
    let text = |index: usize| {
        data.get(index)
            .map(|text| String::from_utf16_lossy(text))
            .unwrap_or_default()
    };
    let corrupt = |app: &App| app.internal_error("Custom message data corrupted");
    let bytes: Vec<u8> = data
        .first()
        .into_iter()
        .flatten()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let Some((length, code)) = bytes.split_first_chunk::<4>() else {
        return Ok(None);
    };
    let code = code
        .get(..u32::from_le_bytes(*length) as usize)
        .ok_or_else(|| corrupt(app))?;
    app.installed = Installed {
        app: text(2),
        group: text(3),
        group_name: text(4),
        language: text(5),
    };
    let custom = data.get(6).map(Vec::as_slice).unwrap_or_default();
    let custom_messages = read_custom_messages(custom).ok_or_else(|| corrupt(app))?;
    let setup = Rc::make_mut(&mut app.setup);
    setup.custom_messages = custom_messages;
    app_id.clone_into(&mut setup.header.app_id);
    app.load_script(code).map(Some)
}

fn read_custom_messages(mut data: &[u16]) -> Option<Vec<CustomMessage>> {
    let number = |data: &mut &[u16]| {
        let (number, rest) = data.split_first_chunk::<2>()?;
        *data = rest;
        Some(u32::from(number[0]) | u32::from(number[1]) << 16)
    };
    let text = |data: &mut &[u16]| {
        let length = number(data)? as usize;
        let (text, rest) = data.split_at_checked(length)?;
        *data = rest;
        Some(String::from_utf16_lossy(text))
    };
    let (count, rest) = data.split_first_chunk::<2>()?;
    data = rest;
    (0..u32::from(count[0]) | u32::from(count[1]) << 16)
        .map(|_| {
            Some(CustomMessage {
                name: text(&mut data)?,
                value: text(&mut data)?,
                language: None,
            })
        })
        .collect()
}

/// What the uninstaller remembers while it undoes the log.
struct State {
    process: Process,
    /// The log, which stays open so that no other uninstaller runs.
    file: Option<File>,
    /// The answer that is for all shared files.
    shared: Option<bool>,
    last_update: Option<Instant>,
}

impl Uninstaller for State {
    fn remove_shared_file(&mut self, app: &mut App, path: &str) -> bool {
        if app.mode != Mode::Normal {
            return true;
        }
        if let Some(answer) = self.shared {
            return answer;
        }
        let shown = path::to_normal(path);
        let (removes, all) = app.ask_for_shared_file(&shown);
        if all {
            self.shared = Some(removes);
        }
        app.log(format!(
            "Remove shared file {path}? User chose {}{}",
            yes_no(removes),
            if all { " to All" } else { "" }
        ));
        removes
    }

    fn progress(&mut self, app: &mut App, total: usize, left: usize) {
        const INTERVAL: Duration = Duration::from_millis(30);
        let is_due = self
            .last_update
            .is_none_or(|last| last.elapsed() >= INTERVAL);
        if is_due || left == total || left == 0 {
            self.last_update = Some(Instant::now());
            let (done, all) = ((total - left) as u32, total as u32);
            app.ui.change().set_progress(done, all);
        }
        app.ui.process();
    }

    fn delete_own_files(&mut self, app: &mut App) {
        app.log("Deleting Uninstall data files.");
        let process = &self.process;
        let parameters = &process.parameters;
        let deletes = !parameters.keep_files;
        if let Some(file) = self.file.take()
            && deletes
        {
            // Nobody else may use the log from now on, even if it cannot be deleted.
            let _ = file.set_len(0);
        }
        if deletes {
            let _ = files::delete(&process.data_file);
            let _ = files::delete(&process.message_file);
        }
        create_done_file(app);
        if parameters.first_phase_window != 0 {
            let first = Window(parameters.first_phase_window);
            end_first(first, parameters.initial_window.map_or(first, Window));
            // Then the first try to delete the program is more likely to work.
            std::thread::sleep(Duration::from_millis(500));
        }
        app.exit_code = 0;
        if deletes {
            temp::delete_with_retries(&process.exe);
        }
    }
}

/// Tells the next uninstaller that it can delete the directory of this program.
fn create_done_file(app: &mut App) {
    let own = app.self_exe.clone();
    if !path::name(&own).eq_ignore_ascii_case("_unins.tmp") {
        app.log(
            "Current Uninstall EXE is not named \"_unins.tmp\"; not creating \"_unins-done.tmp\".",
        );
        return;
    }
    app.log("Creating \"_unins-done.tmp\" file.");
    let file = File::options()
        .write(true)
        .create_new(true)
        .share_mode(SHARE_READ)
        .open(path::combine(path::dir(&own), "_unins-done.tmp"));
    match file {
        // The file stays open until this process ends, so that others see whether it still runs.
        Ok(file) => std::mem::forget(file),
        Err(error) => {
            let code = Code(error.raw_os_error().unwrap_or_default() as u32);
            app.log_error("Failed to create \"_unins-done.tmp\".", code);
        }
    }
}

/// Deletes what other uninstallers left in the directory for temporary files.
fn clean_up(app: &mut App) {
    const LIMIT: Duration = Duration::from_secs(3);
    app.log("Cleaning up any residual temporary files from previous Uninstall runs.");
    let parent = temp::directory();
    let start = Instant::now();
    let (mut found, mut checked, mut deleted) = (0, 0, 0);
    let mut is_late = false;
    for entry in files::find(&format!("{parent}is-*-uninstall.tmp")) {
        let name = entry.name.to_ascii_lowercase();
        let is_ours = name
            .strip_prefix("is-")
            .and_then(|name| name.strip_suffix("-uninstall.tmp"))
            .is_some_and(|name| {
                (10..=20).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric())
            });
        let attributes = entry.attributes;
        if !is_ours || !attributes.is_directory() || attributes.is_reparse_point() {
            continue;
        }
        found += 1;
        if is_late {
            continue;
        }
        if checked >= 10 && start.elapsed() > LIMIT {
            is_late = true;
            app.log("Stopping cleanup because it's taking too long (>3s).");
            continue;
        }
        checked += 1;
        deleted += u32::from(delete_finished(app, &format!("{parent}{}", entry.name)));
    }
    app.log(format!(
        "Cleanup finished ({found} directories found, {checked} directories checked, {deleted} files deleted)."
    ));
}

/// Deletes the directory of an uninstaller that has ended. Returns whether its program was deleted.
fn delete_finished(app: &mut App, dir: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    const DELETE: u32 = 0x1_0000;
    const READ_ATTRIBUTES: u32 = 0x80;
    const OPEN_REPARSE_POINT: u32 = 0x20_0000;
    const BACKUP_SEMANTICS: u32 = 0x200_0000;
    const RECENT: Duration = Duration::from_secs(5 * 60);

    let program = path::combine(dir, "_unins.tmp");
    if path::same(&program, &app.self_exe) {
        return false;
    }
    // While the directory is open like this, nobody can replace it with a link, and no other process gets here.
    let Ok(directory) = File::options()
        .access_mode(DELETE | READ_ATTRIBUTES)
        .share_mode(SHARE_READ)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
        .open(dir)
    else {
        return false;
    };
    let Ok(metadata) = directory.metadata() else {
        return false;
    };
    let attributes = files::Attributes(metadata.file_attributes());
    if !attributes.is_directory() || attributes.is_reparse_point() {
        return false;
    }
    let mut is_deleted = false;
    // This fails while the uninstaller still runs.
    if let Ok(done) = File::options()
        .access_mode(DELETE)
        .share_mode(SHARE_READ)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path::combine(dir, "_unins-done.tmp"))
        && files::delete(&program).is_ok()
    {
        is_deleted = true;
        app.log(format!("Deleted file: {program}"));
        if let Err(code) = files::delete_opened(&done) {
            app.log_error("Failed to delete \"_unins-done.tmp\".", code);
        }
    }
    let is_recent = metadata.modified().is_ok_and(|time| {
        time.elapsed()
            .map_or_else(|error| error.duration(), |age| age)
            < RECENT
    });
    if (is_deleted || !is_recent)
        && let Err(code) = files::delete_opened(&directory)
        && is_deleted
    {
        app.log_error("Failed to remove directory.", code);
    }
    is_deleted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_custom_messages() {
        let mut data = vec![1, 0, 2, 0];
        data.extend("Hi".encode_utf16());
        data.extend([5, 0]);
        data.extend("Hello".encode_utf16());
        let messages = read_custom_messages(&data).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!((&*messages[0].name, &*messages[0].value), ("Hi", "Hello"));
        assert!(read_custom_messages(&data[..6]).is_none());
    }
}
