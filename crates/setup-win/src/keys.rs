// Copyright (C) 2026 the nsh-setup authors.

//! The keys that go to the windows of a thread, whatever then uses them, and the item that we add to their menus.

use std::{
    collections::HashMap,
    ptr::null_mut,
    sync::{LazyLock, Mutex, OnceLock, PoisonError},
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_TAB},
        WindowsAndMessaging::{
            CallNextHookEx, GA_ROOT, GW_OWNER, GetAncestor, GetWindow, GetWindowThreadProcessId,
            HC_ACTION, IsWindow, MSG, PM_REMOVE, PostMessageW, SetWindowsHookExW, WH_GETMESSAGE,
            WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_NULL, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP,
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

/// What a listener makes of an event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Heard {
    /// The window is none of its own.
    Nothing,
    /// The window goes on with the event.
    Event,
    /// The window gets the key that went down, and all after it, only with [`answer`].
    Waits,
}

/// Hears of an event. It gets the windows from the one with the key up to the last owner, until one is its own.
pub type Listener = fn(window: isize, event: Event) -> Heard;

/// A message of a key: its window, its number and its two values.
type KeyMessage = (isize, u32, usize, isize);

/// The keys that wait, by the window that the listener knows.
static WAITING: LazyLock<Mutex<HashMap<isize, Vec<KeyMessage>>>> = LazyLock::new(Mutex::default);

/// Marks a key that waited, in a bit that Windows does not use.
const ANSWERED: isize = 1 << 25;

static LISTENER: OnceLock<Listener> = OnceLock::new();

unsafe extern "system" fn hear(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A program can look at a message before it takes it. Only the second counts.
    if code == HC_ACTION as i32 && wparam as u32 & PM_REMOVE != 0 {
        // SAFETY: Windows passes the address of a message.
        let message = unsafe { &mut *(lparam as *mut MSG) };
        if tell(message) {
            message.message = WM_NULL;
        }
    }
    // SAFETY: the values are those of this hook.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Returns whether the window must not get the message now.
fn tell(message: &mut MSG) -> bool {
    if message.message == WM_KEYDOWN && message.lParam & ANSWERED != 0 {
        message.lParam &= !ANSWERED;
        return false;
    }
    // SAFETY: the function has no conditions.
    let bit = |key, bit| u8::from(unsafe { GetKeyState(i32::from(key)) } < 0) << bit;
    let held = || bit(VK_SHIFT, 0) | bit(VK_MENU, 1) | bit(VK_CONTROL, 2);
    let code = message.wParam as u16;
    let event = match message.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => Event::Down(code, held()),
        WM_KEYUP | WM_SYSKEYUP => Event::Up(code, held()),
        // A field gets this one from the window, which tells of it itself. Control and I give the same letter.
        // SAFETY: the function has no conditions.
        WM_CHAR if code == VK_TAB && unsafe { GetKeyState(i32::from(VK_TAB)) } < 0 => return false,
        WM_CHAR => Event::Letter(code),
        WM_SYSCOMMAND if message.wParam == MENU_ITEM => Event::Menu,
        _ => return false,
    };
    let Some(listener) = LISTENER.get() else {
        return false;
    };
    let values = (
        message.hwnd as isize,
        message.message,
        message.wParam,
        message.lParam,
    );
    // SAFETY: the functions accept any window.
    let mut window: HWND = unsafe { GetAncestor(message.hwnd, GA_ROOT) };
    while !window.is_null() {
        let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        if event != Event::Menu
            && let Some(keys) = waiting.get_mut(&(window as isize))
        {
            keys.push(values);
            return true;
        }
        match listener(window as isize, event) {
            Heard::Nothing => {}
            Heard::Event => return false,
            Heard::Waits => {
                // SAFETY: the function accepts any window.
                waiting.retain(|window, _| unsafe { IsWindow(*window as HWND) } != 0);
                waiting.insert(window as isize, vec![values]);
                return true;
            }
        }
        // An open list is a window that belongs to the one below it.
        // SAFETY: the function accepts any window.
        window = unsafe { GetWindow(window, GW_OWNER) };
    }
    false
}

/// Gives a window the key that waits, unless it `is_taken`, and those that came after it.
pub fn answer(window: isize, is_taken: bool) {
    // The window hears of no new key until the old ones are on their way.
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    let keys = waiting.remove(&window).unwrap_or_default();
    for (index, (window, message, first, second)) in keys.into_iter().enumerate() {
        let second = match index {
            0 if is_taken => continue,
            0 => second | ANSWERED,
            _ => second,
        };
        // SAFETY: the function accepts a window that is gone.
        unsafe { PostMessageW(window as HWND, message, first, second) };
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
