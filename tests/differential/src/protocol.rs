//! Calls a compiler DLL in the usual and in unusual ways, and prints each call of the callback and the results. The
//! lines are the same for the original's DLL and for ours, except for the version.

use std::{error::Error, ffi::CStr, fs, path::Path, ptr};

use ISCmplr::abi::{self, CallbackData, Params};

use crate::dll::{Library, read, read_list, wide};

/// What the callback returns for a call of a kind that is counted from 1.
type Reply = fn(code: i32, count: usize) -> i32;

/// How to call the DLL.
struct Call<'a> {
    name: &'a str,
    script: &'a str,
    options: Option<&'a [&'a str]>,
    size: u32,
    has_callback: bool,
    has_compiler_path: bool,
    has_source_path: bool,
    ansi: bool,
    /// Whether to call the DLL again from the callback.
    nested: bool,
    reply: Reply,
}

const SCRIPT: &str = "[Setup]
AppName=a
AppVersion=1
DefaultDirName={autopf}\\a
";

impl Default for Call<'_> {
    fn default() -> Self {
        Self {
            name: "",
            script: SCRIPT,
            options: Some(&["Output=no"]),
            size: size_of::<Params>() as u32,
            has_callback: true,
            has_compiler_path: true,
            has_source_path: true,
            ansi: false,
            nested: false,
            reply: |_, _| abi::CONTINUE,
        }
    }
}

/// A text in the form that a function takes. All of the texts here are ASCII, except for one letter that the code page
/// of Western Windows has.
fn encode(text: &str, ansi: bool) -> Vec<u16> {
    if !ansi {
        return wide(text);
    }
    let mut bytes: Vec<u8> = text.chars().map(|char| char as u8).chain([0]).collect();
    bytes.resize(bytes.len().next_multiple_of(2), 0);
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_ne_bytes(*pair))
        .collect()
}

/// The texts of a list one after the other, with an empty one at the end.
fn encode_list(texts: &[&str], ansi: bool) -> Vec<u16> {
    let all: String = texts.iter().flat_map(|text| [*text, "\0"]).collect();
    let mut list = encode(&all, ansi);
    list.push(0);
    list
}

/// Prints the calls of the callback.
struct Session<'a> {
    library: &'a Library,
    lines: Vec<Vec<u16>>,
    next: usize,
    ansi: bool,
    nested: bool,
    reply: Reply,
    counts: [usize; 7],
    max_progress: u32,
    /// The directories, and names for them.
    names: Vec<(String, &'static str)>,
}

impl Session<'_> {
    /// Reads a text, and says so when there is none.
    ///
    /// # Safety
    ///
    /// `text` is null, or valid.
    unsafe fn text(&self, text: *const u16) -> String {
        if text.is_null() {
            return "null".to_owned();
        }
        let mut text = if self.ansi {
            // SAFETY: The function for this code page passes such texts.
            let text = unsafe { CStr::from_ptr(text.cast()) };
            text.to_bytes()
                .iter()
                .map(|byte| char::from(*byte))
                .collect()
        } else {
            // SAFETY: The caller promises that the text is valid.
            unsafe { read(text) }
        };
        for (dir, name) in &self.names {
            text = text.replace(dir, name);
        }
        format!("{:?}", text.replace(r"\\?\", ""))
    }

    /// Prints a call, and changes its data.
    ///
    /// # Safety
    ///
    /// `data` has the field that belongs to the code.
    unsafe fn called(&mut self, code: i32, data: &mut CallbackData) {
        // SAFETY: The caller promises that this is the field.
        unsafe {
            match code {
                abi::READ_SCRIPT => {
                    if self.next == 0 || data.read_script.reset != 0 {
                        println!("  read, reset {}", data.read_script.reset != 0);
                    }
                    let line = self.lines.get(self.next);
                    data.read_script.line_read = line.map_or(ptr::null(), |line| line.as_ptr());
                    self.next += 1;
                }
                abi::NOTIFY_STATUS => println!(
                    "  status {} {}",
                    data.status.warning,
                    self.text(data.status.message)
                ),
                abi::NOTIFY_IDLE => {
                    let idle = data.idle;
                    if idle.compress_progress > idle.compress_progress_max
                        || idle.compress_progress < self.max_progress
                    {
                        println!("  progress goes back: {idle:?}");
                    }
                    if self.counts[code as usize] == 0 {
                        println!("  idle of {}", idle.compress_progress_max);
                    }
                    self.max_progress = idle.compress_progress;
                }
                abi::NOTIFY_PREPROC => {
                    let ansi = std::mem::take(&mut self.ansi);
                    println!("  preproc {}", self.text(data.preproc.preprocessed_script));
                    let files = read_list(data.preproc.included_filenames);
                    let times = data.preproc.included_files_last_write_times;
                    if files.is_empty() {
                        println!("  no files, times null {}", times.is_null());
                    }
                    for (index, file) in files.iter().enumerate() {
                        let text = self.text(wide(file).as_ptr());
                        println!("  file {text} {}", *times.add(index) == file_time(file));
                    }
                    self.ansi = ansi;
                }
                abi::NOTIFY_SUCCESS => println!(
                    "  success {}, progress {}, debug info {}",
                    self.text(data.success.output_exe_filename),
                    self.max_progress,
                    data.success.debug_info_size >= 24
                ),
                abi::NOTIFY_ERROR => println!(
                    "  error {} {} {}",
                    self.text(data.error.message),
                    self.text(data.error.filename),
                    data.error.line
                ),
                _ => println!("  unknown code {code}"),
            }
        }
    }
}

/// When a file was last changed, as a `FILETIME`.
fn file_time(file: &str) -> u64 {
    use std::os::windows::fs::MetadataExt;
    fs::metadata(file).map_or(0, |metadata| metadata.last_write_time())
}

unsafe extern "system" fn callback(code: i32, data: *mut CallbackData, session: isize) -> i32 {
    // SAFETY: `run_call` passes its session, and the compiler does not call from several threads at once.
    let session = unsafe { &mut *(session as *mut Session) };
    // SAFETY: The compiler passes the data that belongs to the code.
    unsafe { session.called(code, &mut *data) };
    let count = session.counts.get_mut(code as usize);
    let count = count.map_or(0, |count| {
        *count += 1;
        *count
    });
    if session.nested && code == abi::READ_SCRIPT && count == 1 {
        let params = Params {
            size: size_of::<Params>() as u32,
            compiler_path: ptr::null(),
            source_path: ptr::null(),
            callback: Some(callback),
            app_data: 0,
            options: ptr::null(),
        };
        // SAFETY: The structure is valid. The DLL does not call the callback, as it is compiling already.
        let result = unsafe { (session.library.compile_wide)(&raw const params) };
        println!("  nested call returns {result}");
    }
    (session.reply)(code, count)
}

fn run_call(library: &Library, call: &Call, dir: &Path, work: &Path) {
    println!("== {}", call.name);
    let (dir, work) = (dir.to_string_lossy(), work.to_string_lossy());
    let mut session = Session {
        library,
        lines: call
            .script
            .lines()
            .map(|line| encode(line, call.ansi))
            .collect(),
        next: 0,
        ansi: call.ansi,
        nested: call.nested,
        reply: call.reply,
        counts: [0; 7],
        max_progress: 0,
        names: vec![(dir.to_string(), "<compiler>"), (work.to_string(), "<dir>")],
    };
    let compiler_path = encode(&dir, call.ansi);
    let source_path = encode(&work, call.ansi);
    let options = call.options.map(|options| encode_list(options, call.ansi));
    let params = Params {
        size: call.size,
        compiler_path: if call.has_compiler_path {
            compiler_path.as_ptr()
        } else {
            ptr::null()
        },
        source_path: if call.has_source_path {
            source_path.as_ptr()
        } else {
            ptr::null()
        },
        callback: call.has_callback.then_some(callback as abi::Callback),
        app_data: (&raw mut session) as isize,
        options: options.as_ref().map_or(ptr::null(), |list| list.as_ptr()),
    };
    let compile = if call.ansi {
        library.compile_ansi
    } else {
        library.compile_wide
    };
    // SAFETY: The structure is as large as the largest valid size, and all of it lives until the call returns.
    let result = unsafe { compile(&raw const params) };
    println!("  returns {result}");
}

/// Makes the calls.
///
/// # Errors
///
/// Fails when the files for the scripts cannot be written.
pub(crate) fn run(library: &Library, dir: &Path, work: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(work)?;
    fs::write(work.join("a.txt"), "text")?;
    fs::write(
        work.join("good.iss"),
        "#define A 1\n[Setup]\nVersionInfoVersion={#A}\n",
    )?;
    fs::write(work.join("bad.iss"), "[Setup]\n\nNope=1\n")?;

    // Without a directory for the script, installers go to this one.
    std::env::set_current_dir(work)?;

    // SAFETY: The function returns a structure that lives as long as the DLL, with valid texts.
    unsafe {
        let version = &*(library.get_version)();
        eprintln!(
            "{:?} {:?} {:#x}",
            CStr::from_ptr(version.title),
            CStr::from_ptr(version.version),
            version.bin_version
        );
    }

    let default = Call::default;
    let include_good = format!("{SCRIPT}#include \"good.iss\"\n");
    let include_bad = format!("{SCRIPT}#include \"bad.iss\"\n");
    let bad = format!("{SCRIPT}\nNope=1\n");
    let warning = format!(
        "{SCRIPT}PrivilegesRequired=lowest\nUsedUserAreasWarning=yes\n[Icons]\nName: {{commondesktop}}\\a; Filename: a\n"
    );
    let letters = format!("{SCRIPT}AppPublisher=\u{e9}\nN\u{e9}=1\n");
    let output =
        format!("{SCRIPT}SetupArchitecture=x64\n[Files]\nSource: a.txt; DestDir: {{app}}\n");
    let sign = format!("{SCRIPT}SignTool=t\n");
    let old_size = abi::OLD_PARAMS_SIZE;
    let new_size = size_of::<Params>() as u32;

    let mut calls = vec![
        Call {
            name: "success without output",
            ..default()
        },
        Call {
            name: "included files",
            script: &include_good,
            ..default()
        },
        Call {
            name: "error in the script",
            script: &bad,
            ..default()
        },
        Call {
            name: "error in an included file",
            script: &include_bad,
            ..default()
        },
        Call {
            name: "error of the preprocessor",
            script: "a\n#error x\n",
            ..default()
        },
        Call {
            name: "error without a line",
            script: "[Setup]\nAppName=a\n",
            ..default()
        },
        Call {
            name: "warning",
            script: &warning,
            ..default()
        },
        Call {
            name: "empty script",
            script: "",
            ..default()
        },
        Call {
            name: "old size",
            size: old_size,
            script: &bad,
            ..default()
        },
        Call {
            name: "size 0",
            size: 0,
            ..default()
        },
        Call {
            name: "size too small",
            size: old_size - 1,
            ..default()
        },
        Call {
            name: "size too large",
            size: new_size + 8,
            ..default()
        },
        Call {
            name: "no callback",
            has_callback: false,
            ..default()
        },
        Call {
            name: "no source path",
            has_source_path: false,
            ..default()
        },
        Call {
            name: "no compiler path",
            has_compiler_path: false,
            ..default()
        },
        Call {
            name: "nested",
            nested: true,
            ..default()
        },
        Call {
            name: "ansi",
            ansi: true,
            script: &include_good,
            ..default()
        },
        Call {
            name: "ansi letters",
            ansi: true,
            script: &letters,
            ..default()
        },
        Call {
            name: "ansi error in an included file",
            ansi: true,
            script: &include_bad,
            ..default()
        },
        Call {
            name: "ansi old size",
            ansi: true,
            size: old_size,
            script: &bad,
            ..default()
        },
        Call {
            name: "ansi size 0",
            ansi: true,
            size: 0,
            ..default()
        },
        Call {
            name: "ansi bad option",
            ansi: true,
            options: Some(&["Nope=1"]),
            ..default()
        },
        Call {
            name: "output",
            script: &output,
            options: Some(&["OutputDir=out", "OutputBaseFilename=x"]),
            ..default()
        },
        Call {
            name: "ansi output",
            ansi: true,
            script: &output,
            options: Some(&["OutputDir=out", "OutputBaseFilename=y"]),
            ..default()
        },
        Call {
            name: "output as text",
            script: &output,
            options: Some(&["OutputDir=out", "OutputBaseFilename=z", "NoCompression=yes"]),
            ..default()
        },
    ];

    // The callback stops, or returns what is not a valid code, at one of its calls.
    let abort: [(&str, Reply); 14] = [
        ("abort at the first line", |code, count| {
            i32::from(code == abi::READ_SCRIPT && count == 1)
        }),
        ("abort at a later line", |code, count| {
            i32::from(code == abi::READ_SCRIPT && count == 3)
        }),
        ("abort at the first status", |code, count| {
            i32::from(code == abi::NOTIFY_STATUS && count == 1)
        }),
        ("abort at a later status", |code, count| {
            i32::from(code == abi::NOTIFY_STATUS && count == 5)
        }),
        ("abort at the first idle", |code, count| {
            i32::from(code == abi::NOTIFY_IDLE && count == 1)
        }),
        ("abort at preproc", |code, _| {
            i32::from(code == abi::NOTIFY_PREPROC)
        }),
        ("abort at success", |code, _| {
            i32::from(code == abi::NOTIFY_SUCCESS)
        }),
        ("bad code at the first line", |code, count| {
            7 * i32::from(code == abi::READ_SCRIPT && count == 1)
        }),
        ("bad code at a later line", |code, count| {
            -i32::from(code == abi::READ_SCRIPT && count == 3)
        }),
        ("bad code at the first status", |code, count| {
            2 * i32::from(code == abi::NOTIFY_STATUS && count == 1)
        }),
        ("bad code at a later status", |code, count| {
            2 * i32::from(code == abi::NOTIFY_STATUS && count == 5)
        }),
        ("bad code at the first idle", |code, count| {
            2 * i32::from(code == abi::NOTIFY_IDLE && count == 1)
        }),
        ("bad code at preproc", |code, _| {
            2 * i32::from(code == abi::NOTIFY_PREPROC)
        }),
        ("bad code at success", |code, _| {
            2 * i32::from(code == abi::NOTIFY_SUCCESS)
        }),
    ];
    calls.extend(abort.map(|(name, reply)| Call {
        name,
        script: &include_good,
        reply,
        ..default()
    }));
    calls.push(Call {
        name: "abort at error",
        script: &bad,
        reply: |code, _| i32::from(code == abi::NOTIFY_ERROR),
        ..default()
    });
    for call in &calls {
        run_call(library, call, dir, work);
    }

    run_call(
        library,
        &Call {
            name: "null options",
            options: None,
            script: &bad,
            ..default()
        },
        dir,
        work,
    );
    let options: &[&[&str]] = &[
        &[],
        &["output=NO"],
        &["OUTPUT=0"],
        &["Output=false"],
        &["Output=maybe"],
        &["Output="],
        &["Output"],
        &[" Output=no"],
        &["Output=no", "Output=no"],
        &["Output=no", "Nope=1"],
        &["Output=no", "PreprocessOnly=yes"],
        &["Output=no", "PreprocessOnly=x"],
        &["Output=no", "NoCompression=1"],
        &["Output=no", "NoCompression=2"],
        &["Output=no", "NoSigning=yes"],
        &["Output=no", "NoSigning=x"],
        &["Output=no", "NoSignCheck=yes"],
        &["Output=no", "NoSignCheck=x"],
        &["Output=no", "OutputDir="],
        &["Output=no", "OutputDir=x:\\y"],
        &["Output=no", "OutputBaseFilename="],
        &["Output=no", "OutputBaseFilename=a\\b"],
        &["Output=no", "SignTool-t=c"],
        &["Output=no", "SignTool-T=c $f"],
        &["Output=no", "SignTool-t="],
        &["Output=no", "SignTool-=c"],
        &["Output=no", "SignTool-t"],
        &["Output=no", "SignTool-u=c", "SignTool-t=c"],
        &["Output=no", "ISPP:Nope=1"],
        &["Output=no", "ISPP:Definitions=A=1"],
        &["Output=no", "ISPP:"],
        &["Output=no", "WizardImageFile=a"],
        &["Output=no", "UninstallerSigningCommand=a"],
    ];
    for list in options {
        let name = format!("options {list:?}");
        // The value of the tool is only used when a script names one.
        let script = if name.contains("SignTool") || name.contains("Signing") {
            &sign
        } else {
            SCRIPT
        };
        // Without this option, the DLL needs the files of the installed compiler, and writes an installer.
        if list.iter().any(|option| {
            option.trim().len() >= 7 && option.trim()[..7].eq_ignore_ascii_case("output=")
        }) {
            run_call(
                library,
                &Call {
                    name: &name,
                    script,
                    options: Some(list),
                    ..default()
                },
                dir,
                work,
            );
        }
    }
    std::env::set_current_dir(dir)?;
    fs::remove_dir_all(work)?;
    Ok(())
}
