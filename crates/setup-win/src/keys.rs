// Copyright (C) 2026 the nsh-setup authors.

//! The keys that go to the windows of a thread, whatever then uses them, and the item that we add to their menus.

use std::{ptr::null_mut, sync::OnceLock};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_TAB},
        WindowsAndMessaging::{
            CallNextHookEx, GA_ROOT, GW_OWNER, GetAncestor, GetWindow, GetWindowThreadProcessId,
            HC_ACTION, MSG, PM_REMOVE, SetWindowsHookExW, WH_GETMESSAGE, WM_CHAR, WM_KEYDOWN,
            WM_KEYUP, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP,
        },
    },
};

/// The number of the item in the menu of a window, as in the original.
pub(crate) const MENU_ITEM: usize = 9999;

/// What happened to a window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// It went down: its number, and whether Shift, Alt and Control were held, as the lowest bits.
    Down(u16, u8),
    /// It came up.
    Up(u16, u8),
    /// It gave a unit of a text.
    Letter(u16),
    /// The item of [`crate::messages::add_menu_item`] was chosen.
    Menu,
}

/// Hears of an event. It gets the windows from the one with the key up to the last owner, and returns whether one is its own.
pub type Listener = fn(window: isize, event: Event) -> bool;

static LISTENER: OnceLock<Listener> = OnceLock::new();

unsafe extern "system" fn hear(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A program can look at a message before it takes it. Only the second counts.
    if code == HC_ACTION as i32 && wparam as u32 & PM_REMOVE != 0 {
        // SAFETY: Windows passes the address of a message.
        let message = unsafe { *(lparam as *const MSG) };
        tell(&message);
    }
    // SAFETY: the values are those of this hook.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

fn tell(message: &MSG) {
    // SAFETY: the function has no conditions.
    let bit = |key, bit| u8::from(unsafe { GetKeyState(i32::from(key)) } < 0) << bit;
    let held = || bit(VK_SHIFT, 0) | bit(VK_MENU, 1) | bit(VK_CONTROL, 2);
    let code = message.wParam as u16;
    let event = match message.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => Event::Down(code, held()),
        WM_KEYUP | WM_SYSKEYUP => Event::Up(code, held()),
        // A field gets this one from the window, which tells of it itself. Control and I give the same letter.
        // SAFETY: the function has no conditions.
        WM_CHAR if code == VK_TAB && unsafe { GetKeyState(i32::from(VK_TAB)) } < 0 => return,
        WM_CHAR => Event::Letter(code),
        WM_SYSCOMMAND if message.wParam == MENU_ITEM => Event::Menu,
        _ => return,
    };
    let Some(listener) = LISTENER.get() else {
        return;
    };
    // SAFETY: the functions accept any window.
    let mut window: HWND = unsafe { GetAncestor(message.hwnd, GA_ROOT) };
    while !window.is_null() && !listener(window as isize, event) {
        // An open list is a window that belongs to the one below it.
        window = unsafe { GetWindow(window, GW_OWNER) };
    }
}

/// Tells of all keys that go to the windows of the thread of this window from now on, before the windows get them. Only
/// the first call counts.
pub fn listen(window: isize, listener: Listener) {
    if LISTENER.set(listener).is_err() {
        return;
    }
    // SAFETY: the function accepts any window, and `hear` is one for this kind of hook, which ends with the thread. If
    // it fails, no script hears keys.
    unsafe {
        let thread = GetWindowThreadProcessId(window as HWND, null_mut());
        SetWindowsHookExW(WH_GETMESSAGE, Some(hear), null_mut(), thread);
    }
}
