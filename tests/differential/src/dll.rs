//! Calls a compiler DLL.

use std::{error::Error, io, path::Path, ptr};

use ISCmplr::abi::{self, CallbackData, Params, VersionInfo};
use differential::{Case, Outcome, Report};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type Compile = unsafe extern "system" fn(*const Params) -> i32;
type Any = unsafe extern "system" fn() -> isize;
type GetVersion = unsafe extern "system" fn() -> *const VersionInfo;

/// The functions of a compiler DLL.
pub(crate) struct Library {
    pub compile_wide: Compile,
    pub compile_ansi: Compile,
    pub get_version: GetVersion,
}

/// A text with a null character at its end.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Reads a text up to its null character. Null is an empty text.
///
/// # Safety
///
/// `text` is null, or points to a text that ends with a null character.
pub(crate) unsafe fn read(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: The text ends, and the loop stops there.
    let len = (0..)
        .take_while(|at| unsafe { *text.add(*at) } != 0)
        .count();
    // SAFETY: These are the units before the null character.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
}

/// Reads texts up to an empty one.
///
/// # Safety
///
/// `list` is null, or points to such a list.
pub(crate) unsafe fn read_list(mut list: *const u16) -> Vec<String> {
    let mut texts = Vec::new();
    loop {
        // SAFETY: The caller promises that the list is valid.
        let text = unsafe { read(list) };
        if text.is_empty() {
            return texts;
        }
        // SAFETY: Another text follows, or the end of the list.
        list = unsafe { list.add(text.encode_utf16().count() + 1) };
        texts.push(text);
    }
}

/// Gives the lines of a case, and collects what the compiler reports.
struct Session {
    lines: Vec<Vec<u16>>,
    next: usize,
    report: Report,
}

unsafe extern "system" fn callback(code: i32, data: *mut CallbackData, session: isize) -> i32 {
    // SAFETY: `Library::run` passes its session, and the compiler does not call from several threads at once.
    let session = unsafe { &mut *(session as *mut Session) };
    // SAFETY: The compiler passes valid data.
    let data = unsafe { &mut *data };
    let report = &mut session.report;
    // SAFETY: The code says which field is valid.
    unsafe {
        match code {
            abi::READ_SCRIPT => {
                let line = session.lines.get(session.next);
                data.read_script.line_read = line.map_or(ptr::null(), |line| line.as_ptr());
                session.next += 1;
            }
            abi::NOTIFY_STATUS => {
                report
                    .log
                    .push((read(data.status.message), data.status.warning != 0));
            }
            abi::NOTIFY_PREPROC => {
                report.preprocessed = read(data.preproc.preprocessed_script);
                report.included = read_list(data.preproc.included_filenames);
            }
            abi::NOTIFY_SUCCESS => {
                report.outcome = Outcome::Success(read(data.success.output_exe_filename))
            }
            abi::NOTIFY_ERROR if !data.error.message.is_null() => {
                report.outcome = Outcome::Error {
                    message: read(data.error.message),
                    file: read(data.error.filename),
                    line: data.error.line as u32,
                };
            }
            _ => {}
        }
    }
    abi::CONTINUE
}

impl Library {
    pub(crate) fn load(file: &str) -> Result<Self, Box<dyn Error>> {
        // SAFETY: The path ends with a null character, and the caller of this program named the DLL to run.
        let module = unsafe { LoadLibraryW(wide(file).as_ptr()) };
        if module.is_null() {
            return Err(format!("{file}: {}", io::Error::last_os_error()).into());
        }
        let find = |name: &'static std::ffi::CStr| {
            // SAFETY: The module was loaded, and is never freed.
            unsafe { GetProcAddress(module, name.as_ptr().cast()) }
                .ok_or_else(|| format!("{file} has no {name:?}"))
        };
        let (compile_wide, compile_ansi, get_version) = (
            find(c"ISDllCompileScriptW")?,
            find(c"ISDllCompileScript")?,
            find(c"ISDllGetVersion")?,
        );
        // SAFETY: These are the types of the functions with these names.
        unsafe {
            Ok(Self {
                compile_wide: std::mem::transmute::<Any, Compile>(compile_wide),
                compile_ansi: std::mem::transmute::<Any, Compile>(compile_ansi),
                get_version: std::mem::transmute::<Any, GetVersion>(get_version),
            })
        }
    }

    /// Compiles a case in a directory that is created for it.
    pub(crate) fn run(&self, case: &Case, compiler_dir: &Path, dir: &Path) -> io::Result<Report> {
        case.write_files(dir)?;
        let (compiler_dir, dir_name) = (compiler_dir.to_string_lossy(), dir.to_string_lossy());
        let mut session = Session {
            lines: case.script.lines().map(wide).collect(),
            next: 0,
            report: Report {
                name: case.name.clone(),
                log: Vec::new(),
                preprocessed: String::new(),
                included: Vec::new(),
                outcome: Outcome::Aborted,
            },
        };
        let (compiler_path, source_path) = (wide(&compiler_dir), wide(&dir_name));
        let mut options: Vec<u16> = case
            .options
            .iter()
            .flat_map(|(name, value)| wide(&format!("{name}={value}")))
            .collect();
        options.push(0);
        let params = Params {
            size: size_of::<Params>() as u32,
            compiler_path: compiler_path.as_ptr(),
            source_path: source_path.as_ptr(),
            callback: Some(callback),
            app_data: (&raw mut session) as isize,
            options: options.as_ptr(),
        };
        // SAFETY: The structure is valid, and all that it points to lives until the call returns.
        let result = unsafe { (self.compile_wide)(&raw const params) };
        if !matches!(result, abi::NO_ERROR | abi::COMPILE_FAILURE) {
            session.report.outcome = Outcome::Refused(result);
        }
        let _ = std::fs::remove_dir_all(dir);
        Ok(session.report.normalize(&compiler_dir, &dir_name))
    }
}
