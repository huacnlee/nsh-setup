// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Window messages.

use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::{HANDLE, HWND, WAIT_OBJECT_0},
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            AppendMenuW, BringWindowToTop, DispatchMessageW, FindWindowExW, FindWindowW,
            GWLP_HWNDPARENT, GetForegroundWindow, GetSystemMenu, GetWindowThreadProcessId,
            IsIconic, IsWindowVisible, MF_SEPARATOR, MF_STRING, MSG, MsgWaitForMultipleObjects,
            PM_NOREMOVE, PM_QS_SENDMESSAGE, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
            RegisterWindowMessageW, SW_RESTORE, SendMessageW, SendNotifyMessageW,
            SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage,
        },
    },
};

use crate::{keys::MENU_ITEM, text::wide_zero};

/// A window, by the 32 bits of its handle that count in any process.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Window(pub u32);

impl Window {
    pub(crate) fn handle(self) -> HWND {
        self.0 as usize as HWND
    }

    /// Sends a message without waiting for an answer.
    pub fn notify(self, message: u32, wparam: usize, lparam: isize) -> bool {
        // SAFETY: the message carries no pointers.
        unsafe { SendNotifyMessageW(self.handle(), message, wparam, lparam) != 0 }
    }

    /// Puts a message into the queue of the window.
    pub fn post(self, message: u32, wparam: usize, lparam: isize) -> bool {
        // SAFETY: the message carries no pointers.
        unsafe { PostMessageW(self.handle(), message, wparam, lparam) != 0 }
    }
}

/// Finds a window by the name of its class, its title, or both.
pub fn find_window(class: Option<&str>, title: Option<&str>) -> isize {
    let class = class.map(wide_zero);
    let title = title.map(wide_zero);
    let pointer = |text: &Option<Vec<u16>>| text.as_ref().map_or(null(), |text| text.as_ptr());
    // SAFETY: the texts end with a zero.
    unsafe { FindWindowW(pointer(&class), pointer(&title)) as isize }
}

/// Whether a window is there to see.
pub fn is_visible(window: isize) -> bool {
    // SAFETY: the function accepts a window that is gone.
    unsafe { IsWindowVisible(window as HWND) != 0 }
}

/// Finds a window of this program by its title, whether or not the user sees it, and gives it another title.
pub fn rename_window(title: &str, new: &str) -> Option<isize> {
    let title = wide_zero(title);
    let mut window = null_mut();
    loop {
        // SAFETY: the title ends with a zero, and there is room for the number of the process.
        unsafe {
            window = FindWindowExW(null_mut(), window, null(), title.as_ptr());
            if window.is_null() {
                return None;
            }
            let mut process = 0;
            GetWindowThreadProcessId(window, &raw mut process);
            if process == GetCurrentProcessId() {
                SetWindowTextW(window, wide_zero(new).as_ptr());
                return Some(window as isize);
            }
        }
    }
}

/// Adds an item to the end of the menu of a window. [`crate::keys::listen`] tells when it is chosen.
pub fn add_menu_item(window: isize, text: &str) {
    // SAFETY: the functions accept a window without a menu, and the text ends with a zero.
    unsafe {
        let menu = GetSystemMenu(window as HWND, 0);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_ITEM, wide_zero(text).as_ptr());
    }
}

/// Puts a window above another one, which the user cannot use until [`release`].
pub fn hold(window: isize, owner: isize) {
    // SAFETY: the functions accept windows that are gone.
    unsafe {
        SetWindowLongPtrW(window as HWND, GWLP_HWNDPARENT, owner as _);
        EnableWindow(owner as HWND, 0);
    }
}

/// Lets the user have a window back.
pub fn release(owner: isize) {
    // SAFETY: the function accepts a window that is gone.
    unsafe { EnableWindow(owner as HWND, 1) };
}

/// The number of a message that programs agree on by its name.
pub fn register(name: &str) -> u32 {
    // SAFETY: the text ends with a zero.
    unsafe { RegisterWindowMessageW(wide_zero(name).as_ptr()) }
}

/// Sends a message to any window, and waits for the answer.
///
/// # Safety
/// Pointers in the message must be valid.
pub unsafe fn send(window: isize, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: as the caller says.
    unsafe { SendMessageW(window as HWND, message, wparam, lparam) }
}

/// Puts a message into the queue of any window.
///
/// # Safety
/// Pointers in the message must be valid.
pub unsafe fn post(window: isize, message: u32, wparam: usize, lparam: isize) -> bool {
    // SAFETY: as the caller says.
    unsafe { PostMessageW(window as HWND, message, wparam, lparam) != 0 }
}

/// Sends a message to any window without waiting for an answer.
///
/// # Safety
/// Pointers in the message must be valid.
pub unsafe fn notify(window: isize, message: u32, wparam: usize, lparam: isize) -> bool {
    // SAFETY: as the caller says.
    unsafe { SendNotifyMessageW(window as HWND, message, wparam, lparam) != 0 }
}

/// Shows a window that is minimized, and puts it in front.
pub fn bring_to_front(window: Window) {
    // SAFETY: Windows checks the handle.
    unsafe {
        if IsIconic(window.handle()) != 0 {
            ShowWindow(window.handle(), SW_RESTORE);
        }
        BringWindowToTop(window.handle());
        SetForegroundWindow(window.handle());
    }
}

/// Answers the messages that other threads have sent to windows of this one. Posted ones stay where they are.
pub fn answer_sent() {
    let mut message = MSG::default();
    // SAFETY: there is a place for the message.
    unsafe {
        PeekMessageW(
            &raw mut message,
            null_mut(),
            0,
            0,
            PM_NOREMOVE | PM_QS_SENDMESSAGE,
        );
    }
}

/// Handles the messages that wait for this thread.
pub fn process_messages() {
    // SAFETY: the message is only read after Windows filled it.
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// Why [`wait`] returned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Woken {
    Object,
    Message,
    Timeout,
}

/// Waits for an object or a message.
pub(crate) fn wait(object: HANDLE, milliseconds: u32) -> Woken {
    let count = u32::from(!object.is_null());
    let objects = if count == 0 {
        null()
    } else {
        &raw const object
    };
    // SAFETY: there are as many handles as said.
    let result = unsafe { MsgWaitForMultipleObjects(count, objects, 0, milliseconds, QS_ALLINPUT) };
    match result.wrapping_sub(WAIT_OBJECT_0) {
        0 if count == 1 => Woken::Object,
        result if result == count => Woken::Message,
        _ => Woken::Timeout,
    }
}

/// Waits until a message arrives or the time is over.
pub fn sleep(milliseconds: u32) {
    wait(null_mut(), milliseconds);
    process_messages();
}

/// Waits until a window of another program is in front, or until some milliseconds have passed.
pub fn wait_for_foreground_loss(limit: u64) {
    let start = std::time::Instant::now();
    loop {
        let mut process = 0;
        // SAFETY: there is room for the number, and a window that is gone has none.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &raw mut process) };
        if process != std::process::id() || start.elapsed().as_millis() as u64 >= limit {
            return;
        }
        process_messages();
        sleep(10);
    }
}
