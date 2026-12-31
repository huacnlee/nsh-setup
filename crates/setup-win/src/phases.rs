// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! An uninstaller cannot delete itself, so a copy of it does the work. The two processes talk through a window.

use std::{
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};

use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM},
        Storage::FileSystem::SYNCHRONIZE,
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                CreateProcessW, INFINITE, OpenProcess, PROCESS_INFORMATION, STARTUPINFOW,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetWindowThreadProcessId,
            SetWindowLongPtrW, WM_QUERYENDSESSION, WM_USER,
        },
    },
    core::w,
};

use crate::{
    error::{Code, Result},
    messages::{Window, Woken, process_messages, wait},
    text::wide_zero,
};

/// Tells the first process that it can end.
const END_FIRST: u32 = WM_USER + 333;

static HAS_ENDED: AtomicBool = AtomicBool::new(false);

/// A window that nobody sees.
pub struct HiddenWindow(HWND);

impl HiddenWindow {
    /// Creates the window for this thread.
    pub fn create() -> Self {
        // SAFETY: the texts end with a zero, and the procedure has the type that Windows expects.
        unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                w!(""),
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

    /// The number that other processes know it by.
    pub fn number(&self) -> u32 {
        self.0 as usize as u32
    }

    /// Runs the copy, and waits until it says that this process can end, or until it ends itself. Returns whether it
    /// said so.
    pub fn run_second(&self, command_line: &str) -> Result<bool> {
        let mut command_line = wide_zero(command_line);
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..STARTUPINFOW::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the command line ends with a zero and may be changed, and the handles are closed here once.
        unsafe {
            Code::check(CreateProcessW(
                null(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                0,
                0,
                null(),
                null(),
                &raw const startup,
                &raw mut process,
            ))?;
            CloseHandle(process.hThread);
            let has_said = loop {
                process_messages();
                if HAS_ENDED.load(Ordering::Relaxed) {
                    break true;
                }
                if wait(process.hProcess, INFINITE) != Woken::Message {
                    process_messages();
                    break HAS_ENDED.load(Ordering::Relaxed);
                }
            };
            CloseHandle(process.hProcess);
            Ok(has_said)
        }
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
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
    match message {
        // Windows must not end while the copy works.
        WM_QUERYENDSESSION => 0,
        END_FIRST => {
            HAS_ENDED.store(true, Ordering::Relaxed);
            0
        }
        // SAFETY: these are the values that Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Lets the first process end, and waits for that. `waited` is a window of the process to wait for.
pub fn end_first(first: Window, waited: Window) {
    let mut id = 0;
    // SAFETY: there is room for the number, and the handle is closed here once.
    unsafe {
        GetWindowThreadProcessId(waited.handle(), &raw mut id);
        let process = match id {
            0 => null_mut(),
            id => OpenProcess(SYNCHRONIZE, 0, id),
        };
        first.notify(END_FIRST, 0, 0);
        if !process.is_null() {
            WaitForSingleObject(process, INFINITE);
            CloseHandle(process);
        }
    }
}
