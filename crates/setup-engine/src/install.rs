// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Installing an app: everything between the last page of the wizard and the page that says it is done.

use pascal_script::vm::Value;
use setup_format::model::{
    ComponentOptions, Delete, DeleteType, HeaderOptions, Run, RunOptions, RunWait, TaskOptions,
};
use setup_win::{
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files,
    registry::{Root, View},
    system::Time,
};

use crate::{
    Error, IS_64BIT, Result,
    app::{Cx, RETRY_IGNORE_CANCEL},
    files::{Tree, remove},
    path,
    uninstall_log::{DirFlags, Kind, LogFlags, RunFlags, UninstallLog, encode_name, registry_key},
};

mod dirs;
pub(crate) mod file;
mod icons;
mod ini;
mod register;
mod registry;
mod uninstall_info;

pub(crate) use file::excludes;
pub use uninstall_info::{key_base_name, key_name};

/// The version of the compiled script in uninstall logs. Its first half is not a version of the original, whose
/// scripts have another format.
pub const CODE_VERSION: u32 = 0x4e53_0001 | (IS_64BIT as u32) << 31;

/// What was done to the uninstaller of the app.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum UninstallerFile {
    /// Nothing.
    #[default]
    None,
    /// It was created.
    New,
    /// It replaces that of an earlier installation.
    Replaced,
}

/// A file to register at the end.
struct Registration {
    path: String,
    is_64bit: bool,
    is_type_library: bool,
    no_error: bool,
}

/// The user's answer for all files of a kind.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum ForAll {
    #[default]
    Ask,
    Overwrite,
    Keep,
}

/// An installation that is under way.
struct Installation<'c, 'a> {
    cx: &'c mut Cx<'a>,
    log: UninstallLog,
    is_uninstallable: bool,
    registrations: Vec<Registration>,
    /// Where each packed file was installed, so that it is only extracted once.
    installed: Vec<Option<String>>,
    when_exists: ForAll,
    when_newer: ForAll,
    warned_about_fonts: bool,
    uninstaller: UninstallerFile,
    /// The new uninstaller, until it replaces the existing one.
    new_uninstaller: Option<String>,
    /// The path of the uninstall log, once it is known.
    data_file: Option<String>,
    created_data_file: bool,
    created_message_file: bool,
    appends: bool,
}

/// Turns 16-bit units into their texts, for records that hold other data.
fn units(data: &[u8]) -> Vec<u16> {
    data.chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or_default()]))
        .collect()
}

fn text(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl Cx<'_> {
    /// The size of the files to install, and of those that stay.
    fn files_size(&mut self, is_uninstallable: bool) -> Result<(i64, i64)> {
        use setup_format::model::{FileKind, FileOptions};
        let setup = self.setup.clone();
        let (mut all, mut staying) = (0, 0);
        for file in &setup.files {
            if file.kind == FileKind::Uninstaller && !is_uninstallable
                || !self.should_process_file(file)?
            {
                continue;
            }
            let size = match file.location {
                Some(index) => setup.locations[index as usize].original_size as i64,
                None => file.external_size,
            };
            all += size;
            if !file.options.contains(FileOptions::DELETE_AFTER_INSTALL) {
                staying += size;
            }
        }
        Ok((all, staying))
    }

    fn start_progress(&mut self, files_size: i64) {
        let setup = self.setup.clone();
        let mut maximum = 1000 * setup.icons.len() as i64 + files_size;
        maximum += 1000 * i64::from(!setup.ini.is_empty());
        maximum += 1000 * i64::from(!setup.registry.is_empty());
        // Steps that nobody can see would only take time.
        self.progress_shift = 0;
        while maximum >= 1500 {
            maximum >>= 1;
            self.progress_shift += 1;
        }
        self.progress_maximum = maximum as u32;
        self.done = 0;
    }

    /// Installs the app. Returns whether that worked. If not, the changes are undone, and the exit code is set.
    pub fn install(&mut self, changes_environment: bool, changes_associations: bool) -> bool {
        self.log("Starting the installation process.");
        let _ = std::env::set_current_dir(&self.system.system32);
        let mut installation = Installation {
            log: UninstallLog::default(),
            is_uninstallable: false,
            registrations: Vec::new(),
            installed: vec![None; self.setup.locations.len()],
            when_exists: ForAll::default(),
            when_newer: ForAll::default(),
            warned_about_fonts: false,
            uninstaller: UninstallerFile::default(),
            new_uninstaller: None,
            data_file: None,
            created_data_file: false,
            created_message_file: false,
            appends: false,
            cx: self,
        };
        match installation.perform(changes_environment, changes_associations) {
            Ok(()) => {
                self.log("Installation process succeeded.");
                true
            }
            Err(error) => {
                installation.fail(&error);
                false
            }
        }
    }

    fn delete_entry(&mut self, entry: &Delete) -> Result<()> {
        self.before(&entry.conditions);
        let path = self.expand(&entry.name)?;
        let path = self.redirect_default(&path)?;
        let is_dir = entry.delete_type == DeleteType::DirIfEmpty;
        let mut tree = Tree {
            is_dir,
            strip_read_only: true,
            delete_files: !is_dir,
            delete_subdirs: entry.delete_type == DeleteType::FilesAndOrSubdirs,
            break_on_error: false,
            remove: &mut remove,
        };
        tree.delete(&path);
        self.after(&entry.conditions);
        Ok(())
    }

    /// Asks the script whether Windows has to be restarted.
    fn run_need_restart_event(&mut self) {
        if !self.has_event("NeedRestart") {
            return;
        }
        if self.needs_restart {
            self.log(
                "Not calling NeedRestart because a restart has already been deemed necessary.",
            );
            return;
        }
        match self.run_boolean_event("NeedRestart", &[], true, false) {
            Ok(true) => {
                self.needs_restart = true;
                self.log("Will restart because NeedRestart returned True.");
            }
            Ok(false) => {}
            Err(error) => {
                self.log("NeedRestart raised an exception.");
                self.show_error(&error);
            }
        }
    }

    /// Asks a question about a file that something went wrong with.
    fn ignore_file(&mut self, path: &str, text: &str, labels: [&str; 3]) -> Result<bool> {
        let path = path::to_normal(path);
        self.ignore_or_retry(&format!("{path}\r\n\r\n{text}"), labels)
    }
}

impl Installation<'_, '_> {
    /// Undoes everything after an error.
    fn fail(&mut self, error: &Error) {
        let cx = &mut *self.cx;
        match error {
            Error::Abort => {
                cx.log("User canceled the installation process.");
                cx.exit_code = 5;
            }
            Error::Message(text) => {
                cx.log(format!(
                    "Fatal exception during installation process:\r\n{text}"
                ));
                cx.exit_code = 4;
                cx.show_error_text(text);
                let text = cx.messages.get("SetupAborted").to_owned();
                let (ok, buttons) = (Some(Answer::OK), Buttons::OK);
                cx.message_box(&text, "", BoxKind::CriticalError, buttons, ok);
            }
        }
        cx.log("Rolling back changes.");
        let status = cx.messages.get("StatusRollback").to_owned();
        cx.set_status(&status);
        cx.ui.change().show_rollback();
        if let Some(file) = &self.new_uninstaller {
            let _ = files::delete(file);
        }
        if self.uninstaller == UninstallerFile::New {
            let _ = files::delete(&cx.uninstall_exe);
        }
        if let Some(file) = &self.data_file {
            if self.created_data_file {
                let _ = files::delete(file);
            }
            if self.created_message_file {
                let _ = files::delete(&path::change_extension(file, ".msg"));
            }
        }
        self.log.undo(cx.app, None);
        cx.ui.end_rollback();
    }

    fn record_start(&mut self) -> Result<()> {
        let time: Vec<u16> = Time::now().parts().to_vec();
        let app = match self.has_app_dir() {
            true => self.cx.expand("{app}")?,
            false => String::new(),
        };
        self.log
            .records
            .push(crate::uninstall_log::Record::from_wide(
                Kind::StartInstall,
                0,
                &[
                    text(&setup_win::system::computer_name()),
                    text(&setup_win::system::user_name()),
                    text(&app),
                    time,
                ],
            ));
        Ok(())
    }

    fn has_app_dir(&self) -> bool {
        let options = self.cx.setup.header.options;
        options.contains(HeaderOptions::CREATE_APP_DIR)
    }

    /// Keeps the script for the uninstaller. An empty one replaces that of an earlier installation.
    fn record_code(&mut self) -> Result<()> {
        let app = match self.has_app_dir() {
            true => self.cx.expand("{app}")?,
            false => String::new(),
        };
        let group = self.cx.expand("{group}").unwrap_or_default();
        let setup = self.cx.setup.clone();
        let code = &setup.header.compiled_code;
        let (mut program, mut messages) = (Vec::new(), Vec::new());
        if !code.is_empty() {
            program = (code.len() as u32).to_le_bytes().to_vec();
            program.extend(code);
            let own: Vec<_> = setup
                .custom_messages
                .iter()
                .filter(|message| {
                    message
                        .language
                        .is_none_or(|language| language as usize == self.cx.language)
                })
                .collect();
            let mut push = |text: &str| {
                let text: Vec<u16> = text.encode_utf16().collect();
                messages.extend(units(&(text.len() as u32).to_le_bytes()));
                messages.extend(text);
            };
            for message in &own {
                push(&message.name);
                push(&message.value);
            }
            let mut counted = units(&(own.len() as u32).to_le_bytes());
            counted.append(&mut messages);
            messages = counted;
        }
        self.log
            .records
            .push(crate::uninstall_log::Record::from_wide(
                Kind::CompiledCode,
                CODE_VERSION,
                &[
                    units(&program),
                    Vec::new(),
                    text(&app),
                    text(&group),
                    text(&self.cx.choice.group),
                    text(self.cx.language_name()),
                    messages,
                ],
            ));
        Ok(())
    }

    fn record_uninstall_delete(&mut self, entry: &Delete) -> Result<()> {
        self.cx.before(&entry.conditions);
        let path = self.cx.expand(&entry.name)?;
        let path = self.cx.redirect_default(&path)?;
        let flags = DirFlags::EXTRA
            | DirFlags::own_bitness()
            | match entry.delete_type {
                DeleteType::Files => DirFlags::DELETE_FILES,
                DeleteType::FilesAndOrSubdirs => {
                    DirFlags::DELETE_FILES | DirFlags::DELETE_SUBDIRS_ALSO
                }
                DeleteType::DirIfEmpty => DirFlags::IS_DIR,
            };
        self.log.add(Kind::DeleteDirOrFiles, flags.bits(), &[&path]);
        self.cx.after(&entry.conditions);
        Ok(())
    }

    fn record_uninstall_run(&mut self, entry: &Run) -> Result<()> {
        self.cx.before(&entry.conditions);
        let mut flags = match entry.wait {
            RunWait::UntilTerminated => RunFlags::empty(),
            RunWait::NoWait => RunFlags::NO_WAIT,
            RunWait::UntilIdle => RunFlags::WAIT_UNTIL_IDLE,
        };
        if entry.options.contains(RunOptions::SHELL_EXEC) {
            flags |= RunFlags::SHELL_EXEC | RunFlags::SHELL_EXEC_RESPECT_WAIT_FLAGS;
        } else if self.cx.is_64bit(entry.bitness)? {
            flags |= RunFlags::IS_64BIT;
        }
        flags |= match entry.show_cmd {
            0 => RunFlags::RUN_HIDDEN,
            3 => RunFlags::RUN_MAXIMIZED,
            7 => RunFlags::RUN_MINIMIZED,
            _ => RunFlags::empty(),
        };
        for (option, flag) in [
            (
                RunOptions::SKIP_IF_DOESNT_EXIST,
                RunFlags::SKIP_IF_DOESNT_EXIST,
            ),
            (
                RunOptions::DONT_LOG_PARAMETERS,
                RunFlags::DONT_LOG_PARAMETERS,
            ),
            (RunOptions::LOG_OUTPUT, RunFlags::LOG_OUTPUT),
        ] {
            flags.set(flag, entry.options.contains(option));
        }
        let texts = [
            self.cx.expand(&entry.filename)?,
            self.cx.expand(&entry.parameters)?,
            self.cx.expand(&entry.working_dir)?,
            self.cx.expand(&entry.run_once_id)?,
            self.cx.expand(&entry.verb)?,
        ];
        self.log.add(
            Kind::Run,
            flags.bits(),
            &texts.each_ref().map(String::as_str),
        );
        self.cx.after(&entry.conditions);
        Ok(())
    }

    fn add_registry_record(&mut self, kind: Kind, view: View, root: Root, texts: &[&str]) {
        self.log
            .add(kind, registry_key(root.0, view.is_64bit()), texts);
    }

    fn restarts_for_choice(&self) -> Result<bool> {
        let setup = &self.cx.setup;
        for component in &setup.components {
            if component.options.contains(ComponentOptions::RESTART)
                && self
                    .cx
                    .is_selected(&component.name, "", &component.languages)?
            {
                return Ok(true);
            }
        }
        for task in &setup.tasks {
            if task.options.contains(TaskOptions::RESTART)
                && self.cx.is_selected("", &task.name, &task.languages)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn set_status(&mut self, message: &str) {
        let text = self.cx.messages.get(message).to_owned();
        self.cx.set_status(&text);
    }

    fn perform(&mut self, changes_environment: bool, changes_associations: bool) -> Result<()> {
        let setup = self.cx.setup.clone();
        let header = &setup.header;
        self.is_uninstallable = self.cx.evaluate_directive(&header.uninstallable)?;
        let (files_size, staying_size) = self.cx.files_size(self.is_uninstallable)?;
        self.cx.start_progress(files_size);

        let app_id = self.cx.expand(&header.app_id)?;
        if app_id.is_empty() {
            return Err(self
                .cx
                .internal_error("Failed to get a non empty installation \"AppId\""));
        }
        if encode_name(&app_id).len() + 1 > 128 {
            return Err(self
                .cx
                .internal_error("\"AppId\" cannot exceed 128 bytes (encoded)"));
        }
        self.log.is_64bit = self.cx.is_64bit_install_mode;
        self.log.app_name = self.cx.app_name.clone();
        self.log.app_id = app_id;
        self.log.flags = match self.cx.system.is_64bit() {
            true => LogFlags::WIN64,
            false => LogFlags::empty(),
        };
        for (flag, is_set) in [
            (LogFlags::ADMIN_INSTALL_MODE, self.cx.is_admin_install_mode),
            (LogFlags::ADMIN_INSTALLED, self.cx.system.is_admin),
            (
                LogFlags::ALWAYS_RESTART,
                header
                    .options
                    .contains(HeaderOptions::UNINSTALL_RESTART_COMPUTER),
            ),
            (LogFlags::CHANGES_ENVIRONMENT, changes_environment),
            (
                LogFlags::REDIRECTION_GUARD,
                self.cx.is_redirection_guard_enabled,
            ),
        ] {
            self.log.flags.set(flag, is_set);
        }
        self.record_start()?;
        self.record_code()?;
        self.cx.needs_restart |= self.restarts_for_choice()?;
        self.cx.process_events()?;
        self.cx.shut_down_applications()?;
        self.cx.process_events()?;
        for entry in &setup.install_delete {
            if self.cx.should_process(&entry.conditions)? {
                self.cx.delete_entry(entry)?;
            }
        }
        self.cx.process_events()?;
        let mutex = self.cx.app_mutex.clone();
        if !mutex.is_empty() {
            self.log.add(Kind::MutexCheck, 0, &[&mutex]);
        }
        if changes_associations {
            self.log.add(Kind::RefreshFileAssoc, 0, &[""]);
        }
        // The uninstaller goes through its log backwards, and so do the next lines.
        for entry in setup.uninstall_delete.iter().rev() {
            if self.cx.should_process(&entry.conditions)? {
                self.record_uninstall_delete(entry)?;
            }
        }
        self.cx.process_events()?;
        self.set_status("StatusCreateDirs");
        self.create_dirs()?;
        self.cx.process_events()?;
        if self.is_uninstallable {
            self.set_status("StatusSavingUninstall");
            self.find_uninstall_files()?;
        }
        self.set_status("StatusExtractFiles");
        self.install_files()?;
        self.cx.process_events()?;
        if !setup.icons.is_empty() {
            self.set_status("StatusCreateIcons");
            self.create_icons()?;
            self.cx.process_events()?;
        }
        if !setup.ini.is_empty() {
            self.set_status("StatusCreateIniEntries");
            self.create_ini_entries()?;
            self.cx.process_events()?;
        }
        if !setup.registry.is_empty() {
            self.set_status("StatusCreateRegistryEntries");
            self.create_registry_entries()?;
            self.cx.process_events()?;
        }
        // Registering files depends on the answer.
        self.cx.set_status("");
        self.cx.run_need_restart_event();
        self.cx.process_events()?;
        if !self.registrations.is_empty() {
            self.set_status("StatusRegisterFiles");
            self.register_files()?;
            self.cx.process_events()?;
        }
        // Nothing of the system may change after this.
        if self.is_uninstallable {
            self.set_status("StatusSavingUninstall");
            self.save_uninstall_info(staying_size)?;
        }
        self.cx.set_status("");
        Ok(())
    }

    /// Asks whether to ignore an error that has nothing to do with a file.
    fn ignore(&mut self, error: &Error) -> Result<bool> {
        match error {
            Error::Abort => Err(Error::Abort),
            Error::Message(_) => self
                .cx
                .ignore_or_retry(&error.sentence(), RETRY_IGNORE_CANCEL),
        }
    }

    fn save_uninstall_info(&mut self, size: i64) -> Result<()> {
        let setup = self.cx.setup.clone();
        self.cx.log("Saving uninstall information.");
        self.rename_uninstaller()?;
        self.create_message_file()?;
        if self
            .cx
            .evaluate_directive(&setup.header.create_uninstall_reg_key)?
        {
            self.register_uninstall_info(size)?;
        }
        for entry in setup.uninstall_run.iter().rev() {
            if self.cx.should_process(&entry.conditions)? {
                self.record_uninstall_run(entry)?;
            }
        }
        let time = Time::now().parts().to_vec();
        self.log
            .records
            .push(crate::uninstall_log::Record::from_wide(
                Kind::EndInstall,
                0,
                &[time],
            ));
        self.save_log()
    }
}

/// Values for the script.
impl Cx<'_> {
    /// Tells the script that a step begins. An error is shown, and does not stop anything, unless `propagates` is set.
    pub fn run_step_event(&mut self, step: i32, propagates: bool) -> Result<()> {
        let result = self.run_event("CurStepChanged", &[Value::from(step)]);
        if let Err(error) = result {
            self.log("CurStepChanged raised an exception.");
            if propagates {
                return Err(error);
            }
            self.show_error(&error);
        }
        Ok(())
    }
}
