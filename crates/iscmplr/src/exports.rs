// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The functions of the DLL.

use std::{ffi::c_char, path::Path, ptr};

use windows_sys::Win32::{
    Foundation::MAX_PATH,
    Globalization::{CP_ACP, MultiByteToWideChar, WideCharToMultiByte},
    System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    },
};

use crate::{
    abi::{self, CallbackData, Params, VersionInfo},
    compile::{check, compile_script},
};

/// The title does not claim to be the original. The version is the one that scripts and callers can rely on.
static VERSION: VersionInfo = VersionInfo {
    title: concat!(
        "nsh-setup ",
        env!("CARGO_PKG_VERSION"),
        ", compatible with Inno Setup\0"
    )
    .as_ptr()
    .cast(),
    version: c"7.2.0".as_ptr(),
    bin_version: 0x0702_0001,
};

/// The directory of this DLL.
fn own_dir() -> String {
    let mut module = ptr::null_mut();
    let mut name = vec![0; MAX_PATH as usize];
    // SAFETY: The address is in this module, and `module` is valid.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (&raw const VERSION).cast(),
            &raw mut module,
        )
    };
    if found == 0 {
        return String::new();
    }
    loop {
        // SAFETY: The buffer has the length that is passed.
        let len =
            unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        if len < name.len() {
            name.truncate(len);
            break;
        }
        name.resize(name.len() * 2, 0);
    }
    let name = String::from_utf16_lossy(&name);
    let dir = Path::new(&name).parent().unwrap_or(Path::new(""));
    dir.to_string_lossy().into_owned()
}

/// Compiles a script. All texts are UTF-16.
///
/// # Safety
///
/// `params` points to a valid [`Params`], or to one with the old size.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ISDllCompileScriptW(params: *const Params) -> i32 {
    // SAFETY: The caller promises what is required.
    unsafe { compile_script(params, own_dir) }
}

/// Reads a text in the code page of the system, without the null character at its end.
///
/// # Safety
///
/// `text` points to a text that ends with a null character.
unsafe fn from_ansi(text: *const c_char) -> Vec<u16> {
    // SAFETY: The caller promises that the text ends, and a length of 0 asks for the size of the buffer.
    let len = unsafe { MultiByteToWideChar(CP_ACP, 0, text.cast(), -1, ptr::null_mut(), 0) };
    let mut wide = vec![0; len.max(0) as usize];
    // SAFETY: The buffer has the length that is passed.
    unsafe { MultiByteToWideChar(CP_ACP, 0, text.cast(), -1, wide.as_mut_ptr(), len) };
    wide.pop();
    wide
}

/// Converts a text to the code page of the system, with a null character at its end.
///
/// # Safety
///
/// `text` points to a text that ends with a null character.
unsafe fn to_ansi(text: *const u16) -> Vec<u8> {
    let convert = |out: *mut u8, len| {
        // SAFETY: The caller promises that the text ends, and `out` has the length that is passed.
        unsafe { WideCharToMultiByte(CP_ACP, 0, text, -1, out, len, ptr::null(), ptr::null_mut()) }
    };
    let len = convert(ptr::null_mut(), 0);
    let mut ansi = vec![0; len.max(1) as usize];
    convert(ansi.as_mut_ptr(), len);
    ansi
}

/// The caller of [`ISDllCompileScript`].
struct AnsiCaller {
    callback: abi::Callback,
    app_data: isize,
    /// The last line of the script, which has to stay until the next call.
    line: Vec<u16>,
}

/// Converts the texts between the compiler and a callback that takes texts in the code page of the system. As in the
/// original, those of [`abi::NOTIFY_PREPROC`] stay UTF-16.
unsafe extern "system" fn ansi_callback(code: i32, data: *mut CallbackData, caller: isize) -> i32 {
    // SAFETY: `ISDllCompileScript` passes its own caller, which nothing else uses meanwhile.
    let caller = unsafe { &mut *(caller as *mut AnsiCaller) };
    // SAFETY: The compiler passes valid data.
    let data = unsafe { &mut *data };
    let mut texts = [Vec::new(), Vec::new()];
    let mut convert = |index: usize, text: &mut *const u16| {
        if !text.is_null() {
            // SAFETY: The compiler passes texts that end with a null character.
            texts[index] = unsafe { to_ansi(*text) };
            *text = texts[index].as_ptr().cast();
        }
    };
    // SAFETY: The code says which field is valid.
    unsafe {
        match code {
            abi::NOTIFY_STATUS => convert(0, &mut data.status.message),
            abi::NOTIFY_SUCCESS => convert(0, &mut data.success.output_exe_filename),
            abi::NOTIFY_ERROR => {
                convert(0, &mut data.error.message);
                convert(1, &mut data.error.filename);
            }
            _ => {}
        }
    }
    // SAFETY: The caller gave the function for this.
    let result = unsafe { (caller.callback)(code, data, caller.app_data) };
    if code == abi::READ_SCRIPT {
        // SAFETY: This is the field for the code.
        let line = unsafe { data.read_script.line_read };
        if !line.is_null() {
            // SAFETY: The callback returned a line that ends with a null character.
            caller.line = unsafe { from_ansi(line.cast()) };
            caller.line.push(0);
            data.read_script.line_read = caller.line.as_ptr();
        }
    }
    result
}

/// Compiles a script. The texts are in the code page of the system.
///
/// # Safety
///
/// `params` points to a valid [`Params`], or to one with the old size, whose texts are in that code page.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ISDllCompileScript(params: *const Params) -> i32 {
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
    let text = |text: *const u16| {
        (!text.is_null()).then(|| {
            // SAFETY: The caller promises that the texts are valid.
            let mut text = unsafe { from_ansi(text.cast()) };
            text.push(0);
            text
        })
    };
    let (compiler_path, source_path) = (text(compiler_path), text(source_path));
    let mut options = Vec::new();
    if size != abi::OLD_PARAMS_SIZE {
        // SAFETY: The structure has the size with options.
        let mut list = unsafe { (&raw const (*params).options).read_unaligned() }.cast::<c_char>();
        // SAFETY: The options are texts, with an empty one after the last.
        while !list.is_null() && unsafe { list.read() } != 0 {
            // SAFETY: As above.
            options.extend(unsafe { from_ansi(list) });
            options.push(0);
            // SAFETY: The next text, or the end of the list, follows the null character.
            list = unsafe { list.add(std::ffi::CStr::from_ptr(list).count_bytes() + 1) };
        }
    }
    options.push(0);

    let mut caller = AnsiCaller {
        callback,
        app_data,
        line: Vec::new(),
    };
    let pointer = |text: &Option<Vec<u16>>| text.as_ref().map_or(ptr::null(), |text| text.as_ptr());
    let wide = Params {
        size,
        compiler_path: pointer(&compiler_path),
        source_path: pointer(&source_path),
        callback: Some(ansi_callback),
        app_data: (&raw mut caller) as isize,
        options: options.as_ptr(),
    };
    // SAFETY: The structure and its texts live until the call returns.
    unsafe { compile_script(&raw const wide, own_dir) }
}

/// Returns the version of the compiler.
#[unsafe(no_mangle)]
pub extern "system" fn ISDllGetVersion() -> *const VersionInfo {
    &raw const VERSION
}
