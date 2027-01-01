// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The state of a running installer or uninstaller.

use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
    rc::Rc,
};

use pascal_script::vm::Vm;
use setup_format::{
    crypto::{EncryptionHeader, Key},
    model::{Bitness, Setup},
};
use setup_win::{
    Code,
    dialogs::{Answer, Buttons, Kind},
    registry::{Root, View},
    spawn::{self, Client},
};

use crate::{
    Error, IS_64BIT, Result,
    applications::Applications,
    command_line::{Mode, SetupParameters},
    download::Login,
    forms::SharedForms,
    log::Log,
    messages::Messages,
    path,
    redirect::Target,
    system::System,
    ui::Question,
    wizard::{Sizes, Wizard},
};

/// What the user chose, or what was chosen for them.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// The directory of the app.
    pub dir: String,
    /// The name of the folder in the Start menu.
    pub group: String,
    /// Whether to create no folder in the Start menu.
    pub no_icons: bool,
    /// The name of the setup type, when there are types.
    pub setup_type: Option<String>,
    /// The names of the selected components.
    pub components: Vec<String>,
    /// The names of the other components.
    pub deselected_components: Vec<String>,
    /// The names of the selected tasks.
    pub tasks: Vec<String>,
    /// The names of the other tasks.
    pub deselected_tasks: Vec<String>,
    /// The name that the user entered.
    pub user_name: String,
    /// The organization that the user entered.
    pub user_organization: String,
    /// The serial number that the user entered.
    pub user_serial: String,
}

/// What an uninstaller knows about the installation.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    /// The directory of the app.
    pub app: String,
    /// The path of the folder in the Start menu.
    pub group: String,
    /// The name of that folder.
    pub group_name: String,
    /// The name of the language.
    pub language: String,
}

/// Everything that an installer or uninstaller knows, but the script.
pub struct App {
    /// Whether this is the uninstaller.
    pub is_uninstaller: bool,
    /// The title of the uninstaller, as soon as the name of the app is known.
    pub uninstaller_title: String,
    /// The parameters that the script of the uninstaller sees.
    pub uninstaller_parameters: Vec<String>,
    /// The compiled script. An uninstaller only has its custom messages.
    pub setup: Rc<Setup>,
    /// How the files are encrypted.
    pub encryption: EncryptionHeader,
    /// The key of the files, once the password is known.
    pub key: Option<Key>,
    /// The command line of an installer.
    pub parameters: SetupParameters,
    /// How much the program shows.
    pub mode: Mode,
    /// Whether message boxes with a default answer are not shown.
    pub suppresses_message_boxes: bool,
    /// The process that runs programs as the original user, if that is another one.
    pub original_user: Option<Rc<Client>>,
    /// The window.
    pub ui: SharedForms,
    /// The log file.
    pub log_file: Log,
    /// The texts of the active language.
    pub messages: Messages,
    /// The number of the active language.
    pub language: usize,
    /// Whether the texts are written from right to left.
    pub right_to_left: bool,
    /// The computer.
    pub system: System,
    /// The file that this process runs from.
    pub self_exe: String,
    /// The file that the user started.
    pub original_exe: String,
    /// The directory for temporary files of this run.
    pub temp_dir: String,
    /// Whether to install for all users.
    pub is_admin_install_mode: bool,
    /// Whether to install as a 64-bit program does.
    pub is_64bit_install_mode: bool,
    /// What the user chose.
    pub choice: Choice,
    /// What was installed, for an uninstaller.
    pub installed: Installed,
    /// `AppName` without constants.
    pub app_name: String,
    /// `AppVerName` without constants.
    pub app_ver_name: String,
    /// `AppMutex` without constants.
    pub app_mutex: String,
    /// Whether this process does not follow links that other users made.
    pub is_redirection_guard_enabled: bool,
    /// The programs that use files of the app.
    pub applications: Applications,
    /// The pages of the installer.
    pub wizard: Wizard,
    /// How much space the app takes.
    pub sizes: Sizes,
    /// The uninstaller of the app.
    pub uninstall_exe: String,
    /// The `DestName` and `Source` of the file whose functions of the script run.
    pub current_file: (String, String),
    /// What the script has open.
    pub code: crate::code::State,
    /// Whether Windows has to be restarted.
    pub needs_restart: bool,
    /// Whether to restart it at the end.
    pub restarts_windows: bool,
    /// Whether a shortcut was created.
    pub created_icon: bool,
    /// Files to delete at the end.
    pub delete_files: Vec<String>,
    /// What is known about archives.
    pub archives: crate::archive::Archives,
    /// The user for downloads of the script.
    pub download_login: Login,
    /// Whether the window reacts while something is downloaded or extracted for the script.
    pub processes_messages: bool,
    /// Directories to remove at the end.
    pub delete_dirs: Vec<String>,
    /// Whether the user cancelled while files were installed.
    pub cancelled: bool,
    /// The code that the process ends with.
    pub exit_code: i32,
    /// How many bytes and other steps are done.
    pub done: i64,
    /// How often `done` is halved for the progress bar.
    pub progress_shift: u32,
    /// The end of the progress bar.
    pub progress_maximum: u32,
    pub(crate) code_constants_disabled: u32,
    pub(crate) shell_folders: HashMap<(bool, &'static str), String>,
    pub(crate) reader: crate::extract::Reader,
}

/// A 32-bit or 64-bit program, as logs name it.
pub(crate) fn bits(is_64bit: bool) -> &'static str {
    match is_64bit {
        true => "64-bit",
        false => "32-bit",
    }
}

pub(crate) fn yes_no(value: bool) -> &'static str {
    match value {
        true => "Yes",
        false => "No",
    }
}

fn answer_name(answer: Answer) -> String {
    let name = match answer.0 {
        1 => "OK",
        2 => "Cancel",
        3 => "Abort",
        4 => "Retry",
        5 => "Ignore",
        6 => "Yes",
        7 => "No",
        10 => "Try Again",
        11 => "Continue",
        other => return other.to_string(),
    };
    name.to_owned()
}

fn buttons_name(buttons: Buttons) -> String {
    let name = match buttons.kind().0 {
        0 => "OK",
        1 => "OK/Cancel",
        2 => "Abort/Retry/Ignore",
        3 => "Yes/No/Cancel",
        4 => "Yes/No",
        5 => "Retry/Cancel",
        6 => "Cancel/Try Again/Continue",
        other => return other.to_string(),
    };
    name.to_owned()
}

impl App {
    /// Starts with nothing but the computer and the window.
    pub fn new(system: System, ui: SharedForms) -> Self {
        let self_exe = std::env::current_exe()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            is_uninstaller: false,
            uninstaller_title: String::new(),
            uninstaller_parameters: Vec::new(),
            setup: Rc::default(),
            encryption: EncryptionHeader::default(),
            key: None,
            parameters: SetupParameters::default(),
            mode: Mode::Normal,
            suppresses_message_boxes: false,
            original_user: None,
            ui: ui,
            log_file: Log::default(),
            messages: Messages::default(),
            language: 0,
            right_to_left: false,
            system,
            original_exe: self_exe.clone(),
            self_exe,
            temp_dir: String::new(),
            is_admin_install_mode: false,
            is_64bit_install_mode: false,
            choice: Choice::default(),
            installed: Installed::default(),
            app_name: String::new(),
            app_ver_name: String::new(),
            app_mutex: String::new(),
            is_redirection_guard_enabled: false,
            applications: Applications::default(),
            wizard: Wizard::default(),
            sizes: Sizes::default(),
            uninstall_exe: String::new(),
            current_file: Default::default(),
            code: Default::default(),
            needs_restart: false,
            restarts_windows: false,
            created_icon: false,
            delete_files: Vec::new(),
            archives: Default::default(),
            download_login: Login::default(),
            processes_messages: false,
            delete_dirs: Vec::new(),
            cancelled: false,
            exit_code: 0,
            done: 0,
            progress_shift: 0,
            progress_maximum: 0,
            code_constants_disabled: 0,
            shell_folders: HashMap::new(),
            reader: Default::default(),
        }
    }

    /// Adds a text to the log.
    pub fn log(&mut self, text: impl AsRef<str>) {
        self.log_file.write(text.as_ref());
    }

    /// Adds a text with an error of Windows to the log.
    pub fn log_error(&mut self, text: &str, code: Code) {
        self.log(format!("{text} (Error code: {})", code.0));
    }

    /// Makes an error of something that must not happen.
    pub fn internal_error(&self, what: impl AsRef<str>) -> Error {
        self.messages.internal_error(what.as_ref())
    }

    /// Makes an error of a function of Windows that failed.
    pub fn windows_error(&self, function: &str, code: Code) -> Error {
        self.messages
            .function_failed(function, code.0, &code.describe())
    }

    /// Makes an error of starting programs through another process.
    pub fn spawn_error(&self, error: spawn::Error) -> Error {
        match error {
            spawn::Error::Cancelled => Error::Abort,
            spawn::Error::Internal(text) => self.internal_error(text),
            spawn::Error::Windows(function, code) => self.windows_error(function, code),
        }
    }

    /// The text of an error with its number: `text`, then what Windows says.
    pub fn last_error(&self, text: &str, code: Code) -> Error {
        self.messages.error(
            "LastErrorMessage",
            &[text, &code.0.to_string(), &code.describe()],
        )
    }

    /// The view of the registry of entries that name no other.
    pub fn default_view(&self) -> View {
        View::of(self.is_64bit_install_mode)
    }

    /// The root key of the uninstall entry, and what `HKA` stands for.
    pub fn install_root(&self) -> Root {
        match self.is_admin_install_mode {
            true => Root::LOCAL_MACHINE,
            false => Root::CURRENT_USER,
        }
    }

    /// Whether an entry is for 64-bit programs.
    pub fn is_64bit(&self, bitness: Bitness) -> Result<bool> {
        let is_64bit = match bitness {
            Bitness::InstallDefault => self.is_64bit_install_mode,
            Bitness::Bit32 => false,
            Bitness::Bit64 => true,
            Bitness::Native => self.system.is_64bit(),
            Bitness::CurrentProcess => IS_64BIT,
        };
        match is_64bit && !self.system.is_64bit() {
            true => Err(self.internal_error("Cannot process 64-bit entry on 32-bit Windows")),
            false => Ok(is_64bit),
        }
    }

    /// The path that this process uses for a file of an entry.
    pub fn redirect(&self, is_64bit: bool, path: &str) -> Result<String> {
        self.system
            .redirection
            .apply(is_64bit, path, Target::Current)
    }

    /// The path that this process uses for a file of an entry with the default bitness.
    pub fn redirect_default(&self, path: &str) -> Result<String> {
        self.redirect(self.is_64bit_install_mode, path)
    }

    /// The title of message boxes without another one.
    pub fn title(&self) -> &str {
        if !self.uninstaller_title.is_empty() {
            return &self.uninstaller_title;
        }
        let (name, default) = match self.is_uninstaller {
            true => ("UninstallAppTitle", "Uninstall"),
            false => ("SetupAppTitle", "Setup"),
        };
        match self.messages.get(name) {
            "" => default,
            title => title,
        }
    }

    /// Asks a question. With a default answer, the box can be suppressed.
    pub fn ask(&mut self, question: &Question<'_>, default: Option<Answer>) -> (Answer, bool) {
        let buttons = buttons_name(question.buttons);
        let text = question.text;
        if let (true, Some(default)) = (self.suppresses_message_boxes, default) {
            self.log(format!(
                "Defaulting to {} for suppressed message box ({buttons}):\r\n{text}",
                answer_name(default)
            ));
            return (default, false);
        }
        self.log_message_box(question.buttons, text);
        let title = self.title().to_owned();
        let question = Question {
            caption: match question.caption {
                "" => &title,
                caption => caption,
            },
            right_to_left: self.right_to_left,
            ..question.clone()
        };
        let (answer, checked) = self.ui.ask(&question);
        match (answer, question.instruction) {
            (Answer::FAILED, "") => self.log("MsgBox failed."),
            (Answer::FAILED, _) => self.log("TaskDialogMsgBox failed."),
            _ => self.log(format!("User chose {}.", answer_name(answer))),
        }
        if !question.verification.is_empty() && answer != Answer::FAILED {
            self.log(format!(
                "User chose {} for the verification.",
                yes_no(checked)
            ));
        }
        (answer, checked)
    }

    /// Logs that a message box is shown.
    pub fn log_message_box(&mut self, buttons: Buttons, text: &str) {
        self.log(format!(
            "Message box ({}):\r\n{text}",
            buttons_name(buttons)
        ));
    }

    /// Shows a plain message box.
    pub fn message_box(
        &mut self,
        text: &str,
        caption: &str,
        kind: Kind,
        buttons: Buttons,
        default: Option<Answer>,
    ) -> Answer {
        let question = Question {
            instruction: "",
            text,
            caption,
            kind,
            buttons,
            labels: &[],
            verification: "",
            right_to_left: false,
            shield: Answer::FAILED,
        };
        self.ask(&question, default).0
    }

    /// Shows an error that ends the program, and returns the wish to stop.
    pub fn abort_with(&mut self, text: &str) -> Error {
        self.message_box(text, "", Kind::CriticalError, Buttons::OK, Some(Answer::OK));
        Error::Abort
    }

    /// Shows the text of an error.
    pub fn show_error_text(&mut self, text: &str) {
        self.log("Exception message:");
        self.message_box(text, "", Kind::CriticalError, Buttons::OK, Some(Answer::OK));
    }

    /// Shows an error that does not stop anything.
    pub fn show_error(&mut self, error: &Error) {
        if let Error::Message(text) = error {
            self.show_error_text(&crate::delphi::add_period(text));
        }
    }

    /// Shows an error that stopped something.
    pub fn show_final_error(&mut self, error: &Error) {
        match error {
            Error::Abort => self.log("Caught EAbort exception."),
            Error::Message(text) => self.show_error_text(&crate::delphi::add_period(text)),
        }
    }

    /// Asks whether to try again. Returns true to ignore the problem, and false to try again.
    pub fn ignore_or_retry(&mut self, text: &str, labels: [&str; 3]) -> Result<bool> {
        let messages = self.messages.clone();
        let labels = labels.map(|name| messages.get(name));
        let question = Question {
            instruction: messages.get("AbortRetryIgnoreSelectAction"),
            text,
            caption: "",
            kind: Kind::Error,
            buttons: Buttons::ABORT_RETRY_IGNORE,
            labels: &labels,
            verification: "",
            right_to_left: false,
            shield: Answer::FAILED,
        };
        match self.ask(&question, Some(Answer::ABORT)).0 {
            Answer::RETRY => Ok(false),
            Answer::IGNORE => Ok(true),
            Answer::ABORT => Err(Error::Abort),
            _ => {
                self.log("LoggedTaskDialogMsgBox returned an unexpected value. Assuming Abort.");
                Err(Error::Abort)
            }
        }
    }

    /// Like [`ignore_or_retry`](Self::ignore_or_retry) with the usual buttons.
    pub fn ignore_or_retry_error(&mut self, text: &str) -> Result<bool> {
        self.ignore_or_retry(text, RETRY_IGNORE_CANCEL)
    }

    /// Shows what is being done, and no file.
    pub fn set_status(&mut self, message: &str) {
        let mut forms = self.ui.change();
        forms.set_status(message);
        forms.set_filename("");
    }

    /// Creates the directory for temporary files.
    pub fn create_temp_dir(&mut self) -> Result<()> {
        let created = setup_win::temp::create_directory(".tmp", self.system.is_admin)
            .map_err(|code| self.last_error(self.messages.get("LdrCannotCreateTemp"), code))?;
        let kind = if created.protected { "protected " } else { "" };
        self.log(format!(
            "Created {kind}temporary directory: {}",
            created.path
        ));
        self.temp_dir = created.path;
        // Libraries that a script puts next to its files must not be used by the installer itself.
        let own = path::combine(&self.temp_dir, "_isetup");
        setup_win::files::create_dir(&own).map_err(|code| {
            self.last_error(&self.messages.format("ErrorCreatingDir", &[&own]), code)
        })
    }

    /// Deletes the directory for temporary files.
    pub fn remove_temp_dir(&mut self) {
        if self.temp_dir.is_empty() {
            return;
        }
        let directory = std::mem::take(&mut self.temp_dir);
        let start = std::time::Instant::now();
        let mut deleter = crate::files::Tree {
            is_dir: true,
            strip_read_only: true,
            delete_files: true,
            delete_subdirs: true,
            break_on_error: false,
            remove: &mut |path, is_dir| {
                if is_dir {
                    return setup_win::files::remove_dir(path).is_ok();
                }
                // Windows may keep a program for a moment after its end.
                loop {
                    match setup_win::files::delete(path) {
                        Ok(()) => break true,
                        Err(Code(2 | 3)) => break false,
                        Err(_) if start.elapsed().as_secs() < 2 => setup_win::messages::sleep(50),
                        Err(_) => break false,
                    }
                }
            },
        };
        self.archives.unload_library();
        if !deleter.delete(&directory) {
            self.log(format!("Failed to remove temporary directory: {directory}"));
        }
    }
}

/// The names of the usual buttons for [`App::ignore_or_retry`].
pub const RETRY_IGNORE_CANCEL: [&str; 3] = [
    "AbortRetryIgnoreRetry",
    "AbortRetryIgnoreIgnore",
    "AbortRetryIgnoreCancel",
];
/// The names of the buttons for a file that should not be skipped.
pub const RETRY_SKIP_CANCEL: [&str; 3] = [
    "AbortRetryIgnoreRetry",
    "FileAbortRetryIgnoreSkipNotRecommended",
    "AbortRetryIgnoreCancel",
];

/// The state together with the script, whose functions may change the state while they run.
pub struct Cx<'a> {
    /// The state.
    pub app: &'a mut App,
    /// The script, if there is one.
    pub vm: Option<&'a mut Vm>,
}

impl Deref for Cx<'_> {
    type Target = App;

    fn deref(&self) -> &App {
        self.app
    }
}

impl DerefMut for Cx<'_> {
    fn deref_mut(&mut self) -> &mut App {
        self.app
    }
}

impl Cx<'_> {
    /// Sets how much is done.
    pub fn set_done(&mut self, done: i64) -> Result<()> {
        self.done = done;
        let position = (done.max(0) >> self.progress_shift) as u32;
        let maximum = self.progress_maximum;
        self.ui.change().set_progress(position, maximum);
        if self.has_event("CurInstallProgressChanged") {
            let arguments = [(position as i32).into(), (maximum as i32).into()];
            if let Err(error) = self.run_event("CurInstallProgressChanged", &arguments) {
                self.log("CurInstallProgressChanged raised an exception.");
                self.show_error(&error);
            }
        }
        Ok(())
    }

    /// Lets the window do its work. Fails when the user cancelled the installation.
    pub fn process_events(&mut self) -> Result<()> {
        if self.ui.process_events()
            && !self.cancelled
            && self.can_cancel_installation()
            && self.confirm_cancel(true)?
        {
            self.cancelled = true;
        }
        match self.cancelled {
            true => Err(Error::Abort),
            false => Ok(()),
        }
    }

    /// Adds to what is done.
    pub fn add_done(&mut self, added: i64) -> Result<()> {
        self.set_done(self.done.saturating_add(added))
    }
}
