// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The types that the DLL and its callers share, with the layout that the original has.
//!
//! Texts are UTF-16, except with `ISDllCompileScript`, where they are in the code page of the system.

use std::ffi::c_char;

/// The callback is to give the next line of the script.
pub const READ_SCRIPT: i32 = 1;
/// The callback gets a line of the log, or a warning.
pub const NOTIFY_STATUS: i32 = 2;
/// The callback gets the progress, often.
pub const NOTIFY_IDLE: i32 = 3;
/// The compile succeeded.
pub const NOTIFY_SUCCESS: i32 = 4;
/// The compile failed, or the callback stopped it.
pub const NOTIFY_ERROR: i32 = 5;
/// The callback gets what the preprocessor made. It comes before the success or error.
pub const NOTIFY_PREPROC: i32 = 6;

/// The callback returns this to go on.
pub const CONTINUE: i32 = 0;
/// The callback returns this to stop the compile.
pub const REQUEST_ABORT: i32 = 1;

/// The script compiled.
pub const NO_ERROR: i32 = 0;
/// The parameters or options are not valid. The callback was not called.
pub const INVALID_PARAM: i32 = 1;
/// The compile failed, or the callback stopped it.
pub const COMPILE_FAILURE: i32 = 2;
/// The process is compiling already.
pub const CONCURRENT_CALL: i32 = 3;

/// The data of [`READ_SCRIPT`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ReadScript {
    /// Not 0 for the first line.
    pub reset: i32,
    /// Out: the line, valid until the next call, or null after the last one.
    pub line_read: *const u16,
}

/// The data of [`NOTIFY_STATUS`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Status {
    /// The text.
    pub message: *const u16,
    /// Not 0 for a warning.
    pub warning: i32,
}

/// The data of [`NOTIFY_IDLE`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Idle {
    /// How much is compressed, of `compress_progress_max`.
    pub compress_progress: u32,
    /// The value of `compress_progress` at the end.
    pub compress_progress_max: u32,
    /// The time that is left, or -1 when it is not known.
    pub seconds_remaining: i32,
    /// The speed, or 0 when it is not known.
    pub bytes_compressed_per_second: u32,
}

/// The data of [`NOTIFY_PREPROC`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Preproc {
    /// The script after preprocessing. It is empty when that failed.
    pub preprocessed_script: *const u16,
    /// The included files, each with a null character at its end, and one more after the last.
    pub included_filenames: *const u16,
    /// When each included file was last changed, as a `FILETIME`, or 0 if that is not known. Null without files.
    pub included_files_last_write_times: *const u64,
}

/// The data of [`NOTIFY_SUCCESS`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Success {
    /// The path of the installer, or an empty text when output is disabled.
    pub output_exe_filename: *const u16,
    /// What a debugger needs to know of the script.
    pub debug_info: *const u8,
    /// The size of `debug_info` in bytes.
    pub debug_info_size: u32,
}

/// The data of [`NOTIFY_ERROR`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Error {
    /// The message, or null when the callback stopped the compile.
    pub message: *const u16,
    /// The file with the error, or null for the main script.
    pub filename: *const u16,
    /// The line, or 0 if the error belongs to none.
    pub line: i32,
}

/// What the callback gets. The code says which of the fields is valid.
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(missing_docs, reason = "the types say it")]
pub union CallbackData {
    pub read_script: ReadScript,
    pub status: Status,
    pub idle: Idle,
    pub preproc: Preproc,
    pub success: Success,
    pub error: Error,
}

/// The function that the compiler calls with a code, the data for it, and [`Params::app_data`].
pub type Callback =
    unsafe extern "system" fn(code: i32, data: *mut CallbackData, app_data: isize) -> i32;

/// What to compile.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// The size of this structure, or [`OLD_PARAMS_SIZE`].
    pub size: u32,
    /// The directory of the compiler's files, or null for that of the DLL.
    pub compiler_path: *const u16,
    /// The directory of the script.
    pub source_path: *const u16,
    /// The function that gives the script, and gets the results.
    pub callback: Option<Callback>,
    /// A value for the callback.
    pub app_data: isize,
    /// Options of the form `Name=Value`, each with a null character at its end, and one more after the last. May be
    /// null. It does not exist in a structure with the old size.
    pub options: *const u16,
}

/// The size of the structure of versions before 5.0.5, which has no options.
pub const OLD_PARAMS_SIZE: u32 = std::mem::offset_of!(Params, options) as u32;

/// The version of the compiler.
#[repr(C)]
#[derive(Debug)]
pub struct VersionInfo {
    /// The name of the compiler.
    pub title: *const c_char,
    /// The version as a text.
    pub version: *const c_char,
    /// The version as a number, with 8 bits for each of its parts.
    pub bin_version: u32,
}

// SAFETY: The texts are never written.
unsafe impl Sync for VersionInfo {}
