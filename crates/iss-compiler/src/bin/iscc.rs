// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The command-line compiler, which takes the parameters of Inno Setup's `ISCC`.

use std::{
    io::{self, IsTerminal, Read, Write},
    path::Path,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use iss_compiler::{CompileError, Host, Options, Progress, SignTool, compile, decode_script_file};

const NEW_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The version of Inno Setup that the compiler is compatible with.
const ENGINE_VERSION: &str = "7.2.0";

const USAGE: &str = include_str!("usage.txt");

/// Whether Ctrl+C was pressed.
static ABORT: AtomicBool = AtomicBool::new(false);

/// What the command line asks for.
struct CommandLine {
    script: String,
    definitions: String,
    include_dirs: String,
    include_files: String,
    inline_start: String,
    inline_end: String,
    verbose: i32,
    options: u32,
    parser_options: u32,
    output: Option<bool>,
    output_dir: String,
    output_filename: String,
    sign_tools: Vec<String>,
    quiet: bool,
    show_progress: bool,
    jsonl: bool,
    preprocess: bool,
    no_ide_sign_tools: bool,
    no_compression: bool,
    no_signing: bool,
    no_sign_check: bool,
}

/// Why the command line leads to no compile.
#[derive(Debug, Eq, PartialEq)]
enum Stop {
    Error(String),
    MissingScript,
    Help,
    Version,
}

fn bit(letter: char) -> u32 {
    1 << (letter.to_ascii_lowercase() as u32 - u32::from('a'))
}

fn letters(set: u32) -> String {
    ('a'..='z')
        .filter(|letter| set & bit(*letter) != 0)
        .collect()
}

fn is_param(arg: &str) -> bool {
    // Where paths start with a slash, a script does as well.
    let is_file = !cfg!(windows) && arg.starts_with('/') && Path::new(arg).is_file();
    arg.len() >= 2 && arg.starts_with(['/', '-']) && !is_file
}

/// The value of an option such as `/Odir` or `--output-dir=dir`.
fn value<'a>(arg: &'a str, short: &str, long: &str) -> Option<&'a str> {
    if is_param(arg)
        && let Some(name) = arg.get(1..=short.len())
        && name.eq_ignore_ascii_case(short)
    {
        return arg.get(1 + short.len()..);
    }
    if long.is_empty() {
        None
    } else {
        arg.strip_prefix("--")?
            .strip_prefix(long)?
            .strip_prefix('=')
    }
}

/// Whether an argument is an option without a value, such as `/Q` or `--quiet`.
fn is_flag(arg: &str, short: &str, long: &str) -> bool {
    is_param(arg) && arg[1..].eq_ignore_ascii_case(short) || arg.strip_prefix("--") == Some(long)
}

/// Refuses a long option with a single dash, which would be taken for a short one with an odd value.
fn check_dashes(arg: &str) -> Result<(), Stop> {
    const LONG: [&str; 10] = [
        "output-filename",
        "output-dir",
        "output",
        "signtool",
        "include-dirs",
        "inline-start",
        "inline-end",
        "include",
        "define",
        "verbose",
    ];
    if !is_param(arg) || arg.starts_with("--") {
        return Ok(());
    }
    match arg[1..].split_once('=') {
        Some((name, value)) if LONG.iter().any(|long| name.eq_ignore_ascii_case(long)) => {
            let name = name.to_ascii_lowercase();
            Err(Stop::Error(format!(
                "Invalid option: {arg} (did you mean --{name}={value}?)"
            )))
        }
        _ => Ok(()),
    }
}

/// Reads the options of the form `/$c-` or `/Pu+` into a set of letters.
fn read_letters(args: &[String], symbol: char, set: &mut u32) -> Result<(), Stop> {
    for arg in args.iter().filter(|arg| is_param(arg)) {
        let mut chars = arg.chars().skip(1);
        if !chars
            .next()
            .is_some_and(|c| c.eq_ignore_ascii_case(&symbol))
        {
            continue;
        }
        match (chars.next(), chars.next(), chars.next()) {
            (Some(letter), Some('+'), None) if letter.is_ascii_alphabetic() => *set |= bit(letter),
            (Some(letter), Some('-'), None) if letter.is_ascii_alphabetic() => *set &= !bit(letter),
            _ => return Err(Stop::Error(format!("Invalid option: {arg}"))),
        }
    }
    Ok(())
}

impl CommandLine {
    fn new(include_dir: String) -> Self {
        Self {
            script: String::new(),
            definitions: "ISCC_INVOKED\u{1}ISPPCC_INVOKED\u{1}".to_owned(),
            include_dirs: include_dir,
            include_files: String::new(),
            inline_start: "{#".to_owned(),
            inline_end: "}".to_owned(),
            verbose: 0,
            options: bit('c') | bit('e'),
            parser_options: bit('b') | bit('p'),
            output: None,
            output_dir: String::new(),
            output_filename: String::new(),
            sign_tools: Vec::new(),
            quiet: false,
            show_progress: false,
            jsonl: false,
            preprocess: false,
            no_ide_sign_tools: false,
            no_compression: false,
            no_signing: false,
            no_sign_check: false,
        }
    }

    /// Reads the options that say how errors on the command line are reported.
    fn read_reporting(&mut self, args: &[String]) {
        for arg in args {
            if is_flag(arg, "MJ", "messages-jsonl") {
                self.jsonl = true;
            } else if is_flag(arg, "Q", "quiet") {
                self.quiet = true;
            } else if is_flag(arg, "QP", "quiet-progress") {
                (self.quiet, self.show_progress) = (true, true);
            } else if is_flag(arg, "E", "preprocess") {
                self.preprocess = true;
            }
        }
        if self.preprocess {
            (self.quiet, self.show_progress) = (true, false);
        }
    }

    fn read(&mut self, args: &[String]) -> Result<(), Stop> {
        read_letters(args, '$', &mut self.options)?;
        read_letters(args, 'P', &mut self.parser_options)?;
        for arg in args {
            if !arg.is_empty() && !is_param(arg) {
                if !self.script.is_empty() {
                    return Err(Stop::Error(
                        "You may not specify more than one script filename.".to_owned(),
                    ));
                }
                self.script.clone_from(arg);
                continue;
            }
            check_dashes(arg)?;
            // The order matters: a short option also takes what starts with a longer one.
            if is_flag(arg, "MJ", "messages-jsonl")
                || is_flag(arg, "Q", "quiet")
                || is_flag(arg, "QP", "quiet-progress")
                || is_flag(arg, "E", "preprocess")
            {
                // Read before.
            } else if is_flag(arg, "O+", "output=yes") {
                self.output = Some(true);
            } else if is_flag(arg, "O-", "output=no") {
                self.output = Some(false);
            } else if let Some(value) = value(arg, "O", "output-dir") {
                value.clone_into(&mut self.output_dir);
            } else if let Some(value) = value(arg, "F", "output-filename") {
                value.clone_into(&mut self.output_filename);
            } else if let Some(value) = value(arg, "S", "signtool") {
                if !value.contains('=') {
                    return Err(Stop::Error(format!("Invalid option: {arg}")));
                }
                self.sign_tools.push(value.to_owned());
            } else if is_flag(arg, "NC", "no-compression") {
                self.no_compression = true;
            } else if is_flag(arg, "NI", "no-ide-signtools") {
                self.no_ide_sign_tools = true;
            } else if is_flag(arg, "NSC", "no-signcheck") {
                self.no_sign_check = true;
            } else if is_flag(arg, "NS", "no-signing") {
                self.no_signing = true;
            } else if let Some(value) = value(arg, "D", "define") {
                self.definitions.push_str(value);
                self.definitions.push('\u{1}');
            } else if let Some(value) = value(arg, "I", "include-dirs") {
                self.include_dirs.push(';');
                self.include_dirs.push_str(value);
            } else if let Some(value) = value(arg, "J", "include") {
                self.include_files.push_str(value);
                self.include_files.push('\u{1}');
            } else if let Some(value) = value(arg, "{#", "inline-start") {
                if !value.is_empty() {
                    value.clone_into(&mut self.inline_start);
                }
            } else if let Some(value) = value(arg, "}", "inline-end") {
                if !value.is_empty() {
                    value.clone_into(&mut self.inline_end);
                }
            } else if let Some(value) = value(arg, "V", "verbose") {
                if !value.is_empty() {
                    self.verbose = iss::number::str_to_int(value).unwrap_or(0);
                }
            } else if value(arg, "$", "").is_some() || value(arg, "P", "").is_some() {
                // Read before.
            } else if is_flag(arg, "?", "help") {
                return Err(Stop::Help);
            } else if arg == "--version" {
                return Err(Stop::Version);
            } else {
                return Err(Stop::Error(format!("Unknown option: {arg}")));
            }
        }
        match (self.script.is_empty(), self.jsonl) {
            (false, _) => Ok(()),
            (true, true) => Err(Stop::Error("No script filename specified.".to_owned())),
            (true, false) => Err(Stop::MissingScript),
        }
    }

    fn preprocessor_options(&self) -> Vec<(String, String)> {
        [
            ("ISPP:ParserOptions", letters(self.parser_options)),
            ("ISPP:Options", letters(self.options)),
            ("ISPP:VerboseLevel", self.verbose.to_string()),
            ("ISPP:InlineStart", self.inline_start.clone()),
            ("ISPP:InlineEnd", self.inline_end.clone()),
            ("ISPP:Definitions", self.definitions.clone()),
            ("ISPP:IncludePath", self.include_dirs.clone()),
            ("ISPP:IncludeFiles", self.include_files.clone()),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec()
    }
}

/// Writes to the console.
struct Console {
    quiet: bool,
    show_progress: bool,
    jsonl: bool,
    preprocess: bool,
    /// Progress is only shown on a console.
    is_terminal: bool,
    colors: bool,
    last_progress: String,
    started: Instant,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Severity {
    Info,
    Warning,
    Error,
}

fn write_line(out: &mut dyn Write, text: &str) {
    // A closed pipe is no reason to stop a compile.
    let _ = write!(out, "{text}{NEW_LINE}").and_then(|()| out.flush());
}

fn out(text: &str) {
    write_line(&mut io::stdout().lock(), text);
}

fn json_string(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if !(' '..='\u{7f}').contains(&c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Console {
    fn error_line(&self, text: &str, severity: Severity) {
        let mut stderr = io::stderr().lock();
        match severity {
            Severity::Error if self.colors => {
                write_line(&mut stderr, &format!("\x1b[91m{text}\x1b[0m"))
            }
            Severity::Warning if self.colors => {
                write_line(&mut stderr, &format!("\x1b[93m{text}\x1b[0m"))
            }
            _ => write_line(&mut stderr, text),
        }
    }

    fn json(&self, line: u32, file: &str, text: &str, severity: Severity) {
        let mut fields = Vec::new();
        if line != 0 {
            fields.push(format!("\"line\":{line}"));
        }
        if !file.is_empty() {
            fields.push(format!("\"filename\":{}", json_string(file)));
        }
        fields.push(format!("\"message\":{}", json_string(text)));
        match severity {
            Severity::Error => fields.push("\"severity\":\"error\"".to_owned()),
            Severity::Warning => fields.push("\"severity\":\"warning\"".to_owned()),
            Severity::Info => {}
        }
        self.error_line(&format!("{{{}}}", fields.join(",")), severity);
    }

    fn error(&self, text: &str, file: &str) {
        if self.jsonl {
            self.json(0, file, text, Severity::Error);
        } else {
            self.error_line(text, Severity::Error);
        }
    }

    /// Shows progress in place of what was shown last.
    fn show_progress(&mut self, text: &str) {
        if !self.is_terminal || text.is_empty() || text == self.last_progress {
            return;
        }
        let mut stdout = io::stdout().lock();
        let padding = self
            .last_progress
            .chars()
            .count()
            .saturating_sub(text.chars().count());
        let _ = write!(stdout, "\r{text}{}", " ".repeat(padding)).and_then(|()| stdout.flush());
        text.clone_into(&mut self.last_progress);
    }

    fn banner() {
        out(&format!(
            "Inno Setup 7 compatible Command-Line Compiler (NSH Setup {})",
            env!("CARGO_PKG_VERSION")
        ));
        out("An altered version of Inno Setup, which is not made or endorsed by its authors:");
        out("Copyright (C) 1997-2026 Jordan Russell. All rights reserved.");
        out("Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.");
        out("Portions Copyright (C) 2001-2004 Alex Yackimoff. All rights reserved.");
        out("https://www.innosetup.com");
        out("Portions Copyright (C) RemObjects Software. https://www.remobjects.com");
        out("");
    }
}

impl Host for Console {
    fn status(&mut self, message: &str, warning: bool) -> bool {
        if warning {
            if self.jsonl {
                self.json(0, "", message, Severity::Warning);
            } else if !self.quiet || self.preprocess {
                self.error_line(message, Severity::Warning);
            }
        } else if !self.quiet {
            out(message);
        } else if self.show_progress {
            self.show_progress(message.trim());
        }
        !ABORT.load(Ordering::Relaxed)
    }

    fn progress(&mut self, progress: Progress) -> bool {
        if self.show_progress && progress.done > 0 {
            let percent = progress.done as f64 / progress.total.max(1) as f64 * 100.0;
            let seconds = self.started.elapsed().as_secs_f64();
            let rate = progress.done as f64 / seconds.max(0.001);
            let left = progress.total.saturating_sub(progress.done) as f64 / rate;
            self.show_progress(&format!(
                "Compressing: {percent:.2}% done at {:.2} kb/s, {left:.0} seconds remaining",
                rate / 1024.0
            ));
        }
        !ABORT.load(Ordering::Relaxed)
    }
}

/// The sign tools that are set up in Inno Setup's own editor.
fn ide_sign_tools() -> Vec<String> {
    use ispp::{
        Host as _,
        host::{RegValue, RegView},
    };
    const HKEY_CURRENT_USER: u32 = 0x8000_0001;
    const KEY: &str = r"Software\Jordan Russell\Inno Setup\SignTools";
    if !cfg!(windows) {
        return Vec::new();
    }
    let host = ispp::StdHost::new();
    let read = |index: usize| match host.read_registry(
        HKEY_CURRENT_USER,
        RegView::Default,
        KEY,
        &format!("SignTool{index}"),
    ) {
        Ok(Some(RegValue::Str(value))) if !value.is_empty() => Some(value),
        _ => None,
    };
    (0..).map_while(read).collect()
}

/// Splits a command line as the original does, where a quote only starts or ends a part with spaces. A backslash has no
/// meaning, so `/O"C:\my dir\"` ends with one, unlike with most programs.
#[cfg(any(windows, test))]
fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let mut quoted = false;
        let end = rest.find(|c| {
            quoted ^= c == '"';
            c <= ' ' && !quoted
        });
        let (arg, next) = rest.split_at(end.unwrap_or(rest.len()));
        args.push(arg.replace('"', ""));
        rest = next.trim_start_matches(|c| c <= ' ');
    }
    args
}

/// The arguments, without the name of the program.
#[cfg(windows)]
fn arguments() -> Vec<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        safe fn GetCommandLineW() -> *const u16;
    }
    let line = GetCommandLineW();
    // SAFETY: Windows returns a text that ends with a null character, and the count stops there.
    let len = (0..)
        .take_while(|at| unsafe { *line.add(*at) } != 0)
        .count();
    // SAFETY: These are the characters before it, and the text lives as long as the process.
    let line = unsafe { std::slice::from_raw_parts(line, len) };
    let mut args = split_command_line(&String::from_utf16_lossy(line));
    args.drain(..args.len().min(1));
    args
}

/// The arguments, without the name of the program.
#[cfg(not(windows))]
fn arguments() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn run() -> ExitCode {
    let args = arguments();
    let program = std::env::current_exe().unwrap_or_default();
    // The command can be a link in a directory of commands, away from the compiler's files.
    #[cfg(unix)]
    let program = program.canonicalize().unwrap_or(program);
    let program_dir = program
        .parent()
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .into_owned();
    let mut command = CommandLine::new(program_dir.clone());
    command.read_reporting(&args);
    let mut console = Console {
        quiet: command.quiet,
        show_progress: command.show_progress,
        jsonl: command.jsonl,
        preprocess: command.preprocess,
        is_terminal: io::stdout().is_terminal(),
        colors: io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
        last_progress: String::new(),
        started: Instant::now(),
    };
    if let Err(stop) = command.read(&args) {
        match stop {
            Stop::Error(message) => {
                if !console.quiet {
                    Console::banner();
                }
                console.error(&message, "");
            }
            Stop::Version => {
                out(ENGINE_VERSION);
                return ExitCode::SUCCESS;
            }
            Stop::Help => {
                Console::banner();
                show_usage(&console);
                return ExitCode::SUCCESS;
            }
            Stop::MissingScript => {
                if !console.quiet {
                    Console::banner();
                }
                show_usage(&console);
            }
        }
        return ExitCode::from(1);
    }
    if !console.quiet {
        Console::banner();
    }
    // Without a handler, Ctrl+C would leave an incomplete installer behind.
    let _ = ctrlc::set_handler(|| ABORT.store(true, Ordering::Relaxed));

    let current_dir = std::env::current_dir().unwrap_or_default();
    let (name, source_dir, data) = if command.script == "-" {
        let mut data = Vec::new();
        let result = io::stdin().read_to_end(&mut data).map(|_| data);
        ("<stdin>".to_owned(), current_dir, result)
    } else {
        let file =
            std::path::absolute(&command.script).unwrap_or_else(|_| command.script.clone().into());
        let dir = file.parent().map(Path::to_owned).unwrap_or_default();
        (
            file.to_string_lossy().into_owned(),
            dir,
            std::fs::read(&file),
        )
    };
    let script = match data
        .map_err(|error| ispp::system_message(&error))
        .and_then(|data| decode_script_file(&data))
    {
        Ok(script) => script,
        Err(mut error) => {
            if !error.ends_with('.') {
                error.push('.');
            }
            console.error(&error, &name);
            return ExitCode::from(2);
        }
    };
    if !console.quiet {
        out(&format!(
            "Compiler engine version: Inno Setup {ENGINE_VERSION} (NSH Setup {})",
            env!("CARGO_PKG_VERSION")
        ));
        out("");
    }

    let mut options = Options::default();
    // The compiler's files may be elsewhere, for example when the command is in a directory of commands on Linux.
    options.compiler_dir = std::env::var("NSH_SETUP_DIR").unwrap_or(program_dir);
    options.source_dir = source_dir.to_string_lossy().into_owned();
    options.script = script;
    options.preprocessor_options = command.preprocessor_options();
    options.output = command.output;
    options.output_dir = Some(command.output_dir).filter(|dir| !dir.is_empty());
    options.output_base_filename = Some(command.output_filename).filter(|name| !name.is_empty());
    options.no_compression = command.no_compression;
    options.no_signing = command.no_signing;
    options.no_sign_check = command.no_sign_check;
    options.preprocess_only = command.preprocess;
    let mut sign_tools = command.sign_tools;
    if !command.no_ide_sign_tools {
        sign_tools.extend(ide_sign_tools());
    }
    options.sign_tools = sign_tools
        .iter()
        .filter_map(|tool| tool.split_once('='))
        .map(|(name, command)| SignTool {
            name: name.to_owned(),
            command: command.to_owned(),
        })
        .collect();

    console.started = Instant::now();
    let outcome = compile(options, &mut console);
    if !console.last_progress.is_empty() {
        out("");
    }
    if command.preprocess
        && let Some(script) = &outcome.preprocessed
    {
        write_line(&mut io::stdout().lock(), script);
    }
    let error = match outcome.result {
        Ok(installer) => {
            if !console.quiet {
                let seconds = console.started.elapsed().as_secs_f64();
                out("");
                match installer {
                    Some(file) => {
                        out(&format!(
                            "Successful compile ({seconds:.3} sec). Resulting Setup program filename is:"
                        ));
                        out(&file);
                    }
                    None => out(&format!(
                        "Successful compile ({seconds:.3} sec). Output was disabled."
                    )),
                }
            }
            return ExitCode::SUCCESS;
        }
        Err(error) => error,
    };
    if let CompileError::Failed { message, position } = error {
        let file = if position.file.is_empty() {
            &name
        } else {
            &position.file
        };
        if console.jsonl {
            console.json(position.line, file, &message, Severity::Error);
        } else {
            let line = if position.line == 0 {
                String::new()
            } else {
                format!(" on line {}", position.line)
            };
            console.error(&format!("Error{line} in {file}: {message}"), "");
        }
    }
    console.error("Compile aborted.", "");
    ExitCode::from(2)
}

fn show_usage(console: &Console) {
    for line in USAGE.lines() {
        console.error_line(line, Severity::Info);
    }
}

fn main() -> ExitCode {
    run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<CommandLine, Stop> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let mut command = CommandLine::new("C:\\dir".to_owned());
        command.read_reporting(&args);
        command.read(&args).map(|()| command)
    }

    #[test]
    fn splits_command_lines() {
        let split = |line| split_command_line(line);
        assert_eq!(
            split(r#""C:\a b\ISCC.exe" /O"C:\my dir\" /DA="" "" x"y z"w "#),
            ["C:\\a b\\ISCC.exe", "/OC:\\my dir\\", "/DA=", "", "xy zw"]
        );
        assert_eq!(split(" a"), ["", "a"]);
        assert_eq!(split("a \"b c"), ["a", "b c"]);
    }

    #[test]
    fn reads_short_options() {
        let args = [
            "/Q",
            "/Oout",
            "-fname",
            "/Ssign=tool $f",
            "/DA=1",
            "/dB",
            "/Iinc",
            "/NSC",
            "/$c-",
            "/pu+",
            "a.iss",
        ];
        let command = read(&args).ok().unwrap();
        assert!(command.quiet && command.no_sign_check && !command.no_signing);
        assert_eq!(
            (
                command.output_dir.as_str(),
                command.output_filename.as_str()
            ),
            ("out", "name")
        );
        assert_eq!(command.sign_tools, ["sign=tool $f"]);
        assert_eq!(
            command.definitions,
            "ISCC_INVOKED\u{1}ISPPCC_INVOKED\u{1}A=1\u{1}B\u{1}"
        );
        assert_eq!(command.include_dirs, "C:\\dir;inc");
        assert_eq!(
            (letters(command.options), letters(command.parser_options)),
            ("e".into(), "bpu".into())
        );
        assert_eq!(command.script, "a.iss");
    }

    #[test]
    fn reads_long_options() {
        let args = [
            "--quiet-progress",
            "--output=no",
            "--output-dir=o",
            "--define=X",
            "--verbose=9",
            "-",
        ];
        // A single dash is the standard input.
        let command = read(&args).ok().unwrap();
        assert!(command.quiet && command.show_progress);
        assert_eq!((command.output, command.verbose), (Some(false), 9));
        assert_eq!(command.script, "-");
    }

    #[test]
    fn reports_bad_options() {
        let error = |args: &[&str]| match read(args) {
            Err(Stop::Error(error)) => error,
            _ => panic!("{args:?} should fail"),
        };
        assert_eq!(error(&["--nope"]), "Unknown option: --nope");
        assert_eq!(error(&["/Sx"]), "Invalid option: /Sx");
        assert_eq!(error(&["/$c"]), "Invalid option: /$c");
        assert_eq!(
            error(&["-signtool=x"]),
            "Invalid option: -signtool=x (did you mean --signtool=x?)"
        );
        assert_eq!(
            error(&["a", "b"]),
            "You may not specify more than one script filename."
        );
        assert_eq!(read(&["/Q"]).err(), Some(Stop::MissingScript));
        assert_eq!(read(&["/?"]).err(), Some(Stop::Help));
    }
}
