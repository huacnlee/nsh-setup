// Portions ported from Inno Setup (ISPP.Preprocess.pas, ISPP.Base.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The Inno Setup Preprocessor (ISPP) in Rust, compatible with that of Inno Setup 7.2.0.
//!
//! [`preprocess`] takes the text of a script and [`Options`], and returns the output lines with their origins (file
//! and line). All access to the environment (files, environment variables, processes, the registry, the time,
//! messages) goes through [`Host`]. [`StdHost`] implements it on the standard library.
//!
//! ```
//! use ispp::{Options, StdHost, preprocess};
//!
//! let mut options = Options::new(".", ".");
//! options.define("Edition", Some("Pro"));
//! let script = "#define Name \"My App\"\n[Setup]\nAppName={#Name} {#Edition}\n";
//! let output = preprocess(script, &options, &mut StdHost::new()).unwrap();
//! let line = output.lines.last().unwrap();
//! assert_eq!(line.text, "AppName=My App Pro");
//! assert_eq!((output.file_name(line), line.line), ("", 3));
//! ```
//!
//! # Paths
//!
//! Scripts always see paths in Windows form, separated by `\`. On Unix, `/home/me` is written `\home\me`.
//! [`path::to_native`] converts them, and matches names case-insensitively if they are not found.
//!
//! # Features that need Windows
//!
//! On other systems `ReadReg`, `SysPath` and running Windows programs with `Exec` are errors, and `IsWin64` returns 0.
//! The version info functions parse PE files themselves, so they work everywhere.

mod builtin_preproc;
mod consts;
mod datetime;
mod engine;
mod format;
mod funcs;
pub mod host;
mod ident;
mod ini;
mod parser;
pub mod path;
mod peversion;
mod strutil;
mod tokenizer;
mod value;

pub use datetime::{DateTime, FormatSettings};
pub use host::{Event, Host, Message, StdHost};
pub use peversion::{ReadSeek, VersionInfo, read_version_info};

/// A set of single-letter switches (`a` to `z`, case-insensitive), used by `#pragma option` and
/// `#pragma parseroption`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptionSet(u32);

impl OptionSet {
    fn bit(option: char) -> u32 {
        let c = option.to_ascii_lowercase();
        if c.is_ascii_lowercase() {
            1 << (c as u32 - 'a' as u32)
        } else {
            0
        }
    }

    /// Parses a sequence of lower-case letters, such as `"bp"`. `None` if it has any other character.
    pub fn parse(s: &str) -> Option<Self> {
        s.chars().try_fold(OptionSet(0), |o, c| {
            c.is_ascii_lowercase()
                .then(|| OptionSet(o.0 | Self::bit(c)))
        })
    }

    /// Whether the switch is on.
    pub fn has(self, option: char) -> bool {
        self.0 & Self::bit(option) != 0
    }

    /// Turns the switch on or off.
    pub fn set(&mut self, option: char, on: bool) {
        if on {
            self.0 |= Self::bit(option);
        } else {
            self.0 &= !Self::bit(option);
        }
    }
}

/// Where `ISPPBuiltins.iss` comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Builtins {
    /// The file in the compiler directory, or the embedded version if there is none.
    #[default]
    Auto,
    /// Always the embedded version.
    Embedded,
    /// The given file. If it does not exist there is only a warning, as in the original.
    File(String),
    /// Not included.
    None,
}

/// What the compiler passes to the preprocessor.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Options {
    /// Name of the processed file; empty for the main script. Otherwise it is a messages file (.isl),
    /// in which no directive is allowed.
    pub file_name: String,
    /// Directory of the script (`SourcePath`).
    pub source_path: String,
    /// Directory of the compiler (`CompilerPath` and the `compiler:` prefix).
    pub compiler_path: String,
    /// Value of `Ver` and `PREPROCVER`, for example `0x07020001` for 7.2.0.1.
    pub compiler_version: u32,
    /// Include path, separated by semicolons. The compiler directory by default.
    pub include_path: Option<String>,
    /// Public variables defined with `/D`, in order.
    pub definitions: Vec<(String, Option<String>)>,
    /// Files included before the script (`/J`).
    pub include_files: Vec<String>,
    /// Whether the option with these files does not end as it should, which is only an error after them.
    has_open_include_files: bool,
    /// Parser options, `bp` by default.
    pub parser_options: OptionSet,
    /// Preprocessor options, `ce` by default.
    pub options: OptionSet,
    /// Verbose level. It only has an effect while the `v` option is on.
    pub verbose_level: i32,
    /// Start of an inline directive, `{#` by default.
    pub inline_start: String,
    /// End of an inline directive, `}` by default.
    pub inline_end: String,
    /// Line spanning symbol. None by default; `ISPPBuiltins.iss` sets it to `\`.
    pub span_symbol: Option<char>,
    /// Source of the built-in definitions.
    pub builtins: Builtins,
    /// Bytes of stack that recursion (macros, procedures, `#file`) may use before it is an error.
    /// It should be well below the stack size of the calling thread.
    pub stack_limit: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl Options {
    /// The defaults of Inno Setup 7.2.0. Both directories may be native paths.
    pub fn new(source_path: impl Into<String>, compiler_path: impl Into<String>) -> Self {
        Options {
            file_name: String::new(),
            source_path: source_path.into(),
            compiler_path: compiler_path.into(),
            compiler_version: 0x0702_0001,
            include_path: None,
            definitions: Vec::new(),
            include_files: Vec::new(),
            has_open_include_files: false,
            parser_options: OptionSet(OptionSet::bit('b') | OptionSet::bit('p')),
            options: OptionSet(OptionSet::bit('c') | OptionSet::bit('e')),
            verbose_level: 0,
            inline_start: "{#".into(),
            inline_end: "}".into(),
            span_symbol: None,
            builtins: Builtins::Auto,
            stack_limit: 768 * 1024,
        }
    }

    /// Defines a public variable. It is void without a value, or with an empty one.
    pub fn define(&mut self, name: &str, value: Option<&str>) {
        self.definitions
            .push((name.to_owned(), value.map(str::to_owned)));
    }

    /// Defines a variable from the form that `/D` takes: `Name` or `Name=Value`.
    pub fn define_arg(&mut self, arg: &str) {
        match arg.split_once('=') {
            Some((n, v)) => self.define(n, Some(v)),
            None => self.define(arg, None),
        }
    }

    /// Applies an option that the compiler passes on by name, as ISCC does for its command line.
    ///
    /// Returns `false` if the name is unknown or the value is invalid. The compiler then fails.
    /// As in the original, names are case-sensitive and a repeated option replaces the earlier value.
    ///
    /// - `ISPP:ParserOptions`, `ISPP:Options`: the lower-case letters of the options that are on.
    /// - `ISPP:VerboseLevel`: an integer; anything else counts as 0.
    /// - `ISPP:InlineStart`, `ISPP:InlineEnd`, `ISPP:IncludePath`: taken as is.
    /// - `ISPP:Definitions`, `ISPP:IncludeFiles`: items that each end with the character `\u{1}`. A
    ///   definition is `Name` or `Name=Value`.
    ///
    /// ISCC always defines `ISCC_INVOKED` and `ISPPCC_INVOKED` this way; it is up to the caller here.
    pub fn set(&mut self, name: &str, value: &str) -> bool {
        let value = strutil::cut_nul(value);
        match name {
            "ISPP:ParserOptions" | "ISPP:Options" => {
                let Some(set) = OptionSet::parse(value) else {
                    return false;
                };
                if name == "ISPP:Options" {
                    self.options = set;
                } else {
                    self.parser_options = set;
                }
            }
            "ISPP:VerboseLevel" => {
                let level = strutil::parse_i64(value).and_then(|v| i32::try_from(v).ok());
                self.verbose_level = level.unwrap_or(0);
            }
            "ISPP:InlineStart" => self.inline_start = value.to_owned(),
            "ISPP:InlineEnd" => self.inline_end = value.to_owned(),
            "ISPP:IncludePath" => self.include_path = Some(value.to_owned()),
            "ISPP:Definitions" | "ISPP:IncludeFiles" => {
                // Each item needs its terminator, the last one too
                let (items, rest) = value.rsplit_once('\u{1}').unwrap_or(("", value));
                let items = items.split('\u{1}').filter(|i| !i.is_empty());
                if name == "ISPP:IncludeFiles" {
                    self.include_files = items.map(str::to_owned).collect();
                    self.has_open_include_files = !rest.is_empty();
                } else if rest.is_empty() {
                    self.definitions.clear();
                    items.for_each(|i| self.define_arg(i));
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }
}

/// A line of output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The text, without a line break.
    pub text: String,
    /// Index of the source file in [`Output::files`].
    pub file: usize,
    /// Line number in the source file, from 1. It is 0 for lines made by `SetSetupSetting`.
    pub line: u32,
}

/// The result of preprocessing.
#[derive(Clone, Debug)]
pub struct Output {
    /// The output lines.
    pub lines: Vec<Line>,
    /// Source files of the lines. The first is the main script, with an empty name.
    pub files: Vec<String>,
    /// Full paths of the include files that were read, without duplicates.
    pub included_files: Vec<String>,
    /// Files to delete after compiling, see [`Output::delete_temp_files`].
    pub temp_files: Vec<String>,
    /// Final state of the `c` option. If false, finish silently without compiling.
    pub pass_to_compiler: bool,
    /// Final state of the preprocessor options.
    pub options: OptionSet,
    /// Final state of the parser options.
    pub parser_options: OptionSet,
}

impl Output {
    /// Name of the file that a line comes from; empty for the main script.
    pub fn file_name(&self, line: &Line) -> &str {
        self.files.get(line.file).map_or("", String::as_str)
    }

    /// The whole output, with CRLF between the lines.
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).collect();
        lines.join("\r\n")
    }

    /// Deletes the files made by `#file` or registered with `DeleteFile`. Missing files are ignored.
    pub fn delete_temp_files(&self, host: &mut dyn Host) {
        for f in &self.temp_files {
            let _ = host.remove_file(f);
        }
    }
}

/// Kind of an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// An error in the script, with its position.
    Preprocess,
    /// An internal error that does not belong to a line.
    Unexpected,
    /// The [`Host`] asked to abort.
    Aborted,
    /// The [`Options`] are invalid.
    InvalidOptions,
}

/// Preprocessing failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The kind.
    pub kind: ErrorKind,
    /// The message, the same as the original's, without the position.
    pub message: String,
    /// File with the error; empty for the main script.
    pub file: String,
    /// Line with the error, from 1; 0 if unknown.
    pub line: u32,
    /// Column of the error (in UTF-16 units), from 1; 0 if unknown.
    pub column: u32,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "Line {}", self.line)?;
            if self.column > 0 {
                write!(f, ", column {}", self.column)?;
            }
            if !self.file.is_empty() {
                write!(f, " of {}", self.file)?;
            }
            f.write_str(": ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Preprocesses a script.
///
/// As with the compiler, the first line may be `#preproc builtin` or `#preproc ispp`, to choose the preprocessor.
/// A messages file ([`Options::file_name`] is not empty) always uses the minimal built-in preprocessor.
/// Temporary files are deleted on failure. On success the caller deletes them after compiling, with
/// [`Output::delete_temp_files`].
pub fn preprocess(source: &str, options: &Options, host: &mut dyn Host) -> Result<Output, Error> {
    let mut lines = strutil::split_lines(source);
    let mut builtin = !options.file_name.is_empty();
    if !builtin && let Some(first) = lines.first_mut() {
        let directive = strutil::trim(first);
        builtin = directive == "#preproc builtin";
        if builtin || directive == "#preproc ispp" {
            first.clear();
        }
    }
    if builtin {
        return builtin_preproc::run(&lines, options, host);
    }
    if options.inline_start.is_empty() || options.inline_end.is_empty() {
        return Err(Error {
            kind: ErrorKind::InvalidOptions,
            message: "Inline directive delimiters cannot be empty".into(),
            file: String::new(),
            line: 0,
            column: 0,
        });
    }
    engine::run(&lines, options, host)
}

/// Processes a script with the compiler's minimal built-in preprocessor, which only supports `#include "file"`.
pub fn preprocess_builtin(
    source: &str,
    options: &Options,
    host: &mut dyn Host,
) -> Result<Output, Error> {
    builtin_preproc::run(&strutil::split_lines(source), options, host)
}

/// The message of the system for an error, as the compiler shows it.
///
/// Other systems than Windows have other texts, so the common ones are replaced.
pub fn system_message(error: &std::io::Error) -> String {
    let known = match error.kind() {
        std::io::ErrorKind::NotFound => "The system cannot find the file specified.",
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::IsADirectory => {
            "Access is denied."
        }
        _ => "",
    };
    // An error without a code of the system only has a kind.
    let has_text = cfg!(windows) && error.raw_os_error().is_some() || error.get_ref().is_some();
    if !known.is_empty() && !has_text {
        return known.to_owned();
    }
    let text = error.to_string();
    match (error.raw_os_error(), text.rsplit_once(" (os error ")) {
        (Some(_), Some((text, _))) => text.to_owned(),
        _ => text,
    }
}

/// Decodes a script file by the compiler's rules: UTF-8, with or without a BOM, else the system's ANSI code page.
pub fn decode_source(data: &[u8], host: &dyn Host) -> String {
    engine::decode_script(data, host)
}
