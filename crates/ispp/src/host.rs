// Portions ported from Inno Setup (Shared.CommonFunc.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The interface between the preprocessor and its environment, and its default implementation on the standard library.
//!
//! All path parameters are in Windows form, see [`crate::path`]. An implementation maps them to native paths.

use std::{
    io,
    process::Child,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::Duration,
};
#[cfg(not(windows))]
use std::{
    path::Path,
    process::{Command, Stdio},
};

use crate::{
    datetime::{DateTime, FormatSettings},
    path,
    peversion::{self, ReadSeek, VersionInfo},
    strutil::{decode_cp1252, encode_cp1252, same_text},
};

#[cfg(windows)]
mod windows;

/// A status message or warning for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The full text, including the `Line N of file: ` and `Warning: ` prefixes.
    pub text: String,
    /// Whether it is a warning.
    pub warning: bool,
    /// The current file; empty for the main script.
    pub file: String,
    /// The current line, from 1; 0 if it is not in a line.
    pub line: u32,
}

/// File attribute bits, with the values of Win32.
#[allow(missing_docs)]
pub mod attributes {
    pub const READ_ONLY: u32 = 0x01;
    pub const HIDDEN: u32 = 0x02;
    pub const SYSTEM: u32 = 0x04;
    pub const DIRECTORY: u32 = 0x10;
    pub const ARCHIVE: u32 = 0x20;
}

/// Metadata of a file or directory.
#[derive(Clone, Copy, Debug)]
pub struct FileInfo {
    /// Whether it is a directory.
    pub is_dir: bool,
    /// Size in bytes.
    pub len: u64,
    /// Time of the last change, in local time.
    pub modified: Option<DateTime>,
}

/// A result of [`Host::find_files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    /// File name without the directory.
    pub name: String,
    /// Bits of [`attributes`].
    pub attributes: u32,
}

/// A view of the registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegView {
    /// That of the current process.
    Default,
    /// The 32-bit view.
    Bits32,
    /// The 64-bit view.
    Bits64,
}

/// A registry value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegValue {
    /// `REG_SZ` and `REG_EXPAND_SZ`.
    Str(String),
    /// `REG_DWORD` (signed) and `REG_QWORD`.
    Int(i64),
}

/// A request of `Exec` or `ExecAndGetFirstLine`.
#[derive(Clone, Debug)]
pub struct ExecRequest {
    /// File name of the program. With `>`, `params` is the whole command line.
    pub filename: String,
    /// Command line parameters.
    pub params: String,
    /// Working directory. If empty, the directory of `filename` is used.
    pub working_dir: String,
    /// Whether to wait for the end. If false, output is not captured.
    pub wait: bool,
    /// An `SW_*` constant.
    pub show_cmd: u16,
}

/// Why a process could not be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecError {
    /// A system error code (`GetLastError`), which the script receives.
    Code(i32),
    /// This system cannot carry out the request. Preprocessing fails with this message.
    Unsupported(String),
}

/// An event of a running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecEvent {
    /// A line of output (standard output and standard error combined).
    Line(String),
    /// A problem while capturing output, shown as a warning.
    Problem(String),
    /// No output at the moment.
    Idle,
    /// The process has ended and all output has been read.
    Exited(i32),
}

/// A process started by [`Host::exec`].
pub trait ExecProcess {
    /// Waits for the next event. It should return within about 50 milliseconds.
    fn next_event(&mut self) -> io::Result<ExecEvent>;
}

/// All access of the preprocessor to its environment.
pub trait Host {
    /// The current directory.
    fn current_dir(&self) -> String;
    /// Expands a path to an absolute one.
    fn expand_path(&self, path: &str) -> String {
        path::expand(path, &self.current_dir())
    }
    /// Looks up a file or directory.
    fn file_info(&self, path: &str) -> io::Result<FileInfo>;
    /// Opens a file for reading.
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek>>;
    /// Reads a whole file.
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        self.open(path)?.read_to_end(&mut data)?;
        Ok(data)
    }
    /// Writes a file. With `append`, the data goes after the existing content.
    fn write(&mut self, path: &str, data: &[u8], append: bool) -> io::Result<()>;
    /// Copies a file, overwriting the target.
    fn copy_file(&mut self, from: &str, to: &str) -> io::Result<()>;
    /// Deletes a file.
    fn remove_file(&mut self, path: &str) -> io::Result<()>;
    /// Creates a directory and its parents.
    fn create_dir_all(&mut self, path: &str) -> io::Result<()>;
    /// Lists the files and directories that match a wildcard.
    fn find_files(&self, pattern: &str) -> io::Result<Vec<FoundFile>>;
    /// Creates an empty temporary file and returns its path. `original` is the name of the processed file.
    fn create_temp_file(&mut self, original: &str) -> io::Result<String>;

    /// An environment variable.
    fn env_var(&self, name: &str) -> Option<String>;
    /// The Windows system directory. Without one, scripts cannot use `SysPath`.
    fn system_dir(&self) -> Option<String>;
    /// The "My Documents" directory, for the `userdocs:` prefix.
    fn user_docs_dir(&self) -> Option<String>;
    /// Whether this is 64-bit Windows.
    fn is_win64(&self) -> bool;
    /// The current local time.
    fn now(&self) -> DateTime;
    /// Locale settings for formatting dates and times.
    fn format_settings(&self) -> FormatSettings {
        FormatSettings::default()
    }
    /// Encodes in the system's ANSI code page, Windows-1252 by default. Other characters become `?`.
    fn encode_ansi(&self, s: &str) -> Vec<u8> {
        encode_cp1252(s)
    }
    /// Decodes from the system's ANSI code page, Windows-1252 by default.
    fn decode_ansi(&self, data: &[u8]) -> String {
        decode_cp1252(data)
    }

    /// Reads an INI value. `None` if the file, section or key does not exist.
    fn read_ini(&self, path: &str, section: &str, name: &str) -> io::Result<Option<String>> {
        match self.read(path) {
            Ok(data) => {
                let text = decode_any(&data, |d| self.decode_ansi(d));
                Ok(crate::ini::read(&text, section, name))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    /// Writes an INI value, creating the file if needed and keeping its encoding.
    fn write_ini(&mut self, path: &str, section: &str, name: &str, value: &str) -> io::Result<()> {
        let old = match self.read(path) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let text = crate::ini::write(
            &decode_any(&old, |d| self.decode_ansi(d)),
            section,
            name,
            value,
        );
        let data = if old.starts_with(&[0xFF, 0xFE]) {
            [0xFF, 0xFE]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect()
        } else if old.starts_with(BOM) {
            [BOM, text.as_bytes()].concat()
        } else if !old.is_ascii() && std::str::from_utf8(&old).is_ok() {
            text.into_bytes()
        } else {
            let ansi = self.encode_ansi(&text);
            // Never lose characters silently because of the encoding
            if self.decode_ansi(&ansi) == text {
                ansi
            } else {
                text.into_bytes()
            }
        };
        self.write(path, &data, false)
    }
    /// Reads a registry value. `Ok(None)` if the key or value does not exist, or has an unsupported type.
    /// A system without a registry returns an error message.
    fn read_registry(
        &self,
        root: u32,
        view: RegView,
        key: &str,
        name: &str,
    ) -> Result<Option<RegValue>, String>;
    /// Reads the version resource of a PE file. `None` if it has none.
    fn version_info(&self, path: &str) -> io::Result<Option<VersionInfo>> {
        peversion::read_version_info(&mut *self.open(path)?)
    }
    /// Starts a process.
    fn exec(&mut self, request: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError>;

    /// Receives a status message or warning. Return `false` to abort preprocessing.
    fn message(&mut self, message: &Message) -> bool;
    /// An include file is about to be read. Return `false` to abort preprocessing.
    fn reading_file(&mut self, _path: &str) -> bool {
        true
    }
    /// Called regularly while waiting for a process.
    fn idle(&mut self) {}
}

pub(crate) const BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Lenient decoding: UTF-16LE with a BOM, UTF-8 with or without one, else ANSI.
pub(crate) fn decode_any(data: &[u8], ansi: impl Fn(&[u8]) -> String) -> String {
    if let Some(d) = data.strip_prefix(&[0xFF, 0xFE]) {
        let w: Vec<u16> = d
            .as_chunks()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&w);
    }
    let d = data.strip_prefix(BOM).unwrap_or(data);
    std::str::from_utf8(d).map_or_else(|_| ansi(d), str::to_owned)
}

/// Something that [`StdHost`] tells its handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event<'e> {
    /// A status message or warning.
    Message(&'e Message),
    /// An include file is about to be read; this is its full path.
    ReadingFile(&'e str),
    /// Sent regularly while waiting for a process. The handler's result is ignored.
    Idle,
}

type Handler<'a> = Box<dyn FnMut(Event<'_>) -> bool + 'a>;

/// A [`Host`] on the standard library.
///
/// Messages are collected in [`StdHost::messages`]. Use [`StdHost::with_handler`] to handle them as they come.
#[derive(Default)]
pub struct StdHost<'a> {
    /// The messages received so far.
    pub messages: Vec<Message>,
    handler: Option<Handler<'a>>,
}

impl<'a> StdHost<'a> {
    /// A host that only collects messages.
    pub fn new() -> Self {
        Self::default()
    }

    /// Passes each event to `handler`, which returns `false` to abort preprocessing.
    pub fn with_handler(handler: impl FnMut(Event<'_>) -> bool + 'a) -> Self {
        StdHost {
            messages: Vec::new(),
            handler: Some(Box::new(handler)),
        }
    }

    fn send(&mut self, event: Event<'_>) -> bool {
        self.handler.as_mut().is_none_or(|h| h(event))
    }
}

fn local_time(t: std::time::SystemTime) -> DateTime {
    use chrono::{Datelike, Timelike};
    let t: chrono::DateTime<chrono::Local> = t.into();
    DateTime {
        year: t.year(),
        month: t.month(),
        day: t.day(),
        hour: t.hour(),
        minute: t.minute(),
        second: t.second(),
        millisecond: t.timestamp_subsec_millis().min(999),
    }
}

fn attributes_of(meta: &std::fs::Metadata) -> u32 {
    #[cfg(windows)]
    {
        std::os::windows::fs::MetadataExt::file_attributes(meta)
    }
    #[cfg(not(windows))]
    {
        let kind = if meta.is_dir() {
            attributes::DIRECTORY
        } else {
            attributes::ARCHIVE
        };
        kind | if meta.permissions().readonly() {
            attributes::READ_ONLY
        } else {
            0
        }
    }
}

impl Host for StdHost<'_> {
    fn current_dir(&self) -> String {
        std::env::current_dir().map_or_else(|_| "\\".into(), |d| path::from_native(&d))
    }

    #[cfg(windows)]
    fn expand_path(&self, p: &str) -> String {
        if p.is_empty() {
            return String::new();
        }
        std::path::absolute(p).map_or_else(
            |_| path::expand(p, &self.current_dir()),
            |a| a.to_string_lossy().into_owned(),
        )
    }

    fn file_info(&self, p: &str) -> io::Result<FileInfo> {
        let meta = std::fs::metadata(path::to_native(p)?)?;
        Ok(FileInfo {
            is_dir: meta.is_dir(),
            len: meta.len(),
            modified: meta.modified().ok().map(local_time),
        })
    }

    fn open(&self, p: &str) -> io::Result<Box<dyn ReadSeek>> {
        let native = path::to_native(p)?;
        if native.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "Is a directory",
            ));
        }
        Ok(Box::new(io::BufReader::new(std::fs::File::open(native)?)))
    }

    fn write(&mut self, p: &str, data: &[u8], append: bool) -> io::Result<()> {
        let native = path::to_native(p)?;
        if append {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(native)?;
            io::Write::write_all(&mut f, data)
        } else {
            std::fs::write(native, data)
        }
    }

    fn copy_file(&mut self, from: &str, to: &str) -> io::Result<()> {
        let (from, to) = (path::to_native(from)?, path::to_native(to)?);
        // std truncates the target first, which loses the content if both are the same file
        if let (Ok(a), Ok(b)) = (from.canonicalize(), to.canonicalize())
            && a == b
        {
            return Err(io::Error::other("Source and destination are the same file"));
        }
        std::fs::copy(&from, &to)?;
        // CopyFile of Win32 keeps the modification time; std only does so on Windows
        #[cfg(not(windows))]
        std::fs::File::open(to)?.set_modified(from.metadata()?.modified()?)?;
        Ok(())
    }

    fn remove_file(&mut self, p: &str) -> io::Result<()> {
        std::fs::remove_file(path::to_native(p)?)
    }

    fn create_dir_all(&mut self, p: &str) -> io::Result<()> {
        std::fs::create_dir_all(path::to_native(p)?)
    }

    fn find_files(&self, pattern: &str) -> io::Result<Vec<FoundFile>> {
        let mask = path::extract_name(pattern);
        let dir_name = path::extract_path(pattern);
        let dir = path::to_native(if dir_name.is_empty() { "." } else { dir_name })?;
        let mut out = Vec::new();
        // Like Win32, a wildcard search outside a root directory finds "." and ".." first
        if mask.contains(['*', '?']) && dir.is_dir() && dir.parent().is_some() {
            for name in [".", ".."] {
                if path::wildcard_match(name, mask) {
                    out.push(FoundFile {
                        name: name.into(),
                        attributes: attributes::DIRECTORY,
                    });
                }
            }
        }
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if path::wildcard_match(&name, mask) {
                let meta = std::fs::metadata(entry.path()).or_else(|_| entry.metadata())?;
                found.push(FoundFile {
                    name,
                    attributes: attributes_of(&meta),
                });
            }
        }
        // A fixed order (that of NTFS), so that results do not depend on the file system
        found.sort_by_cached_key(|f| (crate::strutil::fold(&f.name, true), f.name.clone()));
        out.extend(found);
        Ok(out)
    }

    fn create_temp_file(&mut self, original: &str) -> io::Result<String> {
        let prefix: String = original
            .chars()
            .map(|c| {
                if c.is_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .take(3)
            .collect();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
            ^ (u64::from(std::process::id()) << 32);
        for n in 0..1000u64 {
            let unique = seed.wrapping_add(n.wrapping_mul(0x9E37_79B9)) & 0xFFFF_FFFF;
            let file = std::env::temp_dir().join(format!("{prefix}{unique:X}.tmp"));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)
            {
                Ok(_) => return Ok(path::from_native(&file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Cannot create a temporary file",
        ))
    }

    fn env_var(&self, name: &str) -> Option<String> {
        if name.is_empty() || name.contains(['=', '\0']) {
            return None;
        }
        std::env::var_os(name)
            // Names are case-insensitive on Windows. Elsewhere, try that after an exact match fails
            .or_else(|| {
                std::env::vars_os()
                    .find(|(k, _)| same_text(&k.to_string_lossy(), name))
                    .map(|v| v.1)
            })
            .map(|v| v.to_string_lossy().into_owned())
    }

    fn system_dir(&self) -> Option<String> {
        #[cfg(windows)]
        return windows::system_dir();
        #[cfg(not(windows))]
        None
    }

    fn user_docs_dir(&self) -> Option<String> {
        #[cfg(windows)]
        return windows::documents_dir();
        #[cfg(not(windows))]
        {
            let set = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty());
            let dir = set("XDG_DOCUMENTS_DIR")
                .map(std::path::PathBuf::from)
                .or_else(|| set("HOME").map(|h| Path::new(&h).join("Documents")))?;
            Some(path::from_native(&dir))
        }
    }

    fn is_win64(&self) -> bool {
        cfg!(windows)
            && (cfg!(target_pointer_width = "64")
                || std::env::var_os("PROCESSOR_ARCHITEW6432").is_some())
    }

    fn now(&self) -> DateTime {
        local_time(std::time::SystemTime::now())
    }

    #[cfg(windows)]
    fn encode_ansi(&self, s: &str) -> Vec<u8> {
        windows::encode_ansi(s)
    }

    #[cfg(windows)]
    fn decode_ansi(&self, data: &[u8]) -> String {
        windows::decode_ansi(data)
    }

    fn read_registry(
        &self,
        root: u32,
        view: RegView,
        key: &str,
        name: &str,
    ) -> Result<Option<RegValue>, String> {
        #[cfg(windows)]
        return windows::read_registry(root, view, key, name);
        #[cfg(not(windows))]
        {
            let _ = (root, view, key, name);
            Err("ReadReg: the Windows registry is not available on this system".into())
        }
    }

    fn exec(&mut self, request: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError> {
        exec(request)
    }

    fn message(&mut self, message: &Message) -> bool {
        self.messages.push(message.clone());
        self.send(Event::Message(message))
    }

    fn reading_file(&mut self, path: &str) -> bool {
        self.send(Event::ReadingFile(path))
    }

    fn idle(&mut self) {
        self.send(Event::Idle);
    }
}

/// Splits arguments by the rules of the Microsoft C runtime.
#[cfg_attr(windows, allow(dead_code))]
fn split_args(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut quoted = false;
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            ' ' | '\t' if !quoted => out.extend(cur.take()),
            '\\' => {
                let n = c[i..].iter().take_while(|&&x| x == '\\').count();
                let arg = cur.get_or_insert_default();
                if c.get(i + n) == Some(&'"') {
                    arg.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        arg.push('"');
                        i += 1;
                    }
                } else {
                    arg.extend(std::iter::repeat_n('\\', n));
                }
                i += n - 1;
            }
            '"' => {
                let arg = cur.get_or_insert_default();
                if quoted && c.get(i + 1) == Some(&'"') {
                    arg.push('"');
                    i += 1;
                } else {
                    quoted = !quoted;
                }
            }
            x => cur.get_or_insert_default().push(x),
        }
        i += 1;
    }
    out.extend(cur);
    out
}

/// The first word of a command line is the program: up to the next quote if quoted, else up to a blank.
#[cfg_attr(windows, allow(dead_code))]
fn split_program(cmd: &str) -> (&str, &str) {
    let cmd = cmd.trim_start_matches([' ', '\t']);
    match cmd.strip_prefix('"') {
        Some(r) => r.split_once('"').unwrap_or((r, "")),
        None => cmd.split_at(cmd.find([' ', '\t']).unwrap_or(cmd.len())),
    }
}

#[cfg(windows)]
fn exec(request: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError> {
    windows::exec(request)
}

#[cfg(not(windows))]
fn exec(request: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError> {
    let unsupported = |m: String| ExecError::Unsupported(m);
    let (program, args) = if request.filename == ">" {
        split_program(&request.params)
    } else {
        (request.filename.trim_matches('"'), request.params.as_str())
    };
    let ext = path::extract_ext(program);
    if [".exe", ".com", ".bat", ".cmd", ".msi", ".ps1"]
        .iter()
        .any(|e| same_text(e, ext))
    {
        return Err(unsupported(format!(
            "Exec: \"{program}\" is a Windows program and cannot be run on this system"
        )));
    }
    let failed = |e: io::Error| unsupported(format!("Exec: cannot run \"{program}\": {e}"));
    let has_dir = program.contains(['\\', '/']);
    // A name without a directory is searched in PATH
    let native = if has_dir {
        path::to_native(program).map_err(failed)?
    } else {
        program.into()
    };
    let mut cmd = Command::new(native);
    cmd.args(split_args(args)).stdin(Stdio::null());
    let dir = if !request.working_dir.is_empty() {
        request.working_dir.as_str()
    } else if request.filename != ">" {
        path::extract_dir(program)
    } else {
        ""
    };
    if !dir.is_empty() {
        cmd.current_dir(path::to_native(dir).map_err(failed)?);
    }
    if !request.wait {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        cmd.spawn().map_err(failed)?;
        return Ok(Box::new(Detached));
    }
    let (reader, writer) = io::pipe().map_err(failed)?;
    cmd.stdout(writer.try_clone().map_err(failed)?)
        .stderr(writer);
    let child = cmd.spawn().map_err(failed)?;
    // Drop the parent's write ends, or reading never reaches the end
    drop(cmd);
    Ok(Box::new(Running::new(reader, StdChild(child))))
}

/// A process that is not waited for; it counts as ended once started.
struct Detached;

impl ExecProcess for Detached {
    fn next_event(&mut self) -> io::Result<ExecEvent> {
        Ok(ExecEvent::Exited(0))
    }
}

/// A process whose exit code can be polled.
trait PollExit {
    fn poll_exit(&mut self) -> io::Result<Option<i32>>;
}

#[cfg_attr(windows, allow(dead_code))]
struct StdChild(Child);

impl PollExit for StdChild {
    fn poll_exit(&mut self) -> io::Result<Option<i32>> {
        Ok(self.0.try_wait()?.map(|s| s.code().unwrap_or(-1)))
    }
}

const MAX_OUTPUT_BYTES: usize = 10_000_000;
const MAX_OUTPUT_LINES: usize = 1_000_000;

struct Running<P> {
    child: P,
    lines: Option<Receiver<ExecEvent>>,
    exit: Option<i32>,
}

impl<P: PollExit> Running<P> {
    fn new(reader: impl io::Read + Send + 'static, child: P) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || read_output(reader, |e| tx.send(e).is_ok()));
        Running {
            child,
            lines: Some(rx),
            exit: None,
        }
    }
}

/// Reads the combined output line by line, with the limits of the original's `TCreateProcessOutputReader`.
fn read_output(mut r: impl io::Read, mut send: impl FnMut(ExecEvent) -> bool) {
    let mut buf = [0u8; 8192];
    let mut pending: Vec<u8> = Vec::new();
    let (mut bytes, mut lines) = (0, 0);
    let text = |b: &[u8]| ExecEvent::Line(String::from_utf8_lossy(b).into_owned());
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n.min(MAX_OUTPUT_BYTES - bytes),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                send(ExecEvent::Problem(format!(
                    "OutputReader: ReadFile failed ({e})."
                )));
                break;
            }
        };
        bytes += n;
        // What is left over has no line break except maybe a CR at its end, so do not scan it again
        let mut scan = pending.len().saturating_sub(1);
        pending.extend_from_slice(&buf[..n]);
        while lines < MAX_OUTPUT_LINES {
            let eol = pending[scan..]
                .iter()
                .position(|b| matches!(b, b'\r' | b'\n'));
            // A CR at the end of the buffer may be half of a CRLF; leave it for the next round
            let Some(p) = eol.map(|p| p + scan) else {
                break;
            };
            scan = 0;
            let cr = pending[p] == b'\r';
            if cr && p + 1 == pending.len() {
                break;
            }
            if !send(text(&pending[..p])) {
                return;
            }
            lines += 1;
            let skip = p + if cr && pending[p + 1] == b'\n' { 2 } else { 1 };
            pending.drain(..skip);
        }
        let limit = if bytes >= MAX_OUTPUT_BYTES {
            Some(("length", MAX_OUTPUT_BYTES))
        } else if lines >= MAX_OUTPUT_LINES {
            Some(("lines", MAX_OUTPUT_LINES))
        } else {
            None
        };
        if let Some((what, max)) = limit {
            send(ExecEvent::Problem(format!(
                "OutputReader: Maximum output {what} ({max}) reached, ignoring remainder."
            )));
            return;
        }
    }
    if pending.last() == Some(&b'\r') {
        pending.pop();
        send(text(&pending));
    } else if !pending.is_empty() {
        send(text(&pending));
    }
}

impl<P: PollExit> ExecProcess for Running<P> {
    fn next_event(&mut self) -> io::Result<ExecEvent> {
        let wait = Duration::from_millis(50);
        match self.lines.as_ref().map(|l| l.recv_timeout(wait)) {
            Some(Ok(e)) => return Ok(e),
            // Grandchildren may keep the pipe open; do not wait for them once the process has ended
            Some(Err(RecvTimeoutError::Timeout)) if self.exit.is_none() => {}
            _ => self.lines = None,
        }
        if self.exit.is_none() {
            self.exit = self.child.poll_exit()?;
            if self.exit.is_none() && self.lines.is_none() {
                std::thread::sleep(wait);
            }
        }
        Ok(match self.exit {
            Some(code) if self.lines.is_none() => ExecEvent::Exited(code),
            _ => ExecEvent::Idle,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argument_splitting() {
        assert_eq!(
            split_args(r#"a "b c" d\e "x\"y" "q""r" """#),
            ["a", "b c", r"d\e", "x\"y", "q\"r", ""]
        );
        assert_eq!(split_args(r#""c:\dir\\" z"#), [r"c:\dir\", "z"]);
        assert_eq!(split_program(r#" "a b" c"#), ("a b", " c"));
        assert_eq!(split_program("git x"), ("git", " x"));
    }

    #[test]
    fn output_lines() {
        let mut v = Vec::new();
        read_output(&b"a\r\nb\rc\n\nlast\r"[..], |e| {
            v.push(e);
            true
        });
        let lines: Vec<_> = v
            .into_iter()
            .map(|e| match e {
                ExecEvent::Line(l) => l,
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(lines, ["a", "b", "c", "", "last"]);
    }

    #[test]
    fn output_limit() {
        let mut problems = Vec::new();
        read_output(io::repeat(b'x'), |e| {
            problems.push(e);
            true
        });
        assert_eq!(
            problems,
            [ExecEvent::Problem(
                "OutputReader: Maximum output length (10000000) reached, ignoring remainder."
                    .into()
            )]
        );
    }

    #[test]
    fn decoding() {
        assert_eq!(decode_any(b"\xFF\xFEa\0", decode_cp1252), "a");
        assert_eq!(decode_any("\u{FEFF}é".as_bytes(), decode_cp1252), "é");
        assert_eq!(decode_any(b"\xE9", decode_cp1252), "é");
    }
}
