// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What the program does, in order.

use std::{
    env,
    fs::{self, File},
    io::{BufReader, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use iss::message_ids::message_index;
use setup_format::{
    data::Sealed,
    language,
    model::{HeaderOptions, Language, Setup},
    program::{TABLE_RESOURCE_NAME, TABLE_RESOURCE_TYPE, Table, read_program},
};
use setup_win::{
    Code,
    dialogs::{self, Answer, Buttons, Kind},
    messages, system as win, temp,
    text::wide,
};

use crate::{
    arguments::{self, Arguments},
    help,
    system::{self, Request, Window},
};

// Setup returns the same exit codes.
const FAILED_TO_INITIALIZE: i32 = 1;
const CANCELLED_BEFORE_INSTALL: i32 = 2;

const CORRUPT: &str = "The setup files are corrupted. Please obtain a new copy of the program.";
const MISSING_PASSWORD: &str =
    "Please specify the password using the /PASSWORD= command-line parameter.";
const INCORRECT_PASSWORD: &str = "The password you specified is not correct. Please try again.";

/// The texts of the active language.
struct Texts<'a>(Option<&'a Language>);

impl Texts<'_> {
    fn get(&self, name: &str) -> &str {
        message_index(name)
            .and_then(|index| self.0?.messages.get(index))
            .map_or("", String::as_str)
    }

    fn caption(&self) -> &str {
        match self.0 {
            Some(_) => self.get("SetupAppTitle"),
            None => "Setup",
        }
    }

    /// Describes an error of Windows.
    fn failure(&self, name: &str, code: Code) -> String {
        self.get("LastErrorMessage")
            .replace("%1", self.get(name))
            .replace("%2", &code.0.to_string())
            .replace("%3", &code.describe())
    }
}

fn show(text: &str, caption: &str, kind: Kind, buttons: Buttons) -> Answer {
    dialogs::message(
        messages::Window::default(),
        text,
        caption,
        kind,
        buttons,
        false,
    )
}

/// Runs the loader, and returns its exit code.
pub(crate) fn run() -> i32 {
    let command_line = win::command_line();
    let tail = arguments::tail(&command_line);
    let arguments = Arguments::parse(&String::from_utf16_lossy(tail));
    let mut exit_code = FAILED_TO_INITIALIZE;
    let mut setup = Setup::default();
    let mut active = None;
    let result = open(&arguments, &mut setup).and_then(|(file, path, table)| {
        let (index, _) = language::choose(
            &setup.languages,
            setup.header.language_detection,
            &arguments.language,
            &win::User,
        );
        active = Some(index);
        start(
            &arguments,
            tail,
            &setup,
            &mut active,
            (file, &path, table),
            &mut exit_code,
        )
    });
    let texts = Texts(active.and_then(|index| setup.languages.get(index)));
    match result {
        Ok(true) if win::restart().is_err() && !arguments.suppress_message_boxes => {
            show(
                texts.get("ErrorRestartingComputer"),
                texts.caption(),
                Kind::Error,
                Buttons(Buttons::OK.0 | Buttons::SET_FOREGROUND),
            );
        }
        Err(error) if !arguments.suppress_message_boxes => {
            show(&error, texts.caption(), Kind::CriticalError, Buttons::OK);
        }
        _ => {}
    }
    exit_code
}

/// Opens the installer and reads its settings.
fn open(arguments: &Arguments, setup: &mut Setup) -> Result<(File, PathBuf, Table), String> {
    let path = env::current_exe().map_err(|error| error.to_string())?;
    let corrupt = |_| CORRUPT.to_owned();
    let mut file = File::open(&path).map_err(|error| error.to_string())?;
    let table = win::resource(TABLE_RESOURCE_TYPE, TABLE_RESOURCE_NAME)
        .and_then(Table::from_bytes)
        .ok_or(CORRUPT)?;
    if file.metadata().map_err(corrupt)?.len() < table.total_size {
        return Err(CORRUPT.to_owned());
    }
    file.seek(SeekFrom::Start(table.data)).map_err(corrupt)?;
    let sealed = Sealed::read(&mut BufReader::new(&file)).map_err(corrupt)?;
    let key = if sealed.needs_key() {
        if arguments.password.is_empty() {
            return Err(MISSING_PASSWORD.to_owned());
        }
        Some(
            sealed
                .encryption
                .unlock(&arguments.password)
                .ok_or(INCORRECT_PASSWORD)?,
        )
    } else {
        None
    };
    *setup = sealed.open(key.as_ref()).map_err(corrupt)?;
    Ok((file, path, table))
}

/// Shows the help, or runs Setup. Returns whether Setup wants the computer to restart.
fn start(
    arguments: &Arguments,
    tail: &[u16],
    setup: &Setup,
    active: &mut Option<usize>,
    (mut file, path, table): (File, &Path, Table),
    exit_code: &mut i32,
) -> Result<bool, String> {
    let texts = Texts(active.and_then(|index| setup.languages.get(index)));
    let ask = |text: &str, kind, buttons| show(text, texts.caption(), kind, buttons);
    if arguments.help {
        let text = help::basic(&setup.header, texts.get("HelpTextNote"));
        if ask(&text, Kind::CriticalError, Buttons::YES_NO) == Answer::YES {
            ask(help::ADVANCED, Kind::CriticalError, Buttons::OK);
        }
        *exit_code = 0;
        return Ok(false);
    }
    if !arguments.no_startup_prompt
        && !setup
            .header
            .options
            .contains(HeaderOptions::DISABLE_STARTUP_PROMPT)
    {
        let text = texts
            .get("SetupLdrStartupMessage")
            .replace("%1", &setup.header.app_name);
        if ask(&text, Kind::Confirmation, Buttons::YES_NO) != Answer::YES {
            *exit_code = CANCELLED_BEFORE_INSTALL;
            return Ok(false);
        }
    }

    let cannot_create = |error: Code| texts.failure("LdrCannotCreateTemp", error);
    let mut temporary = Temporary {
        directory: temp::create_directory(".tmp", win::is_admin())
            .map_err(cannot_create)?
            .path
            .into(),
        program: None,
    };
    file.seek(SeekFrom::Start(table.program))
        .map_err(|_| CORRUPT)?;
    let program = read_program(&mut BufReader::new(&file), &table).map_err(|_| {
        match texts.get("SetupFileCorrupt") {
            "" => CORRUPT.to_owned(),
            text => text.to_owned(),
        }
    })?;
    drop(file);
    let name = path.with_extension("tmp");
    let name = temporary
        .directory
        .join(name.file_name().unwrap_or("Setup.tmp".as_ref()));
    temporary.program = Some(name.clone());
    File::create(&name)
        .and_then(|mut out| out.write_all(&program))
        .map_err(|error| cannot_create(error.into()))?;
    drop(program);

    let window = Window::create();
    // Setup gets the paths without redirections, which its own protection against them would refuse.
    let mut command: Vec<u16> = format!("\"{}\" ", name.display()).encode_utf16().collect();
    command.extend(
        format!(
            "/SL5=\"${:x},{},{},",
            window.handle(),
            table.data,
            table.files
        )
        .encode_utf16(),
    );
    command.extend(wide(win::final_path(path)));
    command.extend("\" ".encode_utf16());
    command.extend(tail);
    let directory = env::current_dir()
        .map(|directory| win::final_path(&directory))
        .unwrap_or_default();
    *exit_code = system::run_and_wait(command, &directory)
        .map_err(|error| texts.failure("LdrCannotExecTemp", error.into()))?;
    let Request { restart, language } = window.request();
    if let Some(index) = language.filter(|index| *index < setup.languages.len()) {
        *active = Some(index);
    }
    Ok(restart)
}

/// The unpacked Setup program, which goes when the loader ends.
struct Temporary {
    directory: PathBuf,
    program: Option<PathBuf>,
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if let Some(program) = &self.program {
            // Windows may keep the file locked for a moment after the program ended.
            temp::delete_with_retries(&program.to_string_lossy());
        }
        // What is left in the temporary directory is not worth a message.
        let _ = fs::remove_dir(&self.directory);
    }
}
