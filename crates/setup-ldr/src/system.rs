// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The window that Setup talks to, and how the loader runs Setup.

use std::{
    io,
    path::Path,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};

use setup_win::{messages::process_messages, text::wide_zero};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM},
        System::{
            LibraryLoader::{
                GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
            },
            Threading::{
                CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
            },
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC,
            MsgWaitForMultipleObjects, QS_ALLINPUT, SetWindowLongPtrW, WM_QUERYENDSESSION, WM_USER,
        },
    },
    core::w,
};

static RESTART: AtomicBool = AtomicBool::new(false);
static LANGUAGE: AtomicIsize = AtomicIsize::new(-1);

/// Keeps Windows from taking a library from the directory of the installer, such as the one that the user downloads to.
/// Installers are often started as an administrator there. `build.rs` does the same for the libraries that the program is
/// linked with, which Windows looks for before this runs.
pub(crate) fn find_libraries_in_system_only() {
    // It only fails for flags that Windows does not know, and it knows this one since Windows 8.
    // SAFETY: the function has no conditions.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

/// What Setup asked the loader for.
pub(crate) struct Request {
    /// To restart the computer.
    pub(crate) restart: bool,
    /// To use another language.
    pub(crate) language: Option<usize>,
}

/// The hidden window that Setup sends its requests to.
pub(crate) struct Window(HWND);

impl Window {
    pub(crate) fn create() -> Self {
        // SAFETY: the texts end with a zero, and the procedure has the type that Windows expects.
        unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("InnoSetupLdrWindow"),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            SetWindowLongPtrW(window, GWLP_WNDPROC, procedure as *const () as _);
            Self(window)
        }
    }

    /// The handle, of which only 32 bits count in any process.
    pub(crate) fn handle(&self) -> u32 {
        self.0 as usize as u32
    }

    pub(crate) fn request(&self) -> Request {
        Request {
            restart: RESTART.load(Ordering::Relaxed),
            language: usize::try_from(LANGUAGE.load(Ordering::Relaxed)).ok(),
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // The window has to go before a restart, which it would refuse.
        // SAFETY: this thread created the window.
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const REQUEST: u32 = WM_USER + 150;
    match (message, wparam) {
        // Windows must not end the loader while Setup runs.
        (WM_QUERYENDSESSION, _) => 0,
        (REQUEST, 10000) => {
            RESTART.store(true, Ordering::Relaxed);
            0
        }
        (REQUEST, 10001) => {
            LANGUAGE.store(lparam, Ordering::Relaxed);
            0
        }
        // SAFETY: the arguments are those that Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Runs a command, and returns its exit code. Messages are handled in the meantime.
pub(crate) fn run_and_wait(mut command: Vec<u16>, directory: &Path) -> io::Result<i32> {
    command.push(0);
    let directory = wide_zero(directory);
    let directory = if directory.len() > 1 {
        directory.as_ptr()
    } else {
        null()
    };
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    let mut exit_code = 0;
    // SAFETY: the texts end with a zero, and the handles are closed once.
    unsafe {
        if CreateProcessW(
            null(),
            command.as_mut_ptr(),
            null(),
            null(),
            0,
            0,
            null(),
            directory,
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        CloseHandle(process.hThread);
        loop {
            process_messages();
            if MsgWaitForMultipleObjects(1, &raw const process.hProcess, 0, INFINITE, QS_ALLINPUT)
                != WAIT_OBJECT_0 + 1
            {
                break;
            }
        }
        // A request may have come just before the end.
        process_messages();
        GetExitCodeProcess(process.hProcess, &raw mut exit_code);
        CloseHandle(process.hProcess);
    }
    Ok(exit_code as i32)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    #[cfg(target_pointer_width = "32")]
    use windows_sys::Win32::System::Diagnostics::Debug::IMAGE_LOAD_CONFIG_DIRECTORY32 as LoadConfig;
    #[cfg(target_pointer_width = "64")]
    use windows_sys::Win32::System::Diagnostics::Debug::IMAGE_LOAD_CONFIG_DIRECTORY64 as LoadConfig;
    use windows_sys::Win32::{Foundation::FreeLibrary, System::LibraryLoader::LoadLibraryW};

    use super::*;

    unsafe extern "C" {
        /// What the linker tells Windows about the program.
        static _load_config_used: LoadConfig;
    }

    fn loads(name: &str) -> bool {
        // SAFETY: the name ends with a zero, and the library is not used.
        unsafe {
            let library = LoadLibraryW(wide_zero(name).as_ptr());
            !library.is_null() && FreeLibrary(library) != 0
        }
    }

    #[test]
    fn leaves_out_libraries_beside_the_program() {
        let name = format!("beside-{}.dll", process::id());
        let beside = env::current_exe().unwrap().with_file_name(&name);
        let system = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32");
        fs::copy(system.join("version.dll"), &beside).unwrap();
        let before = loads(&name);
        find_libraries_in_system_only();
        let after = loads(&name);
        fs::remove_file(&beside).unwrap();
        assert!(before, "Windows finds the library at first");
        assert!(!after, "Windows does not find it any more");
        assert!(loads("version.dll"), "Windows finds its own libraries");
    }

    #[test]
    fn leaves_them_out_at_the_start_too() {
        // SAFETY: the linker fills it in, and only Windows reads it. The linker may set it after the compiler has run.
        let config = unsafe { (&raw const _load_config_used).read_volatile() };
        assert_eq!(
            u32::from(config.DependentLoadFlags),
            LOAD_LIBRARY_SEARCH_SYSTEM32
        );
    }
}
