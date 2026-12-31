// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! An installer from its start to its end.

use std::{
    fs::File,
    io::{Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    rc::Rc,
};

use pascal_script::vm::{CodePage, Vm};
use setup_format::{
    data::Sealed,
    language::{self, Match},
    model::{
        FileKind, FileOptions, HeaderOptions, PrivilegesOverrides, PrivilegesRequired, RunOptions,
        RunWait, Setup, ShowLanguageDialog, TypeKind,
    },
};
use setup_win::{
    Code,
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files, ini,
    messages::Window,
    process::{Command, Wait},
    registry::{Access, Key, Root, View, key_exists},
    system::{self, Architecture, RedirectionGuard, User},
};
use sha2::{Digest, Sha256};

use crate::{
    Error, Result, VERSION,
    app::{App, Cx, yes_no},
    code::script_error,
    command_line::{LogTo, Mode, SetupParameters},
    conditions::{Fit, fits},
    forms::{Screen, SharedForms},
    install::{excludes, key_name},
    messages::{Messages, format},
    path,
    system::System,
    ui::{Event, Question, ask_with_box},
    wizard::{Step, Tree},
};

/// The name of this program in logs.
pub const TITLE: &str = "nsh-setup";

const FILE_MISSING: &str = "The file %1 is missing from the installation directory. Please correct the problem or obtain a new copy of the program.";
const CORRUPT: &str = "The setup files are corrupted. Please obtain a new copy of the program.";
const CORRUPT_OR_WRONG_VERSION: &str = "The setup files are corrupted, or are incompatible with this version of Setup. Please correct the problem or obtain a new copy of the program.";
const MISSING_PASSWORD: &str =
    "Please specify the password using the /PASSWORD= command-line parameter.";
const INCORRECT_PASSWORD: &str = "The password you specified is not correct. Please try again.";

const SHARE_READ: u32 = 1;
const ERROR_CANCELLED: Code = Code(1223);

/// The message of the loader's window, and what it can say.
const LOADER_MESSAGE: u32 = 0x400 + 150;
const LOADER_RESTART: usize = 10000;
const LOADER_LANGUAGE: usize = 10001;

/// What an installer does next, after it has read its data.
enum Start {
    /// It installs.
    Here,
    /// Another process did, and returned this code.
    Elsewhere(i32),
}

/// The state of an installer with its script.
struct Installer {
    app: App,
    vm: Option<Vm>,
}

/// Shows an error before there is anything else.
pub(crate) fn show_early_error(caption: &str, text: &str) {
    let question = Question {
        instruction: "",
        text,
        caption,
        kind: BoxKind::CriticalError,
        buttons: Buttons::OK,
        labels: &[],
        verification: "",
        right_to_left: false,
    };
    ask_with_box(&question, setup_win::dialogs::front_window());
}

/// Runs an installer, and returns its exit code. Its windows are shown on `screen`.
pub fn run(parameters: SetupParameters, screen: Box<dyn Screen>) -> i32 {
    const FAILED: i32 = 1;
    let mut parameters = parameters;
    if !parameters.load_inf.is_empty() {
        let file = parameters.load_inf.clone();
        parameters.apply_inf(&|key| {
            ini::key_exists("Setup", key, &file).then(|| ini::get("Setup", key, "", &file))
        });
    }
    let mode = parameters.mode();
    let system = match System::detect() {
        Ok(system) => system,
        Err(error) => {
            show_early_error("Setup", error.text());
            return FAILED;
        }
    };
    let mut app = App::new(system, SharedForms::new(Some(screen)));
    app.suppresses_message_boxes = parameters.suppresses_message_boxes();
    app.mode = mode;
    if let Some(loader) = &parameters.loader {
        app.original_exe.clone_from(&loader.filename);
    }
    app.parameters = parameters;

    let mut installer = Installer { app, vm: None };
    let mut ran = false;
    let result = installer.initialize().and_then(|start| match start {
        Start::Elsewhere(code) => Ok(code),
        Start::Here => {
            let mut cx = installer.cx();
            cx.create_wizard()?;
            cx.run_event("InitializeWizard", &[]).inspect_err(|_| {
                cx.app.log("InitializeWizard raised an exception (fatal).");
            })?;
            ran = true;
            cx.run_wizard()?;
            Ok(cx.exit_code)
        }
    });
    match result {
        Ok(code) if !ran => return code,
        Ok(code) => {
            installer.app.exit_code = code;
            installer.finish(code == 0);
        }
        Err(error) => {
            installer.app.show_final_error(&error);
            installer.finish(false);
            if installer.app.exit_code == 0 {
                installer.app.exit_code = FAILED;
            }
        }
    }
    installer.app.exit_code
}

fn open(path: &str) -> std::io::Result<File> {
    File::options().read(true).share_mode(SHARE_READ).open(path)
}

/// The command line behind the name of the program.
pub(crate) fn command_tail() -> String {
    String::from_utf16_lossy(crate::command_line::tail(&system::command_line()))
}

/// The digest of the renames that Windows does at its next start.
fn pending_renames() -> [u8; 32] {
    let mut hash = Sha256::new();
    let key = r"SYSTEM\CurrentControlSet\Control\Session Manager";
    if let Ok(key) = Key::open(View::Default, Root::LOCAL_MACHINE, key, Access::Read) {
        for name in [
            "PendingFileRenameOperations",
            "PendingFileRenameOperations2",
        ] {
            if let Some(value) = key.multi_string(name) {
                hash.update(value.as_bytes());
            }
        }
    }
    hash.finalize().into()
}

/// The size of the files that an external entry matches.
fn external_size(source: &str, subdir: &str, excludes: &[String], recurses: bool) -> i64 {
    let (base, pattern) = (path::dir_with_slash(source), path::name(source));
    let is_wildcard = pattern.contains(['*', '?']);
    let mut size: i64 = files::find(&format!("{base}{subdir}{pattern}"))
        .filter(|found| {
            !found.attributes.is_directory()
                && !(is_wildcard && found.attributes.is_hidden())
                && !iss::text::is_excluded(&format!("{subdir}{}", found.name), excludes)
        })
        .map(|found| found.size as i64)
        .sum();
    if recurses {
        for found in files::find(&format!("{base}{subdir}*")) {
            if found.attributes.is_directory()
                && !found.attributes.is_hidden()
                && !matches!(found.name.as_str(), "." | "..")
            {
                let below = format!("{subdir}{}\\", found.name);
                size += external_size(source, &below, excludes, recurses);
            }
        }
    }
    size
}

impl Installer {
    fn cx(&mut self) -> Cx<'_> {
        Cx {
            app: &mut self.app,
            vm: self.vm.as_mut(),
        }
    }

    /// Reads the compiled script.
    fn read_data(&mut self) -> Result<Setup> {
        let app = &mut self.app;
        let (file, offset) = match &app.parameters.loader {
            Some(loader) => (loader.filename.clone(), loader.data),
            None => {
                let file = format!("{}-0.bin", path::change_extension(&app.original_exe, ""));
                if !files::file_exists(&file) {
                    let text = format(FILE_MISSING, &[path::name(&file)]);
                    return Err(app.abort_with(&text));
                }
                (file, 0)
            }
        };
        let sealed = open(&file).and_then(|mut file| {
            file.seek(SeekFrom::Start(offset))?;
            Sealed::read(&mut file)
        });
        let Ok(sealed) = sealed else {
            return Err(app.abort_with(CORRUPT_OR_WRONG_VERSION));
        };
        app.encryption = sealed.encryption.clone();
        if sealed.needs_key() {
            if app.parameters.password.is_empty() {
                return Err(app.abort_with(MISSING_PASSWORD));
            }
            app.key = app.encryption.unlock(&app.parameters.password);
            if app.key.is_none() {
                return Err(app.abort_with(INCORRECT_PASSWORD));
            }
        }
        sealed
            .open(app.key.as_ref())
            .map_err(|_| app.abort_with(CORRUPT))
    }

    /// Does everything before the first page is created.
    fn initialize(&mut self) -> Result<Start> {
        let mut setup = self.read_data()?;
        let app = &mut self.app;
        let windows = app.system.version;
        let applies = |range: &setup_format::model::VersionRange| fits(windows, range) == Fit::Yes;
        setup.types.retain(|entry| applies(&entry.versions));
        setup
            .dirs
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .files
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .icons
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .ini
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .registry
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .install_delete
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .uninstall_delete
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .run
            .retain(|entry| applies(&entry.conditions.versions));
        setup
            .uninstall_run
            .retain(|entry| applies(&entry.conditions.versions));

        let (language, matched) = language::choose(
            &setup.languages,
            setup.header.language_detection,
            &app.parameters.lang,
            &User,
        );
        app.setup = Rc::new(setup);
        app.set_language(language);

        let setup = app.setup.clone();
        let header = &setup.header;
        let options = header.options;
        app.is_64bit_install_mode = !header.architectures_install_in_64bit_mode.is_empty()
            && app.architecture_matches(&header.architectures_install_in_64bit_mode)?;

        let mut privileges = header.privileges_required;
        let extra = app.override_privileges(&mut privileges)?;
        if !app.parameters.spawned && app.needs_more_rights(privileges) {
            return app.respawn(extra).map(Start::Elsewhere);
        }

        app.start_log(options.contains(HeaderOptions::SETUP_LOGGING))?;
        app.log_start();
        app.needs_restart = options.contains(HeaderOptions::ALWAYS_RESTART);
        app.wizard.needs_password = app.key.is_none() && options.contains(HeaderOptions::PASSWORD);

        app.is_admin_install_mode = app.system.is_admin && privileges != PrivilegesRequired::Lowest;
        app.log(format!(
            "Administrative install mode: {}",
            yes_no(app.is_admin_install_mode)
        ));
        let root = app.install_root().name();
        app.log(format!("Install mode root key: {root}"));
        app.log(format!(
            "64-bit install mode: {}",
            yes_no(app.is_64bit_install_mode)
        ));
        app.configure_redirection_guard();

        self.cx().choose_language(matched)?;
        self.check_system(privileges)?;
        self.app.create_temp_dir()?;
        let mut cx = self.cx();
        cx.start_applications();
        self.start_script()?;

        let mut cx = self.cx();
        cx.app_name = cx.expand(&header.app_name)?;
        cx.app_ver_name = match header.app_ver_name.as_str() {
            "" => {
                let version = cx.expand(&header.app_version)?;
                format!("{} {version}", cx.app_name)
            }
            name => cx.expand(name)?,
        };
        cx.app_mutex = cx.expand(&header.app_mutex)?;
        let setup_mutex = cx.expand(&header.setup_mutex)?;
        let (app_mutex, app_name) = (cx.app_mutex.clone(), cx.app_name.clone());
        cx.wait_for_mutexes(&app_mutex, &app_name)?;
        let title = cx.messages.get("SetupAppTitle").to_owned();
        cx.wait_for_mutexes(&setup_mutex, &title)?;
        crate::files::create_mutexes(&setup_mutex);

        cx.filter_types_and_components()?;
        cx.measure_external_files();
        cx.measure()?;
        Ok(Start::Here)
    }

    /// Checks whether the app can be installed here.
    fn check_system(&mut self, privileges: PrivilegesRequired) -> Result<()> {
        let app = &mut self.app;
        let setup = app.setup.clone();
        let header = &setup.header;
        let is_allowed = app.system.machine.supports(Architecture::X86)
            && (header.architectures_allowed.is_empty()
                || app.architecture_matches(&header.architectures_allowed)?);
        let text = match fits(app.system.version, &header.versions) {
            Fit::ServicePackTooLow if is_allowed => {
                let pack = header.versions.min.nt_service_pack >> 8;
                let arguments = ["Windows", &pack.to_string()];
                app.messages
                    .format("WindowsServicePackRequired", &arguments)
            }
            Fit::Yes if is_allowed => {
                if privileges != PrivilegesRequired::Admin || app.system.is_admin {
                    return Ok(());
                }
                app.messages.get("AdminPrivilegesRequired").to_owned()
            }
            _ => app.messages.get("WindowsVersionNotSupported").to_owned(),
        };
        Err(app.abort_with(&text))
    }

    /// Loads the script, and asks it whether to start.
    fn start_script(&mut self) -> Result<()> {
        let setup = self.app.setup.clone();
        let code = &setup.header.compiled_code;
        if !code.is_empty() {
            self.vm = Some(self.app.load_script(code)?);
        }
        let mut cx = self.cx();
        cx.wizard.needs_password |= cx.has_event("CheckPassword");
        cx.wizard.needs_serial = cx.has_event("CheckSerial");
        let password = cx.parameters.password.clone();
        if cx.wizard.needs_password && !password.is_empty() {
            cx.check_password(&password)?;
        }
        let starts = cx
            .run_boolean_event("InitializeSetup", &[], false, true)
            .inspect_err(|_| cx.app.log("InitializeSetup raised an exception (fatal)."))?;
        if !starts {
            cx.log("InitializeSetup returned False; aborting.");
            return Err(Error::Abort);
        }
        Ok(())
    }

    /// Cleans up. `allows_exit_code` is whether the script may choose the exit code.
    fn finish(&mut self, allows_exit_code: bool) {
        let mut cx = self.cx();
        cx.log("Deinitializing Setup.");
        if allows_exit_code {
            match cx.run_integer_event("GetCustomSetupExitCode", &[], cx.exit_code) {
                Ok(code) => cx.exit_code = code,
                Err(error) => {
                    cx.log("GetCustomSetupExitCode raised an exception.");
                    cx.show_error(&error);
                }
            }
        }
        if let Err(error) = cx.run_event("DeinitializeSetup", &[]) {
            cx.log("DeinitializeSetup raised an exception.");
            cx.show_error(&error);
        }
        self.vm = None;
        let app = &mut self.app;
        for file in std::mem::take(&mut app.delete_files) {
            let _ = files::delete(&file);
        }
        for dir in std::mem::take(&mut app.delete_dirs).iter().rev() {
            let _ = files::remove_dir(dir);
        }
        app.applications = Default::default();
        app.remove_temp_dir();
        if !app.restarts_windows {
            return;
        }
        app.log("Restarting Windows.");
        match &app.parameters.loader {
            // The loader deletes the installer first.
            Some(loader) => {
                Window(loader.window).notify(LOADER_MESSAGE, LOADER_RESTART, 0);
            }
            None => {
                if system::restart().is_err() {
                    let text = app.messages.get("ErrorRestartingComputer").to_owned();
                    let ok = Some(Answer::OK);
                    app.message_box(&text, "", BoxKind::Error, Buttons::OK, ok);
                }
            }
        }
    }
}

impl App {
    /// Prepares a compiled script.
    pub(crate) fn load_script(&mut self, code: &[u8]) -> Result<Vm> {
        let mut vm = Vm::from_bytes(code, self).map_err(|error| Error::from(error.to_string()))?;
        vm.set_code_page(CodePage {
            to_wide: system::ansi_to_wide,
            to_ansi: system::wide_to_ansi,
        });
        vm.run_main(self).map_err(|error| script_error(&error))?;
        Ok(vm)
    }

    /// Uses the texts of a language.
    pub fn set_language(&mut self, index: usize) {
        self.language = index;
        let setup = Rc::make_mut(&mut self.setup);
        let Some(language) = setup.languages.get(index) else {
            return;
        };
        self.right_to_left = language.right_to_left;
        let mut texts = language.messages.clone();
        // Old translations have arrows in the texts of these buttons.
        for (name, mark) in [("ButtonBack", "< "), ("ButtonNext", " >")] {
            if let Some(index) = iss::message_ids::message_index(name)
                && let Some(text) = texts.get_mut(index)
            {
                *text = text.replace(mark, "");
            }
        }
        self.messages = Messages::new(texts);
        for entry in &mut setup.types {
            let name = match entry.kind {
                TypeKind::DefaultFull => "FullInstallation",
                TypeKind::DefaultCompact => "CompactInstallation",
                TypeKind::DefaultCustom => "CustomInstallation",
                TypeKind::User => continue,
            };
            self.messages.get(name).clone_into(&mut entry.description);
        }
        if let Some(loader) = &self.parameters.loader {
            // The loader may still have to say something after the installer.
            Window(loader.window).notify(LOADER_MESSAGE, LOADER_LANGUAGE, index as isize);
        }
    }

    /// Changes the rights that the installer asks for, as the command line or the user wants. Returns the parameter
    /// that tells the choice to another process.
    fn override_privileges(
        &mut self,
        privileges: &mut PrivilegesRequired,
    ) -> Result<Option<&'static str>> {
        let setup = self.setup.clone();
        let header = &setup.header;
        let allowed = header.privileges_overrides;
        if let Some(wanted) = self.parameters.privileges
            && allowed.contains(PrivilegesOverrides::COMMAND_LINE)
        {
            *privileges = wanted;
            return Ok(None);
        }
        if !allowed.contains(PrivilegesOverrides::DIALOG) {
            return Ok(None);
        }
        let (mut for_all, mut for_user) = (false, false);
        if header
            .options
            .contains(HeaderOptions::USE_PREVIOUS_PRIVILEGES)
        {
            let app_id = Cx {
                app: self,
                vm: None,
            }
            .expand(&header.app_id)?;
            let (view, key) = (self.default_view(), key_name(&app_id));
            for_all = key_exists(view, Root::LOCAL_MACHINE, &key);
            for_user = key_exists(view, Root::CURRENT_USER, &key);
        }
        let wants_admin = if for_all != for_user {
            for_all
        } else if self.suppresses_message_boxes {
            return Ok(None);
        } else {
            self.ask_for_privileges(*privileges == PrivilegesRequired::Lowest)?
        };
        *privileges = match wants_admin {
            true => PrivilegesRequired::Admin,
            false => PrivilegesRequired::Lowest,
        };
        Ok(Some(match wants_admin {
            true => "/ALLUSERS",
            false => "/CURRENTUSER",
        }))
    }

    /// Asks whether to install for all users.
    fn ask_for_privileges(&mut self, prefers_user: bool) -> Result<bool> {
        let messages = self.messages.clone();
        let header = &self.setup.header;
        let name = match header.options.contains(HeaderOptions::APP_NAME_HAS_CONSTS) {
            // Constants cannot be expanded yet.
            true => path::change_extension(path::name(&self.original_exe), ""),
            false => header.app_name.clone(),
        };
        let (text, first, second) = match prefers_user {
            true => (
                "PrivilegesRequiredOverrideText2",
                "PrivilegesRequiredOverrideCurrentUserRecommended",
                "PrivilegesRequiredOverrideAllUsers",
            ),
            false => (
                "PrivilegesRequiredOverrideText1",
                "PrivilegesRequiredOverrideAllUsersRecommended",
                "PrivilegesRequiredOverrideCurrentUser",
            ),
        };
        let question = Question {
            instruction: messages.get("PrivilegesRequiredOverrideInstruction"),
            text: &messages.format(text, &[&name]),
            caption: messages.get("PrivilegesRequiredOverrideTitle"),
            kind: BoxKind::Information,
            buttons: Buttons::YES_NO_CANCEL,
            labels: &[messages.get(first), messages.get(second)],
            verification: "",
            right_to_left: false,
        };
        match self.ask(&question, None).0 {
            Answer::YES => Ok(!prefers_user),
            Answer::NO => Ok(prefers_user),
            _ => Err(Error::Abort),
        }
    }

    fn needs_more_rights(&self, privileges: PrivilegesRequired) -> bool {
        !self.system.is_admin
            && match privileges {
                PrivilegesRequired::Admin => true,
                PrivilegesRequired::None => system::can_elevate(),
                PrivilegesRequired::Lowest => false,
            }
    }

    /// Starts the installer again as an administrator, waits for it, and returns its exit code.
    fn respawn(&mut self, extra: Option<&str>) -> Result<i32> {
        let tail = command_tail();
        let tail = match self.parameters.loader {
            Some(_) => crate::command_line::skip_first(&tail),
            None => &tail,
        };
        let extra = extra.map(|extra| format!("{extra} ")).unwrap_or_default();
        let exe = self.original_exe.clone();
        self.run_elevated(&exe, &format!("/SPAWNSM=$0 {extra}{tail}"))
    }

    /// Runs a program of this app as an administrator, waits for it, and returns its exit code.
    pub(crate) fn run_elevated(&self, exe: &str, parameters: &str) -> Result<i32> {
        let exe = system::final_path(exe.as_ref());
        let exe = exe.to_string_lossy();
        if !path::extension(&exe).eq_ignore_ascii_case(".exe") {
            return Err(self.internal_error("Cannot respawn self, not named .exe"));
        }
        let command = Command {
            filename: &exe,
            parameters,
            directory: "",
            wait: Wait::UntilTerminated,
            show: 1,
            hide_console: false,
        };
        match command.open("runas", &mut || {}) {
            Ok(code) => Ok(code as i32),
            Err(ERROR_CANCELLED) => Err(Error::Abort),
            Err(code) => Err(self.windows_error("ShellExecuteEx", code)),
        }
    }

    /// Starts the log of the installer.
    fn start_log(&mut self, wants_log: bool) -> Result<()> {
        let log = match &self.parameters.log {
            LogTo::Default if wants_log => LogTo::Automatic,
            log => log.clone(),
        };
        self.open_log(&log, "Setup")
    }

    /// Starts the log, if there is to be one. `prefix` is the start of its name.
    pub(crate) fn open_log(&mut self, log: &LogTo, prefix: &str) -> Result<()> {
        let result = match log {
            LogTo::Default => return Ok(()),
            LogTo::Automatic => self.log_file.start(prefix),
            LogTo::File(file) => self.log_file.start_at(&path::expand_or_empty(file)),
        };
        result.map_err(|error| {
            let reason = self.io_error("CreateFile", &error);
            format!("Error creating log file:\r\n\r\n{}", reason.text()).into()
        })
    }

    pub(crate) fn log_version(&mut self) {
        self.log(format!(
            "Setup version: {TITLE}, compatible with Inno Setup version {VERSION} (64-bit)"
        ));
    }

    /// Writes what everybody wants to know who reads a log.
    fn log_start(&mut self) {
        self.log_version();
        let exe = self.original_exe.clone();
        self.log(format!("Original Setup EXE: {exe}"));
        self.log(format!("Setup command line: {}", command_tail()));
        self.log_system();
    }

    pub(crate) fn log_system(&mut self) {
        if let Ok(layer) = std::env::var("__COMPAT_LAYER")
            && !layer.is_empty()
        {
            self.log(format!("Compatibility mode: Yes ({layer})"));
        }
        let version = self.system.version;
        let pack = match (version.service_pack >> 8, version.service_pack & 0xff) {
            (0, 0) => String::new(),
            (major, 0) => format!(" SP{major}"),
            (major, minor) => format!(" SP{major}.{minor}"),
        };
        self.log(format!(
            "Windows version: {}.{}.{}{pack}",
            version.major, version.minor, version.build
        ));
        let machine = self.system.machine.clone();
        self.log(format!(
            "Windows architecture: {} (64-bit)",
            machine.processor.name()
        ));
        let names: Vec<&str> = [
            Architecture::X86,
            Architecture::X64,
            Architecture::Arm32,
            Architecture::Arm64,
        ]
        .into_iter()
        .filter(|&architecture| machine.supports(architecture))
        .map(Architecture::name)
        .collect();
        self.log(format!(
            "Machine types supported by system: {}",
            names.join(" ")
        ));
        self.log(match self.system.is_admin {
            true => "User privileges: Administrative",
            false => "User privileges: None",
        });
    }

    pub(crate) fn set_admin_install_mode(&mut self, is_admin: bool) {
        self.is_admin_install_mode = is_admin;
        self.log(format!("Administrative install mode: {}", yes_no(is_admin)));
        let root = self.install_root().name();
        self.log(format!("Install mode root key: {root}"));
    }

    fn configure_redirection_guard(&mut self) {
        let parameters = &self.parameters;
        let is_wanted = parameters.redirection_guard
            || self
                .setup
                .header
                .options
                .contains(HeaderOptions::REDIRECTION_GUARD)
                && !parameters.no_redirection_guard;
        self.enable_redirection_guard(is_wanted);
    }

    /// Makes this process ignore the links of other users, if that is wanted.
    pub(crate) fn enable_redirection_guard(&mut self, is_wanted: bool) {
        let current = match RedirectionGuard::current() {
            Ok(mode) => mode.name(),
            Err(code) => format!(
                "(GetProcessMitigationPolicy failed with error code {})",
                code.0
            ),
        };
        self.log(format!(
            "RedirectionGuard: Initial mode for current process: {current}"
        ));
        if !is_wanted {
            self.log("RedirectionGuard: Not changing mode.");
            return;
        }
        match RedirectionGuard::ENFORCE.activate() {
            Ok(()) => {
                self.is_redirection_guard_enabled = true;
                self.log("RedirectionGuard: Mode changed to Enforce.");
            }
            Err(code) => self.log(format!(
                "RedirectionGuard: Could not change mode to Enforce. (SetProcessMitigationPolicy failed with error code {})",
                code.0
            )),
        }
    }
}

impl Cx<'_> {
    /// Finds the language of the last installation.
    fn previous_language(&mut self) -> Result<Option<usize>> {
        let setup = self.setup.clone();
        let app_id = self.expand(&setup.header.app_id)?;
        if app_id.is_empty() {
            return Ok(None);
        }
        let (view, root) = (self.default_view(), self.install_root());
        let name = Key::open(view, root, &key_name(&app_id), Access::Read)
            .ok()
            .and_then(|key| key.string("Inno Setup: Language"));
        Ok(name.and_then(|name| {
            setup
                .languages
                .iter()
                .position(|language| language.name.eq_ignore_ascii_case(&name))
        }))
    }

    /// Asks for the language, or takes that of the last installation.
    fn choose_language(&mut self, matched: Match) -> Result<()> {
        let setup = self.setup.clone();
        if setup.languages.len() < 2 {
            return Ok(());
        }
        let asks = match (matched, setup.header.show_language_dialog) {
            (Match::None, show) => show != ShowLanguageDialog::No,
            (Match::User, show) => show == ShowLanguageDialog::Yes,
            (Match::CommandLine, _) => false,
        };
        let uses_previous = setup
            .header
            .options
            .contains(HeaderOptions::USE_PREVIOUS_LANGUAGE);
        let previous = match uses_previous && matched != Match::CommandLine {
            true => self.previous_language()?,
            false => None,
        };
        if !asks || self.mode != Mode::Normal {
            if let Some(previous) = previous {
                self.set_language(previous);
            }
            return Ok(());
        }
        let first = previous.unwrap_or(self.language);
        let selected = self.select_language(first).ok_or(Error::Abort)?;
        self.set_language(selected);
        Ok(())
    }

    /// Asks to close the programs with some mutexes, until none of them is there.
    fn wait_for_mutexes(&mut self, mutexes: &str, name: &str) -> Result<()> {
        while crate::files::any_mutex_exists(mutexes) {
            let text = self.messages.format("SetupAppRunningError", &[name]);
            let answer = self.message_box(
                &text,
                "",
                BoxKind::Error,
                Buttons::OK_CANCEL,
                Some(Answer::CANCEL),
            );
            if answer != Answer::OK {
                return Err(Error::Abort);
            }
        }
        Ok(())
    }

    /// Removes the types and components that do not apply.
    fn filter_types_and_components(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let mut types = Vec::new();
        for entry in &setup.types {
            if (entry.languages.is_empty() || self.language_matches(&entry.languages)?)
                && self.check(&entry.check)
            {
                types.push(entry.clone());
            }
        }
        let windows = self.system.version;
        let mut components = Vec::new();
        let mut tree = Tree::default();
        for entry in &setup.components {
            let shows = tree.shows(entry.level, &entry.name, || {
                Ok(fits(windows, &entry.versions) == Fit::Yes
                    && (entry.languages.is_empty() || self.language_matches(&entry.languages)?)
                    && self.check(&entry.check))
            })?;
            if shows {
                components.push(entry.clone());
            }
        }
        let setup = Rc::make_mut(&mut self.app.setup);
        setup.types = types;
        setup.components = components;
        Ok(())
    }

    /// Finds out how large the files are that the installer does not have.
    fn measure_external_files(&mut self) {
        let setup = self.setup.clone();
        for (index, file) in setup.files.iter().enumerate() {
            let skipped = FileOptions::EXTERNAL_SIZE_PRESET
                | FileOptions::DOWNLOAD
                | FileOptions::EXTRACT_ARCHIVE;
            if file.location.is_some() || file.options.intersects(skipped) {
                continue;
            }
            // The path can have constants whose value is not known yet. Then the size stays unknown as well.
            let source = match file.kind {
                FileKind::Uninstaller => Ok(self.self_exe.clone()),
                FileKind::User => {
                    let is_64bit = self.is_64bit(file.bitness);
                    self.expand(&file.source)
                        .and_then(|source| self.redirect(is_64bit, &source))
                }
            };
            if let Ok(source) = source {
                let recurses = file
                    .options
                    .contains(FileOptions::RECURSE_SUB_DIRS_EXTERNAL);
                let size = external_size(&source, "", &excludes(file), recurses);
                Rc::make_mut(&mut self.app.setup).files[index].external_size = size;
            }
        }
    }

    /// Goes through the pages, until the last button is pressed.
    fn run_wizard(&mut self) -> Result<()> {
        if self.mode == Mode::Normal {
            self.open_first_page()?;
            self.wizard.is_visible = true;
            self.publish();
        } else {
            self.go_through_pages()?;
        }
        while !self.wizard.is_done {
            let event = self.ui.wait_event();
            if let Err(error) = self.handle(event) {
                self.show_error(&error);
            }
        }
        Ok(())
    }

    /// Does what the user wants.
    fn handle(&mut self, event: Event) -> Result<()> {
        let toggles = |list: &mut crate::check_list::CheckList, index: usize| {
            if list.items.get(index).is_some_and(|item| item.is_enabled) {
                list.toggle(index);
            }
        };
        match event {
            Event::Next => return self.next(),
            Event::Back => return self.back(),
            Event::Cancel => return self.cancel(),
            Event::LicenseAccepted(accepted) => {
                self.wizard.is_license_accepted = accepted;
                self.update_buttons();
            }
            Event::Password(text) => self.wizard.password = text,
            Event::UserName(text) => {
                self.wizard.user_name = text;
                self.check_serial();
            }
            Event::UserOrganization(text) => {
                self.wizard.user_organization = text;
                self.check_serial();
            }
            Event::UserSerial(text) => {
                self.wizard.user_serial = text;
                self.check_serial();
            }
            Event::Dir(text) => self.wizard.dir = text,
            Event::Group(text) => self.wizard.group = text,
            Event::BrowseDir => {
                let options = self.setup.header.options;
                self.browse_dir(options.contains(HeaderOptions::APPEND_DEFAULT_DIR_NAME));
            }
            Event::BrowseGroup => {
                let options = self.setup.header.options;
                self.browse_group(options.contains(HeaderOptions::APPEND_DEFAULT_GROUP_NAME));
            }
            Event::NoIcons(checked) => self.wizard.no_icons = checked,
            Event::Type(index) => self.change_type(index)?,
            Event::Component(index) => {
                let items = &self.wizard.components.items;
                if items.get(index).is_some_and(|item| item.is_enabled) {
                    self.toggle_component(index)?;
                }
            }
            Event::Task(index) => toggles(&mut self.wizard.tasks, index),
            Event::Run(index) => toggles(&mut self.wizard.run_list, index),
            Event::Preparing(accepts) => self.wizard.preparing.accepts = accepts,
            Event::Restart(restarts) => self.wizard.restarts = restarts,
        }
        self.publish();
        Ok(())
    }

    /// Tells the script how far the installation is.
    fn set_step(&mut self, step: Step, is_fatal: bool) -> Result<()> {
        self.wizard.step = step;
        let Err(error) = self.run_event("CurStepChanged", &[(step as i32).into()]) else {
            return Ok(());
        };
        if is_fatal {
            self.log("CurStepChanged raised an exception (fatal).");
            return Err(error);
        }
        self.log("CurStepChanged raised an exception.");
        self.show_error(&error);
        Ok(())
    }

    /// Writes the choice of the user to the file of `/SAVEINF`.
    fn save_choice(&mut self) {
        let file = self.parameters.save_inf.clone();
        if file.is_empty() {
            return;
        }
        self.log(format!("Saving settings to file: {file}"));
        let choice = self.choice.clone();
        let mut values = vec![
            ("Lang", self.language_name().to_owned()),
            ("Dir", choice.dir),
            ("Group", choice.group),
            ("NoIcons", i32::from(choice.no_icons).to_string()),
        ];
        match choice.setup_type {
            Some(name) => values.extend([
                ("SetupType", name),
                ("Components", iss::text::join_comma_text(&choice.components)),
            ]),
            None => {
                ini::delete_key("Setup", "SetupType", &file);
                ini::delete_key("Setup", "Components", &file);
            }
        }
        values.push(("Tasks", iss::text::join_comma_text(&choice.tasks)));
        let mut failed = None;
        for (key, value) in values {
            if !ini::set("Setup", key, &value, &file) {
                failed = failed.or_else(|| Some(Code::last()));
            }
        }
        if let Some(code) = failed {
            self.log(format!("Failed to save settings ({}).", code.0));
        }
    }

    /// Installs the app, and does what comes right after it. Returns whether to go on to the next page.
    pub(crate) fn start_install(&mut self) -> bool {
        const NEXT_STEP_ERROR: i32 = 3;
        self.try_install().unwrap_or_else(|error| {
            self.show_final_error(&error);
            self.exit_code = NEXT_STEP_ERROR;
            false
        })
    }

    fn try_install(&mut self) -> Result<bool> {
        if !self.validate_dir() || !self.validate_group() {
            return Err(Error::Abort);
        }
        let setup = self.setup.clone();
        let header = &setup.header;
        let (components, deselected_components) = self.selected_components();
        let (tasks, deselected_tasks) = self.selected_tasks();
        let wizard = &self.app.wizard;
        let choice = &mut self.app.choice;
        choice.dir.clone_from(&wizard.dir);
        choice.group.clone_from(&wizard.group);
        choice.no_icons = wizard.no_icons;
        choice.setup_type = wizard
            .type_index
            .map(|index| setup.types[index].name.clone());
        choice.components = components;
        choice.deselected_components = deselected_components;
        choice.tasks = tasks;
        choice.deselected_tasks = deselected_tasks;
        self.save_choice();
        if self.mode == Mode::Silent {
            self.wizard.is_visible = true;
        }
        self.publish();

        self.set_step(Step::Install, true)?;
        let changes_environment = self.evaluate_directive(&header.changes_environment)?;
        let changes_associations = self.evaluate_directive(&header.changes_associations)?;
        if !self.install(changes_environment, changes_associations) {
            return Ok(false);
        }
        self.wizard.cancel_button.is_enabled = false;
        self.publish();
        self.run_programs()?;
        self.restart_applications();
        self.set_step(Step::PostInstall, false)?;
        // The script may have changed more of this.
        if changes_associations {
            setup_win::shell::notify_associations();
        }
        if changes_environment {
            system::refresh_environment();
        }
        if self.mode != Mode::Normal {
            self.wizard.is_visible = false;
            self.publish();
        }
        let answer = yes_no(self.needs_restart);
        self.log(format!("Need to restart Windows? {answer}"));
        self.wizard.asks_for_restart = self.needs_restart && !self.parameters.no_restart;
        self.wizard.finished_label = if self.wizard.asks_for_restart {
            self.message("FinishedRestartLabel")
        } else {
            let label = match self.created_icon {
                true => "FinishedLabel",
                false => "FinishedLabelNoIcons",
            };
            let end = self.messages.get("ClickFinish");
            format!("{}\r\n\r\n{end}", self.message(label))
        };
        if !self.needs_restart {
            self.create_run_list()?;
        }
        Ok(true)
    }

    /// Runs the programs of `[Run]` that belong to the installation.
    fn run_programs(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        if setup.run.is_empty() {
            return Ok(());
        }
        let checks = !self.needs_restart
            && setup
                .header
                .options
                .contains(HeaderOptions::RESTART_IF_NEEDED_BY_RUN);
        let before = checks.then(pending_renames);
        let was_visible = self.wizard.is_visible;
        let result = self.run_each_program(&setup, was_visible);
        if self.wizard.is_visible != was_visible {
            self.wizard.is_visible = was_visible;
            self.publish();
        }
        if before.is_some_and(|before| before != pending_renames()) {
            self.needs_restart = true;
        }
        result
    }

    fn run_each_program(&mut self, setup: &Setup, was_visible: bool) -> Result<()> {
        for entry in &setup.run {
            if entry.options.contains(RunOptions::POST_INSTALL)
                || !self.should_process_run(entry)?
            {
                continue;
            }
            let default = self.messages.get("StatusRunProgram").to_owned();
            let status = match entry.status_msg.as_str() {
                "" => default,
                text => self.expand(text).unwrap_or_else(|error| {
                    self.show_error(&error);
                    default
                }),
            };
            self.set_status(&status);
            let shows = was_visible && !entry.options.contains(RunOptions::HIDE_WIZARD);
            if self.wizard.is_visible != shows {
                self.wizard.is_visible = shows;
                self.publish();
            }
            self.before(&entry.conditions);
            self.run_program(entry);
            self.after(&entry.conditions);
        }
        Ok(())
    }

    /// Runs the programs that the user chose on the last page.
    fn run_chosen_programs(&mut self) {
        let setup = self.setup.clone();
        let mut leaves_program = false;
        for item in self.wizard.run_list.items.clone() {
            let (Some(index), true) = (
                item.entry,
                item.state != crate::check_list::State::Unchecked,
            ) else {
                continue;
            };
            let entry = &setup.run[index];
            self.before(&entry.conditions);
            self.run_program(entry);
            self.after(&entry.conditions);
            leaves_program |= entry.wait == RunWait::NoWait;
        }
        if leaves_program {
            // Otherwise the window below this one would come to the front, instead of that of the program.
            setup_win::messages::wait_for_foreground_loss(1000);
        }
    }

    /// Does what the last button does. `from_preparing` is whether the installation could not start.
    pub(crate) fn finish(&mut self, from_preparing: bool) {
        const PREPARE_FAILED_NEEDS_RESTART: i32 = 8;
        self.wizard.is_visible = false;
        self.publish();
        if !from_preparing && !self.needs_restart {
            self.run_chosen_programs();
        } else {
            if from_preparing {
                self.exit_code = PREPARE_FAILED_NEEDS_RESTART;
            } else if self.parameters.restart_exit_code != 0 {
                self.exit_code = self.parameters.restart_exit_code;
            }
            self.restarts_windows = !self.parameters.no_restart
                && match self.mode {
                    Mode::VerySilent => true,
                    Mode::Normal if from_preparing => self.wizard.preparing.accepts,
                    Mode::Normal => self.wizard.restarts,
                    Mode::Silent => {
                        let text = match from_preparing {
                            true => format!(
                                "{}\r\n\r\n\r\n{}",
                                self.wizard.preparing.failure,
                                self.message("PrepareToInstallNeedsRestart")
                            ),
                            false => self.message("FinishedRestartMessage"),
                        };
                        let (kind, buttons) = (BoxKind::Confirmation, Buttons::YES_NO);
                        self.message_box(&text, "", kind, buttons, Some(Answer::YES)) == Answer::YES
                    }
                };
            if !self.restarts_windows {
                self.log("Will not restart Windows automatically.");
            }
        }
        if let Err(error) = self.set_step(Step::Done, false) {
            self.show_error(&error);
        }
    }
}
