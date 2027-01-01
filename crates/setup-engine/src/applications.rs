// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Programs that use the files to install or delete, and files that wait for a restart of Windows.

use iss::text::wildcard_match;
use setup_format::model::{DeleteType, File, FileKind, FileOptions, HeaderOptions};
use setup_win::{
    Code, files,
    registry::{Access, Key, Root, View},
    restart_manager::{FAILED_TO_SHUT_DOWN, Session},
};

use crate::{
    IS_64BIT, Result,
    app::{Cx, RETRY_IGNORE_CANCEL, yes_no},
    files::Tree,
    install::excludes,
    path,
    redirect::Target,
};

/// The session with the restart manager of Windows.
#[derive(Default)]
pub struct Applications {
    session: Option<Session>,
    /// How many files the manager knows.
    pub registered: usize,
    /// The programs that use them.
    pub found: Vec<String>,
    /// Whether to start them again at the end.
    pub restarts: bool,
    was_shut_down: bool,
    /// Whether the script may register files now.
    pub(crate) accepts_files: bool,
}

/// Collects the files that an external entry installs.
fn collect_external(
    cx: &mut Cx<'_>,
    file: &File,
    is_64bit: bool,
    source: &str,
    subdir: &str,
    out: &mut Vec<String>,
) -> Result<()> {
    let (base, pattern) = (path::dir_with_slash(source), path::name(source));
    let is_wildcard = pattern.contains(['*', '?']);
    let excludes = excludes(file);
    for found in files::find(&format!("{base}{subdir}{pattern}")) {
        let name = format!("{subdir}{}", found.name);
        if found.attributes.is_directory()
            || is_wildcard && found.attributes.is_hidden()
            || iss::text::is_excluded(&name, &excludes)
        {
            continue;
        }
        let dest = cx.expand(&file.dest_name)?;
        let dest = match file.options.contains(FileOptions::CUSTOM_DEST_NAME) {
            true => format!(
                "{}{subdir}{}",
                path::dir_with_slash(&dest),
                path::name(&dest)
            ),
            false => format!("{dest}{name}"),
        };
        out.push(cx.redirect(is_64bit, &dest)?);
    }
    if file
        .options
        .contains(FileOptions::RECURSE_SUB_DIRS_EXTERNAL)
    {
        for found in files::find(&format!("{base}{subdir}*")) {
            if found.attributes.is_directory()
                && !found.attributes.is_hidden()
                && !matches!(found.name.as_str(), "." | "..")
            {
                let below = format!("{subdir}{}\\", found.name);
                collect_external(cx, file, is_64bit, source, &below, out)?;
            }
        }
    }
    Ok(())
}

/// Collects the files that an entry extracts from an archive.
fn collect_archive(
    cx: &mut Cx<'_>,
    file: &File,
    is_64bit: bool,
    source: &str,
    out: &mut Vec<String>,
) -> Result<()> {
    let dest = cx.expand(&file.dest_name)?;
    let dest = cx.redirect(is_64bit, &dest)?;
    let password = cx.expand(&file.extract_archive_password)?;
    let recurses = file
        .options
        .contains(FileOptions::RECURSE_SUB_DIRS_EXTERNAL);
    let excludes = excludes(file);
    let mut search = cx.search_archive(source, &dest, &password, recurses, false)?;
    while let Some(found) = search.next_found()? {
        if !found.item.is_dir && !iss::text::is_excluded(&found.name, &excludes) {
            out.push(format!("{dest}{}", found.name));
        }
    }
    Ok(())
}

/// The files that Windows renames or deletes when it starts, in lower case.
fn pending_files() -> Vec<String> {
    let key = r"SYSTEM\CurrentControlSet\Control\Session Manager";
    let Ok(key) = Key::open(View::Bit64, Root::LOCAL_MACHINE, key, Access::Read) else {
        return Vec::new();
    };
    // The second value is for what does not fit into the first one.
    [
        "PendingFileRenameOperations",
        "PendingFileRenameOperations2",
    ]
    .iter()
    .filter_map(|name| key.multi_string(name))
    .flat_map(|value| value.split('\0').map(str::to_owned).collect::<Vec<_>>())
    .filter_map(|name| {
        let name = name
            .strip_prefix("*1")
            .or_else(|| name.strip_prefix("*2"))
            .unwrap_or(&name);
        let name = name.strip_prefix('!').unwrap_or(name);
        let name = name.strip_prefix(r"\??\").filter(|name| !name.is_empty())?;
        Some(format!(r"\\?\{name}").to_lowercase())
    })
    .collect()
}

/// Explains why the programs cannot be closed.
fn reasons_text(reasons: u32) -> String {
    const NAMES: [&str; 5] = [
        "Permission Denied",
        "Session Mismatch",
        "Critical Process",
        "Critical Service",
        "Detected Self",
    ];
    if reasons == 0 {
        return "0".to_owned();
    }
    let mut names: Vec<String> = NAMES
        .iter()
        .enumerate()
        .filter(|(bit, _)| reasons & 1 << bit != 0)
        .map(|(_, name)| (*name).to_owned())
        .collect();
    let unknown = reasons & !0x1f;
    if unknown != 0 {
        names.push(format!("Unknown Reason(s) {unknown}"));
    }
    format!("{reasons}: {}", names.join("+"))
}

impl Cx<'_> {
    /// The files that are going to be installed or deleted.
    fn affected_files(&mut self) -> Result<Vec<String>> {
        let setup = self.setup.clone();
        let mut out = Vec::new();
        for file in &setup.files {
            if file.kind != FileKind::User || !self.should_process_file(file)? {
                continue;
            }
            let is_64bit = self.is_64bit(file.bitness)?;
            if file.location.is_some() || file.options.contains(FileOptions::DOWNLOAD) {
                let dest = self.expand(&file.dest_name)?;
                out.push(self.redirect(is_64bit, &dest)?);
                continue;
            }
            let source = self.external_source(file)?;
            if source.is_empty() {
                continue;
            }
            let source = self.redirect(is_64bit, &source)?;
            if !file.options.contains(FileOptions::EXTRACT_ARCHIVE) {
                collect_external(self, file, is_64bit, &source, "", &mut out)?;
            } else if files::file_exists(&source) {
                // What is wrong with an archive shows when it is extracted.
                let _ = collect_archive(self, file, is_64bit, &source, &mut out);
            }
        }
        for entry in &setup.install_delete {
            if entry.delete_type == DeleteType::DirIfEmpty
                || !self.should_process(&entry.conditions)?
            {
                continue;
            }
            let path = self.expand(&entry.name)?;
            let path = self.redirect_default(&path)?;
            let mut tree = Tree {
                is_dir: false,
                strip_read_only: false,
                delete_files: true,
                delete_subdirs: entry.delete_type == DeleteType::FilesAndOrSubdirs,
                break_on_error: true,
                remove: &mut |path, is_dir| {
                    if !is_dir {
                        out.push(path.to_owned());
                    }
                    true
                },
            };
            tree.delete(&path);
        }
        Ok(out)
    }

    /// Whether no file waits for a restart of Windows.
    pub fn is_previous_install_completed(&mut self) -> Result<bool> {
        if self.setup.files.is_empty() && self.setup.install_delete.is_empty() {
            return Ok(true);
        }
        let pending = pending_files();
        if pending.is_empty() {
            return Ok(true);
        }
        for file in self.affected_files()? {
            let file = self
                .system
                .redirection
                .apply(IS_64BIT, &file, Target::Native)?;
            let file = file.to_lowercase();
            if pending.contains(&file) {
                self.log(format!(
                    "Found pending rename or delete that matches one of our files: {file}"
                ));
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Starts the session that later finds programs, when the settings ask for it.
    pub fn start_applications(&mut self) {
        let options = self.setup.header.options;
        let parameters = &self.parameters;
        let restarts = parameters.restart_applications
            || options.contains(HeaderOptions::RESTART_APPLICATIONS)
                && !parameters.no_restart_applications;
        let closes = parameters.close_applications
            || options.contains(HeaderOptions::CLOSE_APPLICATIONS)
                && !parameters.no_close_applications;
        self.applications.restarts = restarts;
        if closes {
            self.applications.session = Session::start().ok();
        }
    }

    /// Whether there is a session.
    pub fn has_session(&self) -> bool {
        self.applications.session.is_some()
    }

    fn drop_session(&mut self, function: &str, code: Code) {
        self.log(format!("{function} returned an error: {}", code.0));
        self.applications.session = None;
    }

    /// Finds the programs that use files of the app.
    pub fn find_applications(&mut self) {
        self.applications.found.clear();
        // Files cannot be taken out of a session, so another search needs another one.
        if self.applications.registered != 0 {
            self.applications.registered = 0;
            self.applications.session = None;
            self.applications.session = Session::start().ok();
        }
        if !self.has_session() {
            return;
        }
        let split = |list: &str| -> Vec<String> {
            crate::wizard::names(list)
                .iter()
                .map(|item| item.to_lowercase())
                .collect()
        };
        let setup = self.setup.clone();
        let filters = split(&setup.header.close_applications_filter);
        let excluded = split(&setup.header.close_applications_filter_excludes);
        let matches = |patterns: &[String], name: &str| {
            patterns.iter().any(|pattern| wildcard_match(name, pattern))
        };
        let affected = self.affected_files().unwrap_or_else(|error| {
            self.log("EnumFiles(RegisterFile) raised an exception.");
            self.show_error(&error);
            Vec::new()
        });
        let wanted: Vec<String> = affected
            .into_iter()
            .filter(|file| {
                let name = path::name(file).to_lowercase();
                matches(&filters, &name) && !matches(&excluded, &name)
            })
            .collect();
        for file in wanted.chunks(1000) {
            self.register_with_session(file);
        }
        self.applications.accepts_files = true;
        if let Err(error) = self.run_event("RegisterExtraCloseApplicationsResources", &[]) {
            self.log("RegisterExtraCloseApplicationsResources raised an exception.");
            self.show_error(&error);
        }
        self.applications.accepts_files = false;
        if !self.has_session() {
            return;
        }
        let count = self.applications.registered;
        self.log(format!(
            "Found {count} files to register with RestartManager."
        ));
        if count == 0 {
            return;
        }
        self.log("Calling RestartManager's RmGetList.");
        let Some(result) = self.applications.session.as_ref().map(Session::programs) else {
            return;
        };
        let Ok(programs) = result else {
            self.applications.session = None;
            self.log("RmGetList failed.");
            return;
        };
        self.log("RmGetList finished successfully.");
        if programs.names.is_empty() {
            self.log("RestartManager found no applications using one of our files.");
            return;
        }
        for name in &programs.names {
            self.log(format!(
                "RestartManager found an application using one of our files: {name}"
            ));
        }
        let can_close = programs.reboot_reasons == 0;
        self.log(format!(
            "Can use RestartManager to avoid reboot? {} ({})",
            yes_no(can_close),
            reasons_text(programs.reboot_reasons)
        ));
        if can_close {
            self.applications.found = programs.names;
        }
    }

    /// Tells the session about files.
    pub fn register_with_session(&mut self, files: &[String]) -> bool {
        let logs = self.parameters.log_close_applications;
        let own = self.original_exe.clone();
        let files: Vec<String> = files
            .iter()
            .filter(|file| !path::same(&path::to_normal(file), &own))
            .cloned()
            .collect();
        if logs {
            for file in &files {
                self.log(format!(
                    "Found a file to register with RestartManager: {file}"
                ));
            }
        }
        let Some(session) = &self.applications.session else {
            return false;
        };
        let count = files.len();
        match session.register(&files) {
            Ok(()) => {
                self.applications.registered += count;
                true
            }
            Err(_) => {
                self.applications.session = None;
                false
            }
        }
    }

    /// Closes the programs that use files of the app, if the user wants that.
    pub fn shut_down_applications(&mut self) -> Result<()> {
        if !self.has_session() || self.applications.found.is_empty() {
            return Ok(());
        }
        if !self.wizard.preparing.accepts {
            self.log("User chose not to shutdown applications using our files.");
            return Ok(());
        }
        let status = self.messages.get("StatusClosingApplications").to_owned();
        self.set_status(&status);
        let options = self.setup.header.options;
        let forces = self.parameters.force_close_applications
            || options.contains(HeaderOptions::FORCE_CLOSE_APPLICATIONS)
                && !self.parameters.no_force_close_applications;
        let mark = if forces { " (forced)" } else { "" };
        self.log(format!("Shutting down applications using our files.{mark}"));
        self.applications.was_shut_down = true;
        while let Some(session) = &self.applications.session {
            match session.shut_down(forces) {
                Ok(()) => break,
                Err(FAILED_TO_SHUT_DOWN) => {
                    self.log("Some applications could not be shut down.");
                    let text = self.messages.get("ErrorCloseApplications").to_owned();
                    if self.ignore_or_retry(&text, RETRY_IGNORE_CANCEL)? {
                        break;
                    }
                    self.log(format!(
                        "Retrying to shut down applications using our files.{mark}"
                    ));
                }
                Err(code) => {
                    self.drop_session("RmShutdown", code);
                    self.applications.was_shut_down = false;
                }
            }
        }
        Ok(())
    }

    /// Starts the programs again that were closed.
    pub fn restart_applications(&mut self) {
        if !self.applications.was_shut_down || !self.applications.restarts {
            return;
        }
        if self.needs_restart {
            self.log("Need to restart Windows, not attempting to restart applications");
            return;
        }
        self.log("Attempting to restart applications.");
        let status = self.messages.get("StatusRestartingApplications").to_owned();
        self.set_status(&status);
        let Some(session) = &self.applications.session else {
            return;
        };
        match session.restart() {
            Ok(()) => {}
            Err(setup_win::restart_manager::FAILED_TO_RESTART) => {
                self.log("One or more applications could not be restarted.");
            }
            Err(code) => self.drop_session("RmRestart", code),
        }
    }

    /// Registers a file for the script.
    pub fn register_extra_file(&mut self, file: &str) -> Result<bool> {
        if !self.applications.accepts_files {
            return Err(self.internal_error(
                "Cannot call \"RegisterExtraCloseApplicationsResource\" function at this time",
            ));
        }
        Ok(file.is_empty() || self.register_with_session(&[file.to_owned()]))
    }
}
