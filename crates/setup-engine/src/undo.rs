// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Undoing what an uninstall log says, for uninstallers and for installations that fail.

use setup_win::{
    Code,
    files::{self, Attributes},
    ini,
    process::{Command, Output, Wait},
    registry::{self, Access, Key, Root, Type, View},
    shell::{self, Change},
};

use crate::{
    IS_64BIT, Result,
    app::{App, bits},
    files::{Tree, any_mutex_exists, notify_shell},
    log::Log,
    path,
    uninstall_log::{
        DirFlags, FileFlags, INI_ONLY_IF_EMPTY, Kind, LogFlags, Record, RunFlags,
        SHARED_COUNT_64BIT, UninstallLog, split_registry_key,
    },
};

const SHOW_NORMAL: i32 = 1;
const SHOW_MAXIMIZED: i32 = 3;
const SHOW_MINIMIZED: i32 = 7;
const HIDE: i32 = 0;

/// What an uninstaller decides while a log is undone. A failed installation has none of these.
pub trait Uninstaller {
    /// Whether to delete a shared file that no other app uses.
    fn remove_shared_file(&mut self, app: &mut App, path: &str) -> bool;

    /// Shows how much is left.
    fn progress(&mut self, app: &mut App, total: usize, left: usize);

    /// Deletes the uninstaller itself and its log.
    fn delete_own_files(&mut self, app: &mut App);
}

/// Puts what a program writes into the log.
pub(crate) struct OutputLog<'a>(pub &'a mut Log);

impl Output for OutputLog<'_> {
    fn line(&mut self, text: &str, error: bool, first: bool) {
        if first && !error {
            self.0.write("Running Exec output:");
        }
        self.0.write(text);
    }
}

struct Undo<'a> {
    app: &'a mut App,
    uninstaller: Option<&'a mut (dyn Uninstaller + 'a)>,
    needs_restart: bool,
    success: bool,
    changed_dirs: Vec<String>,
    unregistered: Vec<String>,
    /// The directories with files that are deleted when Windows starts.
    restart_dirs: Vec<String>,
    /// The directories to try again at the end.
    kept_dirs: Vec<String>,
}

/// Whether a list has a path or something below it.
fn contains_below(list: &[String], path: &str) -> bool {
    let prefix = path::add_backslash(path);
    list.iter()
        .any(|entry| path::same(entry, path) || path::starts_with(entry, &prefix))
}

impl UninstallLog {
    /// Whether the app runs, as one of the mutexes in the log says.
    pub fn app_is_running(&self) -> bool {
        self.records
            .iter()
            .filter(|record| record.kind == Kind::MutexCheck as u16)
            .any(|record| any_mutex_exists(&record.texts::<1>()[0]))
    }

    /// Undoes all records, the last one first. Returns whether everything worked, and whether Windows has to be
    /// restarted.
    pub fn undo<'a>(
        &mut self,
        app: &'a mut App,
        uninstaller: Option<&'a mut (dyn Uninstaller + 'a)>,
    ) -> (bool, bool) {
        app.log("Starting the uninstallation process.");
        let _ = std::env::set_current_dir(&app.system.system32);
        let records = std::mem::take(&mut self.records);
        let total = records.len();
        let mut undo = Undo {
            app,
            uninstaller,
            needs_restart: false,
            success: true,
            changed_dirs: Vec::new(),
            unregistered: Vec::new(),
            restart_dirs: Vec::new(),
            kept_dirs: Vec::new(),
        };
        undo.progress(total, total);
        let records = undo.run_programs(records, total);
        let records = undo.unregister_files(records, total);
        let mut refresh_associations = false;
        for (left, record) in records.iter().enumerate().rev() {
            refresh_associations |= record.kind == Kind::RefreshFileAssoc as u16;
            if let Err(error) = undo.undo(record) {
                undo.failed(&error);
            }
            undo.progress(total, left);
        }
        if refresh_associations {
            shell::notify_associations();
        }
        if self.flags.contains(LogFlags::CHANGES_ENVIRONMENT) {
            setup_win::system::refresh_environment();
        }
        if let Some(uninstaller) = undo.uninstaller.as_deref_mut() {
            uninstaller.delete_own_files(undo.app);
            for dir in std::mem::take(&mut undo.kept_dirs) {
                undo.delete_dir(&dir, false);
            }
        }
        for dir in &undo.changed_dirs {
            if files::dir_exists(dir) {
                notify_shell(Change::DirectoryUpdated, dir, true, None);
            }
        }
        undo.app.log("Uninstallation process succeeded.");
        (undo.success, undo.needs_restart)
    }
}

impl Undo<'_> {
    fn progress(&mut self, total: usize, left: usize) {
        if let Some(uninstaller) = self.uninstaller.as_deref_mut() {
            uninstaller.progress(self.app, total, left);
        }
    }

    fn failed(&mut self, error: &crate::Error) {
        self.success = false;
        self.app.show_error(error);
    }

    fn redirect(&self, is_64bit: bool, path: &str) -> Result<String> {
        self.app.redirect(is_64bit, path)
    }

    /// Runs the programs of an uninstaller, and returns the other records.
    fn run_programs(&mut self, records: Vec<Record>, total: usize) -> Vec<Record> {
        if self.uninstaller.is_none() {
            return records;
        }
        let (programs, records): (Vec<_>, Vec<_>) = records
            .into_iter()
            .partition(|record| record.kind == Kind::Run as u16);
        let mut done_ids: Vec<String> = Vec::new();
        for (left, record) in programs.iter().enumerate().rev() {
            if let Err(error) = self.run_program(record, &mut done_ids) {
                self.failed(&error);
            }
            self.progress(total, records.len() + left);
        }
        records
    }

    fn run_program(&mut self, record: &Record, done_ids: &mut Vec<String>) -> Result<()> {
        let flags = RunFlags::from_bits_retain(record.extra);
        let [original, parameters, directory, id, verb] = record.texts();
        if !id.is_empty() {
            if done_ids.contains(&id) {
                self.app
                    .log(format!("Skipping RunOnceId \"{id}\" filename: {original}"));
                return Ok(());
            }
            done_ids.push(id);
        }
        let uses_shell = flags.contains(RunFlags::SHELL_EXEC);
        let is_64bit = flags.contains(RunFlags::IS_64BIT);
        let kind = if uses_shell { "ShellExec" } else { "Exec" };
        let (filename, directory) = match uses_shell {
            true => (original.clone(), directory),
            false => self.app.redirect_run(is_64bit, &original, &directory)?,
        };
        self.app.log(format!("Running {kind} filename: {filename}"));
        if !flags.contains(RunFlags::DONT_LOG_PARAMETERS) && !parameters.is_empty() {
            self.app
                .log(format!("Running {kind} parameters: {parameters}"));
        }
        if flags.contains(RunFlags::SKIP_IF_DOESNT_EXIST) {
            if uses_shell && files::attributes(&filename).is_err() {
                self.app.log("File/directory doesn't exist. Skipping.");
                return Ok(());
            }
            if !uses_shell
                && (original.is_empty()
                    || !files::file_exists(&self.redirect(is_64bit, &original)?))
            {
                self.app.log("File doesn't exist. Skipping.");
                return Ok(());
            }
        }
        let wait = if flags.contains(RunFlags::NO_WAIT)
            || uses_shell && !flags.contains(RunFlags::SHELL_EXEC_RESPECT_WAIT_FLAGS)
        {
            Wait::No
        } else if flags.contains(RunFlags::WAIT_UNTIL_IDLE) {
            Wait::UntilIdle
        } else {
            Wait::UntilTerminated
        };
        let command = Command {
            filename: &filename,
            parameters: &parameters,
            directory: &directory,
            wait,
            show: if flags.contains(RunFlags::RUN_MINIMIZED) {
                SHOW_MINIMIZED
            } else if flags.contains(RunFlags::RUN_MAXIMIZED) {
                SHOW_MAXIMIZED
            } else if flags.contains(RunFlags::RUN_HIDDEN) {
                HIDE
            } else {
                SHOW_NORMAL
            },
            hide_console: flags.contains(RunFlags::LOG_OUTPUT),
            native_files: is_64bit && !IS_64BIT,
        };
        let ui = self.app.ui.clone();
        let mut idle = || {
            ui.process();
        };
        let result = if uses_shell {
            command.open(&verb, &mut idle)
        } else if flags.contains(RunFlags::LOG_OUTPUT) && self.app.log_file.is_active() {
            command.run(Some(&mut OutputLog(&mut self.app.log_file)), &mut idle)
        } else {
            command.run(None, &mut idle)
        };
        match result {
            Ok(code) if wait == Wait::UntilTerminated => {
                self.app.log(format!("Process exit code: {code}"));
            }
            Ok(_) => {}
            Err(code) => {
                let function = if uses_shell {
                    "ShellExecuteEx"
                } else {
                    "CreateProcess"
                };
                self.app.log(format!("{function} failed ({}).", code.0));
                self.success = false;
            }
        }
        Ok(())
    }

    /// Unregisters files, and takes those that others still use out of the records.
    fn unregister_files(&mut self, records: Vec<Record>, total: usize) -> Vec<Record> {
        let mut kept = Vec::new();
        let mut left = records.len();
        for record in records.into_iter().rev() {
            let stays = record.kind != Kind::DeleteFile as u16
                || self.unregister_file(&record).unwrap_or_else(|error| {
                    self.failed(&error);
                    false
                });
            if stays {
                kept.push(record);
            } else {
                left -= 1;
                self.progress(total, left);
            }
        }
        kept.reverse();
        kept
    }

    /// Returns whether the file may be deleted.
    fn unregister_file(&mut self, record: &Record) -> Result<bool> {
        let flags = FileFlags::from_bits_retain(record.extra);
        let uninstalls = self.uninstaller.is_some();
        if !uninstalls && flags.contains(FileFlags::EXISTED_BEFORE_INSTALL) {
            return Ok(true);
        }
        let [filename, temp, font_name, font_file, assembly] = record.texts();
        let is_temp = !uninstalls && !temp.is_empty();
        let is_64bit = flags.contains(FileFlags::IS_64BIT);
        let filename = self.redirect(is_64bit, &filename)?;
        if flags.contains(FileFlags::SHARED_FILE) {
            let in_64bit = flags.contains(FileFlags::SHARED_FILE_IN_64BIT_KEY);
            if !self.app.decrement_shared_count(in_64bit, &filename)? {
                return Ok(false);
            }
            let asks = !is_temp
                && files::file_exists(&filename)
                && !flags.contains(FileFlags::NO_SHARED_FILE_PROMPT);
            if let Some(uninstaller) = self.uninstaller.as_deref_mut()
                && asks
                && !uninstaller.remove_shared_file(self.app, &filename)
            {
                return Ok(false);
            }
        }
        if !is_temp {
            if flags.contains(FileFlags::REGISTERED_SERVER) {
                let other = flags.contains(FileFlags::REGISTERED_WITH_OPPOSITE_BITNESS);
                self.unregister_server(is_64bit != other, &filename);
            }
            if flags.contains(FileFlags::REGISTERED_TYPE_LIB) {
                self.app.log(format!(
                    "Unregistering {} type library: {filename}",
                    bits(is_64bit)
                ));
                let result = self.app.register_type_library(true, is_64bit, &filename);
                self.log_unregistration(result);
            }
        }
        if flags.contains(FileFlags::IS_FONT) {
            self.app.log(format!("Unregistering font: {font_name}"));
            let font_file = match path::is_rooted(&font_file) {
                true => self.redirect(is_64bit, &font_file)?,
                false => font_file,
            };
            let per_user = flags.contains(FileFlags::PER_USER_FONT);
            self.app.unregister_font(&font_name, &font_file, per_user);
        }
        if flags.contains(FileFlags::GAC_INSTALLED) {
            self.app.log(format!("Uninstalling from GAC: {assembly}"));
            if let Err(error) = self.app.uninstall_assembly(&assembly) {
                self.app
                    .log(format!("Uninstallation failed:\r\n{}", error.sentence()));
            }
        }
        Ok(true)
    }

    fn log_unregistration(&mut self, result: Result<()>) -> bool {
        match &result {
            Ok(()) => self.app.log("Unregistration successful."),
            Err(error) => self
                .app
                .log(format!("Unregistration failed:\r\n{}", error.sentence())),
        }
        result.is_ok()
    }

    fn unregister_server(&mut self, is_64bit: bool, filename: &str) {
        if self.unregistered.iter().any(|done| done == filename) {
            self.app
                .log(format!("Not unregistering DLL/OCX again: {filename}"));
            return;
        }
        self.app.log(format!(
            "Unregistering {} DLL/OCX: {filename}",
            bits(is_64bit)
        ));
        let result = self.app.register_server(true, is_64bit, filename);
        if self.log_unregistration(result) {
            self.unregistered.push(filename.to_owned());
        }
    }

    /// Deletes a file that may not be there.
    fn delete_file(&mut self, filename: &str, flags: FileFlags) -> bool {
        // Windows makes files for the index of help files.
        let companions: &[&str] = match path::extension(filename).to_ascii_lowercase().as_str() {
            ".hlp" => &[".gid", ".fts"],
            ".chm" => &[".chw"],
            _ => &[],
        };
        for extension in companions {
            let file = path::change_extension(filename, extension);
            self.delete_file(&file, FileFlags::empty());
        }
        if path::extension(filename).eq_ignore_ascii_case(".lnk") {
            shell::unpin(&path::to_normal(filename));
        }
        if !files::file_exists(filename) {
            return true;
        }
        self.app.log(format!("Deleting file: {filename}"));
        if flags.contains(FileFlags::REMOVE_READ_ONLY)
            && let Ok(found) = files::attributes(filename)
            && found.is_read_only()
        {
            self.app.strip_read_only(filename, found);
        }
        let Err(code) = files::delete(filename) else {
            if flags.contains(FileFlags::CALL_CHANGE_NOTIFY) {
                notify_shell(
                    Change::Deleted,
                    filename,
                    false,
                    Some(&mut self.changed_dirs),
                );
            }
            return true;
        };
        let is_in_use = matches!(code, Code(5 | 32))
            && !files::attributes(filename).is_ok_and(Attributes::is_read_only);
        if !(flags.contains(FileFlags::RESTART_DELETE) && self.uninstaller.is_some() && is_in_use) {
            self.app.log(format!(
                "Failed to delete the file; it may be in use ({}).",
                code.0
            ));
            return false;
        }
        self.app.log(format!(
            "The file appears to be in use ({}). Will delete on restart.",
            code.0
        ));
        if let Err(error) = self.app.replace_on_restart(filename, None) {
            self.app
                .log(format!("Exception message:\r\n{}", error.sentence()));
            return false;
        }
        self.needs_restart = true;
        let dir = path::dir(filename).to_owned();
        if !self.restart_dirs.contains(&dir) {
            self.restart_dirs.push(dir);
        }
        true
    }

    /// Deletes an empty directory. With `can_retry`, one that is not empty yet is tried again at the end.
    fn delete_dir(&mut self, dir: &str, can_retry: bool) -> bool {
        let Some(found) = files::attributes(dir)
            .ok()
            .filter(|found| found.is_directory())
        else {
            return true;
        };
        self.app.log(format!("Deleting directory: {dir}"));
        if found.is_read_only() {
            if found.is_reparse_point() || files::is_dir_empty(dir) {
                self.app.strip_read_only(dir, found);
            } else {
                self.app.log(
                    "Not stripping read-only attribute because the directory does not appear to be empty.",
                );
            }
        }
        let Err(code) = files::remove_dir(dir) else {
            return true;
        };
        let failed = format!("Failed to delete directory ({}).", code.0);
        if can_retry && self.uninstaller.is_some() {
            self.app.log(format!("{failed} Will retry later."));
            if !self.kept_dirs.iter().any(|kept| kept == dir) {
                self.kept_dirs.push(dir.to_owned());
            }
        } else if !can_retry && contains_below(&self.restart_dirs, dir) {
            self.app
                .log(format!("{failed} Will delete on restart (if empty)."));
            if let Err(error) = self.app.replace_on_restart(dir, None) {
                self.app.log(error.text());
            }
        } else {
            self.app.log(failed);
        }
        false
    }

    fn undo(&mut self, record: &Record) -> Result<()> {
        let Some(kind) = Kind::from_number(record.kind) else {
            let kind = format!("${:X}", record.kind);
            return Err(self.app.messages.error("UninstallUnknownEntry", &[&kind]));
        };
        match kind {
            Kind::UserDefined => {
                let [text] = record.texts();
                let kind = format!("utUserDefined:{text}");
                return Err(self.app.messages.error("UninstallUnknownEntry", &[&kind]));
            }
            Kind::DeleteDirOrFiles => self.undo_directory(record)?,
            Kind::DeleteFile => self.undo_file(record)?,
            Kind::IniDeleteEntry | Kind::IniDeleteSection => self.undo_ini(kind, record),
            Kind::RegDeleteEntireKey
            | Kind::RegClearValue
            | Kind::RegDeleteKeyIfEmpty
            | Kind::RegDeleteValue => self.undo_registry(kind, record),
            Kind::DecrementSharedCount => {
                let [path] = record.texts();
                let is_64bit = record.extra & SHARED_COUNT_64BIT != 0;
                let path = self.redirect(is_64bit, &path)?;
                self.app.decrement_shared_count(is_64bit, &path)?;
            }
            // Programs only run for uninstallers, and before everything else.
            Kind::StartInstall
            | Kind::EndInstall
            | Kind::CompiledCode
            | Kind::Run
            | Kind::DeleteGroupOrItem
            | Kind::RefreshFileAssoc
            | Kind::MutexCheck => {}
        }
        Ok(())
    }

    fn undo_directory(&mut self, record: &Record) -> Result<()> {
        let flags = DirFlags::from_bits_retain(record.extra);
        if self.uninstaller.is_none() && flags.contains(DirFlags::EXTRA) {
            return Ok(());
        }
        let [path] = record.texts();
        let path = self.redirect(flags.contains(DirFlags::IS_64BIT), &path)?;
        let is_dir = flags.contains(DirFlags::IS_DIR);
        let mut tree = Tree {
            is_dir,
            strip_read_only: true,
            delete_files: flags.contains(DirFlags::DELETE_FILES),
            delete_subdirs: flags.contains(DirFlags::DELETE_SUBDIRS_ALSO),
            break_on_error: false,
            remove: &mut |path, is_dir| {
                if is_dir {
                    return self.delete_dir(path, true);
                }
                self.app.log(format!("Deleting file: {path}"));
                match files::delete(path) {
                    Ok(()) => true,
                    Err(code) => {
                        self.app.log(format!(
                            "Failed to delete the file; it may be in use ({}).",
                            code.0
                        ));
                        false
                    }
                }
            },
        };
        if tree.delete(&path) && is_dir && flags.contains(DirFlags::CALL_CHANGE_NOTIFY) {
            notify_shell(
                Change::DirectoryDeleted,
                &path,
                false,
                Some(&mut self.changed_dirs),
            );
        }
        Ok(())
    }

    fn undo_file(&mut self, record: &Record) -> Result<()> {
        let flags = FileFlags::from_bits_retain(record.extra);
        let uninstalls = self.uninstaller.is_some();
        let is_64bit = flags.contains(FileFlags::IS_64BIT);
        let [filename, temp] = record.texts();
        let is_temp = !uninstalls && !temp.is_empty();
        let path = self.redirect(is_64bit, if is_temp { &temp } else { &filename })?;
        let deletes = if uninstalls || !flags.contains(FileFlags::EXISTED_BEFORE_INSTALL) {
            uninstalls || !flags.contains(FileFlags::EXTRA)
        } else {
            // The installation failed, and the file was there before it.
            if flags.contains(FileFlags::SHARED_FILE) {
                let in_64bit = flags.contains(FileFlags::SHARED_FILE_IN_64BIT_KEY);
                let filename = self.redirect(is_64bit, &filename)?;
                self.app.decrement_shared_count(in_64bit, &filename)?;
            }
            is_temp
        };
        if deletes {
            self.success &= self.delete_file(&path, flags);
        }
        Ok(())
    }

    fn undo_ini(&mut self, kind: Kind, record: &Record) {
        let [filename, section, key] = record.texts();
        let shown = match filename.as_str() {
            "" => "win.ini",
            filename => filename,
        };
        if kind == Kind::IniDeleteEntry {
            self.app.log(format!(
                "Deleting INI entry: {key} in section {section} in {shown}"
            ));
            ini::delete_key(&section, &key, &filename);
        } else if record.extra & INI_ONLY_IF_EMPTY == 0
            || ini::section_is_empty(&section, &filename)
        {
            self.app
                .log(format!("Deleting INI section: {section} in {shown}"));
            ini::delete_section(&section, &filename);
        }
    }

    fn undo_registry(&mut self, kind: Kind, record: &Record) {
        let (root, is_64bit) = split_registry_key(record.extra);
        let (root, view) = (Root(root), View::of(is_64bit));
        let [subkey, value] = record.texts();
        let shown = format!("{}\\{subkey}", root.name());
        let deletion = |undo: &mut Self, result| match result {
            Ok(()) | Err(Code(2)) => {}
            Err(registry::NOT_EMPTY) => undo.app.log("Deletion skipped (not empty)."),
            Err(Code(code)) => {
                undo.app.log(format!("Deletion failed ({code})."));
                undo.success = false;
            }
        };
        match kind {
            Kind::RegDeleteEntireKey => {
                self.app.log(format!("Deleting registry key: {shown}"));
                deletion(self, registry::delete_tree(view, root, &subkey));
            }
            Kind::RegDeleteKeyIfEmpty => {
                self.app
                    .log(format!("Deleting empty registry key: {shown}"));
                deletion(self, registry::delete_if_empty(view, root, &subkey));
            }
            Kind::RegClearValue => {
                self.app
                    .log(format!("Clearing registry value: {shown}\\{value}"));
                if let Ok(key) = Key::open(view, root, &subkey, Access::Write)
                    && let Err(code) = key.set_string(&value, Type::STRING, "")
                {
                    self.app.log(format!("RegSetValueEx failed ({}).", code.0));
                    self.success = false;
                }
            }
            _ => {
                self.app
                    .log(format!("Deleting registry value: {shown}\\{value}"));
                if let Ok(key) = Key::open(view, root, &subkey, Access::ReadWrite)
                    && key.has(&value)
                    && let Err(code) = key.delete(&value)
                {
                    self.app.log(format!("RegDeleteValue failed ({}).", code.0));
                    self.success = false;
                }
            }
        }
    }
}
