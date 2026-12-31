// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! A compile that reports to the callback of the program that called the DLL.

use std::{
    any::Any,
    panic::{self, AssertUnwindSafe},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use iss::number::str_to_bool;
use iss_compiler::{
    CompileError, Host, IncludedFile, Options, Outcome, Position, Progress, SignTool, compile,
};

use crate::abi::{self, CallbackData, Params};

/// The state of the lock is that of the process, as in the original.
static COMPILING: AtomicBool = AtomicBool::new(false);

/// Holds the lock until it is dropped.
struct Lock;

impl Lock {
    fn acquire() -> Option<Self> {
        (!COMPILING.swap(true, Ordering::Acquire)).then_some(Self)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        COMPILING.store(false, Ordering::Release);
    }
}

/// Reads a text up to its null character.
///
/// # Safety
///
/// `text` points to a text that ends with a null character.
unsafe fn read(text: *const u16) -> String {
    let mut units = Vec::new();
    let mut at = text;
    loop {
        // SAFETY: The caller promises that a null character ends the text, and the loop stops there.
        let unit = unsafe { at.read_unaligned() };
        if unit == 0 {
            return String::from_utf16_lossy(&units);
        }
        units.push(unit);
        // SAFETY: The text goes on, as this was not its end.
        at = unsafe { at.add(1) };
    }
}

/// Makes a text for the caller. It ends at the first null character, as all readers stop there.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The program that called the DLL.
struct Caller {
    callback: abi::Callback,
    app_data: isize,
    /// Why the compile has to stop, when the caller did not ask for it.
    failure: Option<String>,
    /// The last progress of the compression.
    compress_progress: u32,
    /// When the compression started.
    started: Option<Instant>,
}

impl Caller {
    fn call(&self, code: i32, data: &mut CallbackData) -> i32 {
        // SAFETY: The caller gave the function for this, and `data` has the field that belongs to the code.
        unsafe { (self.callback)(code, data, self.app_data) }
    }

    /// Calls the callback, and returns whether to go on.
    fn ask(&mut self, code: i32, data: &mut CallbackData) -> bool {
        match self.call(code, data) {
            abi::CONTINUE => true,
            abi::REQUEST_ABORT => false,
            _ => {
                self.failure = Some("CallbackProc return code invalid.".to_owned());
                false
            }
        }
    }

    /// Reads the script, or returns `None` when the caller stops.
    fn read_script(&mut self) -> Option<String> {
        let mut script = String::new();
        loop {
            let mut data = CallbackData {
                read_script: abi::ReadScript {
                    reset: i32::from(script.is_empty()),
                    line_read: ptr::null(),
                },
            };
            if !self.ask(abi::READ_SCRIPT, &mut data) {
                return None;
            }
            // SAFETY: This is the field for the code, and both of its parts were set.
            let line = unsafe { data.read_script.line_read };
            if line.is_null() {
                return Some(script);
            }
            // SAFETY: The caller returned a line, which ends with a null character.
            let line = unsafe { read(line) };
            // What the caller calls one line has to stay one, or the numbers of those after it would be wrong.
            script.push_str(&line.replace(['\r', '\n'], " "));
            script.push_str("\r\n");
        }
    }

    fn preprocessed(&self, script: &str, files: &[IncludedFile]) {
        let script = wide(script);
        let mut names: Vec<u16> = files.iter().flat_map(|file| wide(&file.path)).collect();
        names.push(0);
        let times: Vec<u64> = files.iter().map(|file| file_time(file.modified)).collect();
        let mut data = CallbackData {
            preproc: abi::Preproc {
                preprocessed_script: script.as_ptr(),
                included_filenames: names.as_ptr(),
                included_files_last_write_times: if times.is_empty() {
                    ptr::null()
                } else {
                    times.as_ptr()
                },
            },
        };
        self.call(abi::NOTIFY_PREPROC, &mut data);
    }

    fn succeeded(&self, installer: &str) {
        let installer = wide(installer);
        let debug_info = debug_info();
        let mut data = CallbackData {
            success: abi::Success {
                output_exe_filename: installer.as_ptr(),
                debug_info: debug_info.as_ptr(),
                debug_info_size: debug_info.len() as u32,
            },
        };
        self.call(abi::NOTIFY_SUCCESS, &mut data);
    }

    fn failed(&self, error: &CompileError) {
        let mut data = abi::Error {
            message: ptr::null(),
            filename: ptr::null(),
            line: 0,
        };
        let (text, file);
        if let CompileError::Failed { message, position } = error {
            (text, file) = (wide(message), wide(&position.file));
            data.message = text.as_ptr();
            if !position.file.is_empty() {
                data.filename = file.as_ptr();
            }
            data.line = i32::try_from(position.line).unwrap_or(i32::MAX);
        }
        self.call(abi::NOTIFY_ERROR, &mut CallbackData { error: data });
    }
}

impl Host for Caller {
    fn status(&mut self, message: &str, warning: bool) -> bool {
        let message = wide(message);
        let status = abi::Status {
            message: message.as_ptr(),
            warning: i32::from(warning),
        };
        self.ask(abi::NOTIFY_STATUS, &mut CallbackData { status })
    }

    fn progress(&mut self, progress: Progress) -> bool {
        const MAX: u32 = 1024;
        let mut idle = abi::Idle {
            // It stays when the compression is over.
            compress_progress: self.compress_progress,
            compress_progress_max: MAX,
            seconds_remaining: -1,
            bytes_compressed_per_second: 0,
        };
        if progress.done > 0 && progress.total > 0 {
            let part = u128::from(progress.done) * u128::from(MAX) / u128::from(progress.total);
            idle.compress_progress = u32::try_from(part).unwrap_or(MAX).min(MAX);
            self.compress_progress = idle.compress_progress;
            let elapsed = self
                .started
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_millis();
            // Before that, the speed says little.
            if elapsed >= 1000 {
                let speed = u128::from(progress.done) * 1000 / elapsed;
                idle.bytes_compressed_per_second = u32::try_from(speed).unwrap_or(u32::MAX);
                let left = progress.total.saturating_sub(progress.done);
                if left == 0 {
                    idle.seconds_remaining = 0;
                } else if speed > 0 {
                    let seconds = left.div_ceil(idle.bytes_compressed_per_second.into());
                    idle.seconds_remaining = i32::try_from(seconds).unwrap_or(i32::MAX);
                }
            }
        }
        self.ask(abi::NOTIFY_IDLE, &mut CallbackData { idle })
    }

    fn failure(&mut self) -> Option<String> {
        self.failure.take()
    }
}

/// Converts a time to a `FILETIME`: the tenths of microseconds since 1601. An unknown time is 0.
fn file_time(time: Option<SystemTime>) -> u64 {
    const EPOCH: u64 = 11_644_473_600 * 10_000_000;
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|time| u64::try_from(time.as_nanos() / 100).ok())
        .map_or(0, |time| time + EPOCH)
}

/// Information for a debugger that names no line and no variable, as our installers cannot be debugged.
fn debug_info() -> Vec<u8> {
    const ID: u32 = 0x6478_7369;
    const VERSION: u32 = 5;
    // The counts of entries for lines and variables, and the sizes of the code and of what belongs to it.
    [ID, VERSION, 0, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

/// The value of an option, whose name may be in any case.
fn option_value<'a>(option: &'a str, name: &str) -> Option<&'a str> {
    let (start, value) = option.split_at_checked(name.len())?;
    start.eq_ignore_ascii_case(name).then_some(value)
}

/// Reads the options, or returns `None` when one of them is not valid.
///
/// # Safety
///
/// `text` points to texts that each end with a null character, and one more null character after the last.
unsafe fn read_options(mut text: *const u16, options: &mut Options) -> Option<()> {
    loop {
        // SAFETY: The caller promises a list of texts, and an empty one at its end.
        let option = unsafe { read(text) };
        if option.is_empty() {
            return Some(());
        }
        // A half of a surrogate pair reads as one unit too, so this is the length that the text has.
        // SAFETY: The next text, or the end of the list, follows the null character.
        text = unsafe { text.add(option.encode_utf16().count() + 1) };
        let value = |name| option_value(&option, name);
        if let Some(value) = value("Output=") {
            options.output = Some(str_to_bool(value)?);
        } else if let Some(value) = value("OutputDir=") {
            options.output_dir = Some(value.to_owned());
        } else if let Some(value) = value("OutputBaseFilename=") {
            options.output_base_filename = Some(value.to_owned());
        } else if let Some(value) = value("SignTool-") {
            let (name, command) = value.split_once('=')?;
            options.sign_tools.push(SignTool {
                name: name.to_owned(),
                command: command.to_owned(),
            });
        } else if let Some(value) = value("NoCompression=") {
            options.no_compression = str_to_bool(value)?;
        } else if let Some(value) = value("NoSigning=") {
            options.no_signing = str_to_bool(value)?;
        } else if let Some(value) = value("NoSignCheck=") {
            options.no_sign_check = str_to_bool(value)?;
        } else if let Some(value) = value("PreprocessOnly=") {
            options.preprocess_only = str_to_bool(value)?;
        } else if value("ISPP:").is_some() {
            // The preprocessor refuses what it does not know.
            let (name, value) = option.split_once('=').unwrap_or((&option, ""));
            options
                .preprocessor_options
                .push((name.to_owned(), value.to_owned()));
        } else {
            return None;
        }
    }
}

/// Returns the callback if it and the size are valid.
pub(crate) fn check(size: u32, callback: Option<abi::Callback>) -> Option<abi::Callback> {
    let is_known = size == size_of::<Params>() as u32 || size == abi::OLD_PARAMS_SIZE;
    callback.filter(|_| is_known)
}

/// Compiles a script. `own_dir` is the directory that applies without one for the compiler.
///
/// # Safety
///
/// `params` points to a structure of the size that its first field has, whose texts are valid.
pub(crate) unsafe fn compile_script(
    params: *const Params,
    own_dir: impl FnOnce() -> String,
) -> i32 {
    // SAFETY: Both sizes have these fields.
    let (size, callback) = unsafe {
        (
            (&raw const (*params).size).read_unaligned(),
            (&raw const (*params).callback).read_unaligned(),
        )
    };
    let Some(callback) = check(size, callback) else {
        return abi::INVALID_PARAM;
    };
    // SAFETY: The size is valid, and only the options are missing in the old structure.
    let (compiler_path, source_path, app_data) = unsafe {
        (
            (&raw const (*params).compiler_path).read_unaligned(),
            (&raw const (*params).source_path).read_unaligned(),
            (&raw const (*params).app_data).read_unaligned(),
        )
    };
    let Some(_lock) = Lock::acquire() else {
        return abi::CONCURRENT_CALL;
    };

    let mut options = Options::default();
    options.compiler_dir = if compiler_path.is_null() {
        own_dir()
    } else {
        // SAFETY: The caller promises that the texts are valid.
        unsafe { read(compiler_path) }
    };
    if !source_path.is_null() {
        // SAFETY: As above.
        options.source_dir = unsafe { read(source_path) };
    }
    if size != abi::OLD_PARAMS_SIZE {
        // SAFETY: The structure has the size with options.
        let list = unsafe { (&raw const (*params).options).read_unaligned() };
        // SAFETY: The caller promises that the texts are valid.
        if !list.is_null() && unsafe { read_options(list, &mut options) }.is_none() {
            return abi::INVALID_PARAM;
        }
    }

    let mut caller = Caller {
        callback,
        app_data,
        failure: None,
        compress_progress: 0,
        started: None,
    };
    // A panic must not go through the frames of the caller, which may be of any language.
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| run(options, &mut caller)));
    let outcome = outcome.map_err(|panic| CompileError::Failed {
        message: format!("Internal error: {}", panic_message(&*panic)),
        position: Position::default(),
    });
    let result = match outcome {
        Ok(outcome) => {
            caller.preprocessed(
                &outcome.preprocessed.unwrap_or_default(),
                &outcome.included_files,
            );
            outcome.result
        }
        Err(error) => {
            caller.preprocessed("", &[]);
            Err(error)
        }
    };
    match result {
        Ok(installer) => {
            caller.succeeded(&installer.unwrap_or_default());
            abi::NO_ERROR
        }
        Err(error) => {
            caller.failed(&error);
            abi::COMPILE_FAILURE
        }
    }
}

/// Reads the script from the caller, and compiles it.
fn run(mut options: Options, caller: &mut Caller) -> Outcome {
    match caller.read_script() {
        Some(script) => {
            options.script = script;
            compile(options, caller)
        }
        None => Outcome::failed(match caller.failure.take() {
            Some(message) => CompileError::Failed {
                message,
                position: Position::default(),
            },
            None => CompileError::Aborted,
        }),
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> &str {
    match (panic.downcast_ref::<&str>(), panic.downcast_ref::<String>()) {
        (Some(text), _) => text,
        (_, Some(text)) => text,
        _ => "unknown",
    }
}
