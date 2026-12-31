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
            LibraryLoader::GetModuleHandleW,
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
