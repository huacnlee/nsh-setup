// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Other programs.

use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_BROKEN_PIPE, GENERIC_READ, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT,
        INVALID_HANDLE_VALUE, SetHandleInformation, WAIT_TIMEOUT,
    },
    Security::{
        InitializeSecurityDescriptor, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
        SetSecurityDescriptorDacl,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, SYNCHRONIZE,
    },
    System::{
        Pipes::{CreatePipe, PeekNamedPipe},
        Threading::{
            CREATE_DEFAULT_ERROR_MODE, CREATE_NO_WINDOW, CreateMutexW, CreateProcessW,
            GetExitCodeProcess, INFINITE, OpenMutexW, PROCESS_INFORMATION, ReleaseMutex,
            STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForInputIdle,
        },
    },
    UI::Shell::{
        SEE_MASK_FLAG_DDEWAIT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        ShellExecuteExW,
    },
};

use crate::{
    error::{Code, Result},
    messages::{Woken, wait},
    system,
    text::{wide, wide_zero},
};

/// How long to wait for a program.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wait {
    /// Not at all.
    No,
    /// Until it ends.
    UntilTerminated,
    /// Until it waits for input.
    UntilIdle,
}

/// Gets what a program writes, line by line.
pub trait Output {
    /// Gets a line. `error` tells that the line is not from the program, but says why reading failed. `first` is
    /// for the first line of the program.
    fn line(&mut self, text: &str, error: bool, first: bool);

    /// Gets a line of the errors of the program. Unless `separate` is true, they come as other lines do.
    fn error_line(&mut self, text: &str, first: bool) {
        self.line(text, false, first);
    }

    /// Whether the errors come through a pipe of their own.
    fn separate(&self) -> bool {
        false
    }
}

/// What happens while this thread waits.
pub type Idle<'a> = &'a mut dyn FnMut();

const STILL_ACTIVE: u32 = 259;
const MAX_BYTES: usize = 10_000_000;
const MAX_LINES: usize = 1_000_000;

/// A handle that closes itself.
pub(crate) struct Handle(pub(crate) HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: the handle is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn inheritable() -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    }
}

/// The device that has nothing to read and forgets what is written. Without it as the input, a program could wait
/// for keys on a console that nobody sees.
fn nul() -> Option<Handle> {
    let attributes = inheritable();
    // SAFETY: the text ends with a zero.
    let handle = unsafe {
        CreateFileW(
            wide_zero(r"\\.\NUL").as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &raw const attributes,
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    (handle != INVALID_HANDLE_VALUE).then_some(Handle(handle))
}

/// One end of a pipe, and the line that is not complete yet.
struct Reader {
    pipe: Option<Handle>,
    rest: Vec<u8>,
}

impl Reader {
    /// Creates a pipe. Returns the end to read from and the one for the program.
    fn new() -> Result<(Self, Handle)> {
        let attributes = inheritable();
        let (mut read, mut write) = (null_mut(), null_mut());
        // SAFETY: Windows writes both handles, or none.
        unsafe {
            Code::check(CreatePipe(
                &raw mut read,
                &raw mut write,
                &raw const attributes,
                0,
            ))?;
            SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);
        }
        let reader = Self {
            pipe: Some(Handle(read)),
            rest: Vec::new(),
        };
        Ok((reader, Handle(write)))
    }

    /// Takes the next line that is complete.
    fn take_line(&mut self, last: bool) -> Option<Vec<u8>> {
        let end = self.rest.iter().position(|b| matches!(b, b'\r' | b'\n'))?;
        // A line feed may still follow.
        if self.rest[end] == b'\r' && end + 1 == self.rest.len() && !last {
            return None;
        }
        let two = self.rest[end..].starts_with(b"\r\n");
        let mut line: Vec<u8> = self.rest.drain(..=end + usize::from(two)).collect();
        line.truncate(end);
        Some(line)
    }
}

/// The pipes of a program, and how much came through them.
struct Capture<'a> {
    output: &'a mut dyn Output,
    readers: Vec<Reader>,
    bytes: usize,
    lines: usize,
    first: bool,
}

/// Decodes what a program wrote: UTF-8, or else the code page of the system.
fn decode(line: &[u8]) -> String {
    match std::str::from_utf8(line) {
        Ok(text) => text.to_owned(),
        Err(_) => crate::system::from_ansi(line),
    }
}

impl Capture<'_> {
    fn send(&mut self, index: usize, line: &[u8]) {
        let text = decode(line);
        let first = std::mem::take(&mut self.first);
        match index {
            0 => self.output.line(&text, false, first),
            _ => self.output.error_line(&text, first),
        }
        self.lines += 1;
    }

    fn fail(&mut self, text: &str) {
        self.output
            .line(&format!("OutputReader: {text}"), true, false);
    }

    fn limit_reached(&self) -> bool {
        self.bytes >= MAX_BYTES || self.lines >= MAX_LINES
    }

    /// Reads what is there. Does not wait for more.
    fn read(&mut self, last: bool) {
        for index in 0..self.readers.len() {
            self.read_one(index, last);
            if last && !self.readers[index].rest.is_empty() {
                let line = std::mem::take(&mut self.readers[index].rest);
                let line = line.strip_suffix(b"\r").unwrap_or(&line);
                self.send(index, line);
            }
        }
    }

    fn read_one(&mut self, index: usize, last: bool) {
        let Some(pipe) = &self.readers[index].pipe else {
            return;
        };
        let handle = pipe.0;
        let mut available = 0;
        // SAFETY: the buffer is as large as said.
        let data = unsafe {
            if PeekNamedPipe(
                handle,
                null_mut(),
                0,
                null_mut(),
                &raw mut available,
                null_mut(),
            ) == 0
            {
                Err(("PeekNamedPipe", Code::last()))
            } else if available == 0 {
                return;
            } else {
                let mut data = vec![0; (available as usize).min(MAX_BYTES - self.bytes)];
                let mut read = 0;
                match ReadFile(
                    handle,
                    data.as_mut_ptr(),
                    data.len() as u32,
                    &raw mut read,
                    null_mut(),
                ) {
                    0 => Err(("ReadFile", Code::last())),
                    _ => {
                        data.truncate(read as usize);
                        Ok(data)
                    }
                }
            }
        };
        match data {
            Err((function, code)) => {
                self.readers[index].pipe = None;
                if code.0 != ERROR_BROKEN_PIPE {
                    self.readers[index].rest.clear();
                    self.fail(&format!("{function} failed ({}).", code.0));
                }
            }
            Ok(data) => {
                self.bytes += data.len();
                self.readers[index].rest.extend(data);
                while self.lines < MAX_LINES
                    && let Some(line) = self.readers[index].take_line(last)
                {
                    self.send(index, &line);
                }
                if self.limit_reached() {
                    // Closing the pipes makes the program's next write fail, instead of waiting forever.
                    for reader in &mut self.readers {
                        reader.pipe = None;
                        reader.rest.clear();
                    }
                    let text = match self.bytes >= MAX_BYTES {
                        true => format!(
                            "Maximum output length ({MAX_BYTES}) reached, ignoring remainder."
                        ),
                        false => format!(
                            "Maximum output lines ({MAX_LINES}) reached, ignoring remainder."
                        ),
                    };
                    self.fail(&text);
                }
            }
        }
    }
}

/// Waits for a program, and returns its exit code, or 259 when it still runs.
fn finish(
    process: Handle,
    wait_for: Wait,
    idle: Idle<'_>,
    mut capture: Option<Capture<'_>>,
) -> u32 {
    match wait_for {
        Wait::No => {}
        Wait::UntilIdle => loop {
            idle();
            // SAFETY: the handle is open.
            if unsafe { WaitForInputIdle(process.0, 50) } != WAIT_TIMEOUT {
                break;
            }
        },
        Wait::UntilTerminated => {
            let time = if capture.is_some() { 50 } else { INFINITE };
            let mut woken = Woken::Message;
            while woken != Woken::Object {
                if woken == Woken::Message {
                    idle();
                }
                if let Some(capture) = &mut capture {
                    capture.read(false);
                }
                woken = wait(process.0, time);
            }
            idle();
            if let Some(capture) = &mut capture {
                capture.read(true);
            }
        }
    }
    let mut code = 0;
    // SAFETY: the handle is open.
    match unsafe { GetExitCodeProcess(process.0, &raw mut code) } {
        0 => u32::MAX,
        _ => code,
    }
}

/// A program to run.
#[derive(Clone, Debug)]
pub struct Command<'a> {
    /// The program, or `>` when `parameters` is the whole command line.
    pub filename: &'a str,
    /// Its command line.
    pub parameters: &'a str,
    /// Its current directory. When empty, that of the program.
    pub directory: &'a str,
    /// How long to wait for it.
    pub wait: Wait,
    /// How to show its window.
    pub show: i32,
    /// Whether to run it without a console, when waiting for its end.
    pub hide_console: bool,
    /// Whether a 32-bit process shows the program the files of 64-bit Windows.
    pub native_files: bool,
}

/// The directory in a path, without the backslash at its end.
fn directory_of(path: &str) -> &str {
    match path.rfind(['\\', '/', ':']) {
        Some(at) if path.as_bytes()[at] == b':' || path[..at].ends_with(':') => &path[..=at],
        Some(at) => &path[..at],
        None => "",
    }
}

fn is_batch(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.ends_with(".bat") || path.ends_with(".cmd")
}

impl Command<'_> {
    fn line(&self) -> String {
        if self.filename == ">" {
            return self.parameters.to_owned();
        }
        let mut line = format!("\"{}\"", self.filename);
        if !self.parameters.is_empty() {
            line.push(' ');
            line.push_str(self.parameters);
        }
        if is_batch(self.filename) {
            // The command processor needs quotes around the whole line when there are any inside of it.
            line = format!(
                "\"{}\\cmd.exe\" /C \"{line}\"",
                crate::system::system_directory()
            );
        }
        line
    }

    fn directory(&self) -> String {
        let own = match self.filename {
            ">" => "",
            filename => directory_of(filename),
        };
        match (self.directory, own) {
            ("", "") => crate::system::system_directory(),
            ("", own) => own.to_owned(),
            (given, _) => given.to_owned(),
        }
    }

    /// Runs the program, and returns its exit code, or 259 when it still runs.
    pub fn run(&self, output: Option<&mut dyn Output>, idle: Idle<'_>) -> Result<u32> {
        let mut line: Vec<u16> = wide(self.line());
        line.push(0);
        let directory = wide_zero(self.directory());
        let mut startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: self.show as u16,
            ..Default::default()
        };
        let mut flags = CREATE_DEFAULT_ERROR_MODE;
        let mut capture = None;
        // The ends of the program, which have to be closed here after it started.
        let mut ends = Vec::new();
        let no_console =
            self.wait == Wait::UntilTerminated && (output.is_some() || self.hide_console);
        if no_console {
            flags |= CREATE_NO_WINDOW;
            let nul = nul();
            let nul_handle = nul.as_ref().map_or(null_mut(), |handle| handle.0);
            if let Some(output) = output {
                let (reader, end) = Reader::new()?;
                startup.hStdOutput = end.0;
                startup.hStdError = end.0;
                let mut readers = vec![reader];
                ends.push(end);
                if output.separate() {
                    let (reader, end) = Reader::new()?;
                    startup.hStdError = end.0;
                    readers.push(reader);
                    ends.push(end);
                }
                startup.dwFlags |= STARTF_USESTDHANDLES;
                capture = Some(Capture {
                    output,
                    readers,
                    bytes: 0,
                    lines: 0,
                    first: true,
                });
            } else if nul.is_some() {
                startup.dwFlags |= STARTF_USESTDHANDLES;
                startup.hStdOutput = nul_handle;
                startup.hStdError = nul_handle;
            }
            startup.hStdInput = nul_handle;
            ends.extend(nul);
        }
        let mut process = PROCESS_INFORMATION::default();
        let files = system::NativeFiles::show(self.native_files)?;
        // SAFETY: the texts end with a zero, and the handle of the thread is closed once.
        unsafe {
            Code::check(CreateProcessW(
                null(),
                line.as_mut_ptr(),
                null(),
                null(),
                no_console.into(),
                flags,
                null(),
                directory.as_ptr(),
                &raw const startup,
                &raw mut process,
            ))?;
            CloseHandle(process.hThread);
        }
        drop(files);
        drop(ends);
        Ok(finish(Handle(process.hProcess), self.wait, idle, capture))
    }

    /// Opens a file or program as the shell does, with a verb such as `open`. Returns its exit code, or 259 when it
    /// still runs, or when the shell does not say.
    pub fn open(&self, verb: &str, idle: Idle<'_>) -> Result<u32> {
        let verb = wide_zero(verb);
        let file = wide_zero(self.filename);
        let parameters = wide_zero(self.parameters);
        let directory = match (self.directory, directory_of(self.filename)) {
            ("", "") => crate::system::system_directory(),
            ("", own) => own.to_owned(),
            (given, _) => given.to_owned(),
        };
        let directory = wide_zero(directory);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_FLAG_DDEWAIT | SEE_MASK_NOCLOSEPROCESS,
            lpVerb: if verb.len() > 1 {
                verb.as_ptr()
            } else {
                null()
            },
            lpFile: file.as_ptr(),
            lpParameters: parameters.as_ptr(),
            lpDirectory: directory.as_ptr(),
            nShow: self.show,
            ..Default::default()
        };
        // SAFETY: the texts end with a zero.
        Code::check(unsafe { ShellExecuteExW(&raw mut info) })?;
        match info.hProcess.is_null() {
            true => Ok(STILL_ACTIVE),
            false => Ok(finish(Handle(info.hProcess), self.wait, idle, None)),
        }
    }
}

/// Whether there is a mutex.
pub fn mutex_exists(name: &str) -> bool {
    // SAFETY: the text ends with a zero.
    let handle = unsafe { OpenMutexW(SYNCHRONIZE, 0, wide_zero(name).as_ptr()) };
    !Handle(handle).0.is_null()
}

/// Creates a mutex that every user can see, for as long as this program runs.
pub fn create_mutex(name: &str) {
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    // SAFETY: the descriptor lives until the mutex is created. The handle is left open on purpose.
    unsafe {
        let descriptor = (&raw mut descriptor).cast();
        InitializeSecurityDescriptor(descriptor, 1);
        SetSecurityDescriptorDacl(descriptor, 1, null(), 0);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        CreateMutexW(&raw const attributes, 0, wide_zero(name).as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lines(Vec<(String, bool)>);

    impl Output for Lines {
        fn line(&mut self, text: &str, error: bool, first: bool) {
            assert!(!error, "{text}");
            self.0.push((text.to_owned(), first));
        }
    }

    #[test]
    fn captures_lines() {
        let mut lines = Lines(Vec::new());
        let command = Command {
            filename: ">",
            parameters: "cmd.exe /c echo one& echo two& exit 3",
            directory: "",
            wait: Wait::UntilTerminated,
            show: 0,
            hide_console: false,
            native_files: false,
        };
        assert_eq!(command.run(Some(&mut lines), &mut || {}), Ok(3));
        assert_eq!(
            lines.0,
            [("one".to_owned(), true), ("two".to_owned(), false)]
        );
    }

    #[test]
    fn finds_directories() {
        for (path, directory) in [
            (r"C:\a\b.exe", r"C:\a"),
            (r"C:\b.exe", r"C:\"),
            ("b.exe", ""),
            ("C:b.exe", "C:"),
        ] {
            assert_eq!(directory_of(path), directory);
        }
    }
}

/// A mutex that this thread owns.
pub struct OwnedMutex(Handle);

impl OwnedMutex {
    /// Creates a mutex, and waits until no other thread owns it.
    pub fn acquire(name: &str) -> Option<Self> {
        // SAFETY: the name ends with a zero.
        let handle = unsafe { CreateMutexW(null(), 0, wide_zero(name).as_ptr()) };
        if handle.is_null() {
            return None;
        }
        let mutex = Self(Handle(handle));
        while wait(handle, INFINITE) == Woken::Message {
            crate::messages::process_messages();
        }
        Some(mutex)
    }
}

impl Drop for OwnedMutex {
    fn drop(&mut self) {
        // SAFETY: the handle is closed after this.
        unsafe { ReleaseMutex(self.0.0) };
    }
}
