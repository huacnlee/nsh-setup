// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The command line of installers and uninstallers.

use iss::{number::str_to_int, text::split_comma_text};
use setup_format::model::PrivilegesRequired;

use crate::{Error, Result, path};

fn is_space(unit: u16) -> bool {
    (1..=0x20).contains(&unit)
}

/// Returns what follows the program's name on a command line.
pub fn tail(command_line: &[u16]) -> &[u16] {
    let quote = u16::from(b'"');
    let mut quoted = false;
    let name_end = command_line
        .iter()
        .position(|&unit| {
            quoted ^= unit == quote;
            !quoted && is_space(unit)
        })
        .unwrap_or(command_line.len());
    let rest = &command_line[name_end..];
    let start = rest
        .iter()
        .position(|&unit| !is_space(unit))
        .unwrap_or(rest.len());
    &rest[start..]
}

/// Splits a command line: quotes only keep spaces together, and a backslash has no meaning.
pub fn split(tail: &str) -> Vec<String> {
    let mut parameters = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    for c in tail.chars() {
        if c == '"' {
            quoted = !quoted;
            current.get_or_insert_default();
        } else if !quoted && c <= ' ' {
            parameters.extend(current.take());
        } else {
            current.get_or_insert_default().push(c);
        }
    }
    parameters.extend(current);
    parameters
}

/// Returns what is left of a command line after its first parameter.
pub fn skip_first(tail: &str) -> &str {
    let mut quoted = false;
    let end = tail.find(|c: char| {
        quoted ^= c == '"';
        !quoted && c <= ' '
    });
    end.map_or("", |end| tail[end..].trim_start_matches(|c| c <= ' '))
}

/// Splits `/NAME=value` into its name, with the `=`, and its value.
fn split_parameter(parameter: &str) -> (String, &str) {
    match parameter.split_once('=') {
        Some((name, value)) if parameter.starts_with('/') => {
            (format!("{}=", name.to_ascii_lowercase()), value)
        }
        _ => (parameter.to_ascii_lowercase(), ""),
    }
}

/// How much of itself a program shows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// Everything.
    #[default]
    Normal,
    /// Only the progress.
    Silent,
    /// Only errors.
    VerySilent,
}

/// What the loader tells the installer it runs.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Loader {
    /// The window that gets messages.
    pub window: u32,
    /// Where the compiled script is in the file.
    pub data: u64,
    /// Where the installed files are in the file.
    pub files: u64,
    /// The file that the user started.
    pub filename: String,
}

fn parse_loader(value: &str) -> Result<Loader> {
    let mut parts = value.splitn(4, ',');
    let mut next = || {
        parts
            .next()
            .ok_or(Error::from("Error parsing command line: Missing comma"))
    };
    let number = |text: &str| {
        iss::number::str_to_int64(text)
            .and_then(|number| u64::try_from(number).ok())
            .ok_or(Error::from("Error parsing command line: Invalid value"))
    };
    Ok(Loader {
        window: number(next()?)? as u32,
        data: number(next()?)?,
        files: number(next()?)?,
        filename: next()?.to_owned(),
    })
}

/// Whether to write a log, and where to.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum LogTo {
    /// Only when the script asks for it.
    #[default]
    Default,
    /// To a new file in the directory for temporary files.
    Automatic,
    /// To this file.
    File(String),
}

/// The parameters of an installer. The names are those on the command line.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct SetupParameters {
    /// What the loader says, unless the installer was started without one.
    pub loader: Option<Loader>,
    pub log: LogTo,
    pub silent: bool,
    pub very_silent: bool,
    pub no_restart: bool,
    pub close_applications: bool,
    pub no_close_applications: bool,
    pub force_close_applications: bool,
    pub no_force_close_applications: bool,
    pub log_close_applications: bool,
    pub restart_applications: bool,
    pub no_restart_applications: bool,
    pub redirection_guard: bool,
    pub no_redirection_guard: bool,
    pub no_icons: bool,
    pub no_cancel: bool,
    pub no_style: bool,
    pub lang: String,
    pub setup_type: String,
    pub components: Option<Vec<String>>,
    /// The tasks of `/TASKS` or `/MERGETASKS`.
    pub tasks: Vec<String>,
    /// Whether `/TASKS` clears the tasks that would be selected without it.
    pub deselect_all_tasks: bool,
    pub load_inf: String,
    pub save_inf: String,
    pub dir: String,
    pub group: String,
    pub password: String,
    pub restart_exit_code: i32,
    /// Only counts when the installer is silent.
    pub suppress_msg_boxes: bool,
    /// Writes the messages of the uninstaller to a file of their own.
    pub detached_msg: bool,
    /// Set when another installer process started this one. It is what this one needs to find it.
    pub spawned: Option<String>,
    /// `/ALLUSERS` or `/CURRENTUSER`
    pub privileges: Option<PrivilegesRequired>,
    /// All parameters but those that the installer passes to itself.
    pub for_scripts: Vec<String>,
}

fn list(value: &str) -> Vec<String> {
    split_comma_text(&value.replace('/', "\\"))
}

impl SetupParameters {
    /// Reads the parameters behind the program's name.
    pub fn parse(parameters: &[String]) -> Result<Self> {
        let mut this = Self::default();
        let mut parameters = parameters;
        if let [first, rest @ ..] = parameters
            && let (name, value) = split_parameter(first)
            && name == "/sl5="
        {
            this.loader = Some(parse_loader(value)?);
            parameters = rest;
        }
        for parameter in parameters {
            let (name, value) = split_parameter(parameter);
            let value_text = || value.to_owned();
            let mut internal = false;
            match name.as_str() {
                "/log" => this.log = LogTo::Automatic,
                "/log=" if value.is_empty() => this.log = LogTo::Automatic,
                "/log=" => this.log = LogTo::File(value_text()),
                "/silent" => this.silent = true,
                "/verysilent" => this.very_silent = true,
                "/norestart" => this.no_restart = true,
                "/closeapplications" => this.close_applications = true,
                "/nocloseapplications" => this.no_close_applications = true,
                "/forcecloseapplications" => this.force_close_applications = true,
                "/noforcecloseapplications" => this.no_force_close_applications = true,
                "/logcloseapplications" => this.log_close_applications = true,
                "/restartapplications" => this.restart_applications = true,
                "/norestartapplications" => this.no_restart_applications = true,
                "/redirectionguard" => this.redirection_guard = true,
                "/noredirectionguard" => this.no_redirection_guard = true,
                "/noicons" => this.no_icons = true,
                "/nocancel" => this.no_cancel = true,
                "/nostyle" => this.no_style = true,
                "/lang=" => this.lang = value_text(),
                "/type=" => this.setup_type = value_text(),
                "/components=" => this.components = Some(list(value)),
                "/tasks=" => {
                    this.deselect_all_tasks = true;
                    this.tasks = list(value);
                }
                "/mergetasks=" => {
                    this.deselect_all_tasks = false;
                    this.tasks = list(value);
                }
                "/loadinf=" => this.load_inf = path::expand_or_empty(value),
                "/saveinf=" => this.save_inf = path::expand_or_empty(value),
                "/dir=" => this.dir = value_text(),
                "/group=" => this.group = value_text(),
                "/password=" => this.password = value_text(),
                "/restartexitcode=" => {
                    this.restart_exit_code = str_to_int(value).unwrap_or_default();
                }
                "/suppressmsgboxes" => this.suppress_msg_boxes = true,
                "/detachedmsg" => this.detached_msg = true,
                "/spawnsm=" => {
                    internal = true;
                    this.spawned = Some(value.to_uppercase());
                }
                "/debugwnd=" => internal = true,
                "/allusers" => this.privileges = Some(PrivilegesRequired::Admin),
                "/currentuser" => this.privileges = Some(PrivilegesRequired::Lowest),
                _ => {}
            }
            if !internal {
                this.for_scripts.push(parameter.clone());
            }
        }
        Ok(this)
    }

    /// Takes the settings that a file of `/SAVEINF` has. `read` returns the value of a key, if the file has it.
    pub fn apply_inf(&mut self, read: &dyn Fn(&str) -> Option<String>) {
        let text = |key: &str, value: &mut String| {
            if let Some(new) = read(key) {
                *value = new;
            }
        };
        let integer = |key: &str, value: i32| {
            read(key)
                .filter(|text| !text.is_empty())
                .and_then(|text| str_to_int(&text))
                .unwrap_or(value)
        };
        let flag = |key: &str, value: &mut bool| *value = integer(key, i32::from(*value)) != 0;
        text("Lang", &mut self.lang);
        text("Dir", &mut self.dir);
        text("Group", &mut self.group);
        flag("NoIcons", &mut self.no_icons);
        text("SetupType", &mut self.setup_type);
        if let Some(components) = read("Components") {
            self.components = Some(list(&components));
        }
        if let Some(tasks) = read("Tasks") {
            self.deselect_all_tasks = true;
            self.tasks = list(&tasks);
        }
        flag("Silent", &mut self.silent);
        flag("VerySilent", &mut self.very_silent);
        flag("NoRestart", &mut self.no_restart);
        flag("CloseApplications", &mut self.close_applications);
        flag("NoCloseApplications", &mut self.no_close_applications);
        flag("ForceCloseApplications", &mut self.force_close_applications);
        flag(
            "NoForceCloseApplications",
            &mut self.no_force_close_applications,
        );
        flag("LogCloseApplications", &mut self.log_close_applications);
        flag("RestartApplications", &mut self.restart_applications);
        flag("NoRestartApplications", &mut self.no_restart_applications);
        flag("NoCancel", &mut self.no_cancel);
        flag("NoStyle", &mut self.no_style);
        flag("RedirectionGuard", &mut self.redirection_guard);
        flag("NoRedirectionGuard", &mut self.no_redirection_guard);
        text("Password", &mut self.password);
        self.restart_exit_code = integer("RestartExitCode", self.restart_exit_code);
        flag("SuppressMsgBoxes", &mut self.suppress_msg_boxes);
        if let Some(file) = read("SaveInf") {
            self.save_inf = path::expand(&file).unwrap_or(file);
        }
    }

    /// How much the installer shows.
    pub fn mode(&self) -> Mode {
        match (self.very_silent, self.silent) {
            (true, _) => Mode::VerySilent,
            (false, true) => Mode::Silent,
            (false, false) => Mode::Normal,
        }
    }

    /// Whether message boxes that have a default answer are not shown.
    pub fn suppresses_message_boxes(&self) -> bool {
        self.suppress_msg_boxes && self.mode() != Mode::Normal
    }
}

/// The parameters of an uninstaller.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct UninstallParameters {
    pub log: LogTo,
    pub silent: bool,
    pub very_silent: bool,
    pub no_restart: bool,
    pub suppress_msg_boxes: bool,
    pub no_style: bool,
    pub redirection_guard: bool,
    pub no_redirection_guard: bool,
    /// The uninstaller of the app, when this process runs from a copy of it.
    pub second_phase: Option<String>,
    /// The window of the process that started the copy.
    pub first_phase_window: u32,
    /// The window of the process that started the first one with more rights.
    pub initial_window: Option<u32>,
    /// Leaves the files of the uninstaller, for debugging.
    pub keep_files: bool,
    /// All parameters but those that the uninstaller passes to itself.
    pub for_scripts: Vec<String>,
}

impl UninstallParameters {
    /// Reads the parameters behind the program's name.
    pub fn parse(parameters: &[String]) -> Self {
        let mut this = Self::default();
        for parameter in parameters {
            let (name, value) = split_parameter(parameter);
            let mut internal = false;
            match name.as_str() {
                "/log" => this.log = LogTo::Automatic,
                "/log=" if value.is_empty() => this.log = LogTo::Automatic,
                "/log=" => this.log = LogTo::File(value.to_owned()),
                "/silent" => this.silent = true,
                "/verysilent" => this.very_silent = true,
                "/norestart" => this.no_restart = true,
                "/suppressmsgboxes" => this.suppress_msg_boxes = true,
                "/nostyle" => this.no_style = true,
                "/redirectionguard" => this.redirection_guard = true,
                "/noredirectionguard" => this.no_redirection_guard = true,
                "/keepexedatmsg" => this.keep_files = true,
                "/debugwnd=" => internal = true,
                "/initprocwnd=" => {
                    internal = true;
                    this.initial_window = Some(str_to_int(value).unwrap_or_default() as u32);
                }
                "/secondphase=" => {
                    internal = true;
                    this.second_phase = Some(value.to_owned());
                }
                "/firstphasewnd=" => {
                    internal = true;
                    this.first_phase_window = str_to_int(value).unwrap_or_default() as u32;
                }
                _ => {}
            }
            if !internal {
                this.for_scripts.push(parameter.clone());
            }
        }
        this
    }

    /// How much the uninstaller shows.
    pub fn mode(&self) -> Mode {
        match (self.very_silent, self.silent) {
            (true, _) => Mode::VerySilent,
            (false, true) => Mode::Silent,
            (false, false) => Mode::Normal,
        }
    }

    /// Whether message boxes that have a default answer are not shown.
    pub fn suppresses_message_boxes(&self) -> bool {
        self.suppress_msg_boxes && self.mode() != Mode::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> SetupParameters {
        SetupParameters::parse(&split(line)).unwrap()
    }

    #[test]
    fn splits() {
        assert_eq!(split(r#"/DIR="C:\a b\" "" x"#), [r"/DIR=C:\a b\", "", "x"]);
        assert_eq!(skip_first(r#"/SL5="a b"  /X "c d""#), r#"/X "c d""#);
        assert_eq!(skip_first("/SL5=a"), "");
    }

    #[test]
    fn reads_what_the_loader_says() {
        let parameters = parse(r#"/SL5="$1A2B,300,4000,C:\a,b\s.exe" /SILENT /DEBUGWND=1 /X"#);
        assert_eq!(
            parameters.loader,
            Some(Loader {
                window: 0x1a2b,
                data: 300,
                files: 4000,
                filename: r"C:\a,b\s.exe".to_owned()
            })
        );
        assert_eq!(parameters.for_scripts, ["/SILENT", "/X"]);
        for line in ["/SL5=1,2", "/SL5=1,x,3,a", "/SL5=1,-1,3,a"] {
            assert!(SetupParameters::parse(&split(line)).is_err(), "{line}");
        }
    }

    #[test]
    fn reads_lists() {
        let parameters = parse(r#"/COMPONENTS="a/b,!c" /mergetasks=desktop /TASKS="""#);
        assert_eq!(
            parameters.components,
            Some(vec![r"a\b".to_owned(), "!c".to_owned()])
        );
        assert!(parameters.deselect_all_tasks && parameters.tasks.is_empty());
        assert!(parse("/ALLUSERS").privileges == Some(PrivilegesRequired::Admin));
        // Without a value, these are other parameters.
        assert_eq!(
            parse("/DIR /LANG"),
            SetupParameters {
                for_scripts: vec!["/DIR".to_owned(), "/LANG".to_owned()],
                ..Default::default()
            }
        );
    }

    #[test]
    fn suppresses_message_boxes_only_when_silent() {
        assert!(!parse("/SUPPRESSMSGBOXES").suppresses_message_boxes());
        assert!(parse("/SUPPRESSMSGBOXES /SILENT").suppresses_message_boxes());
        assert_eq!(parse("/SILENT /VERYSILENT").mode(), Mode::VerySilent);
    }

    #[test]
    fn applies_a_file() {
        let mut parameters = parse("/DIR=x /NOICONS /TASKS=a");
        parameters.apply_inf(&|key| {
            let value = match key {
                "Dir" => "y",
                "NoIcons" => "0",
                "Silent" => "1",
                "NoRestart" => "yes",
                "Tasks" => "b,c",
                _ => return None,
            };
            Some(value.to_owned())
        });
        assert_eq!(parameters.dir, "y");
        assert!(!parameters.no_icons && parameters.silent && !parameters.no_restart);
        assert_eq!(parameters.tasks, ["b", "c"]);
    }

    #[test]
    fn reads_the_uninstaller_parameters() {
        let line = r#"/SECONDPHASE="C:\a b\u.exe" /FIRSTPHASEWND=$FF /VERYSILENT"#;
        let parameters = UninstallParameters::parse(&split(line));
        assert_eq!(parameters.second_phase.as_deref(), Some(r"C:\a b\u.exe"));
        assert_eq!(parameters.first_phase_window, 0xff);
        assert_eq!(parameters.for_scripts, ["/VERYSILENT"]);
    }
}
