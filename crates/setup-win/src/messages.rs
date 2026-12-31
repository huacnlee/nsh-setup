// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Window messages.

use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::{HANDLE, HWND, WAIT_OBJECT_0},
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, MSG,
        MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
        SendNotifyMessageW, TranslateMessage,
    },
};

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
