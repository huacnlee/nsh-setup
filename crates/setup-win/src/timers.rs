//! `SetTimer` and `KillTimer` for scripts, whose windows belong to another thread.
//!
//! Windows only makes a timer for a window of the same thread. These functions make one without a window, and tell the
//! procedure of the script about the window and the number that it knows.

use std::cell::RefCell;

use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
    UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindow, KillTimer, SetTimer, TIMERPROC},
};

use crate::library::Function;

#[derive(Clone, Copy)]
struct Timer {
    window: HWND,
    id: usize,
    procedure: TIMERPROC,
    /// Its number for Windows.
    number: usize,
}

thread_local! {
    static TIMERS: RefCell<Vec<Timer>> = const { RefCell::new(Vec::new()) };
}

/// Whether another thread of this program made a window.
pub fn is_of_other_thread(window: isize) -> bool {
    let mut process = 0;
    // SAFETY: the functions accept any window, and there is a place for the process.
    unsafe {
        let thread = GetWindowThreadProcessId(window as HWND, &raw mut process);
        thread != 0 && process == GetCurrentProcessId() && thread != GetCurrentThreadId()
    }
}

/// The function to call in place of one of `user32.dll`, by its name.
pub fn replacement(name: &str) -> Option<Function> {
    let set: unsafe extern "system" fn(HWND, usize, u32, TIMERPROC) -> usize = set_timer;
    let kill: unsafe extern "system" fn(HWND, usize) -> i32 = kill_timer;
    match name {
        "SetTimer" => Some(Function::at(set as usize)),
        "KillTimer" => Some(Function::at(kill as usize)),
        _ => None,
    }
}

fn find(is: impl Fn(&Timer) -> bool) -> Option<Timer> {
    TIMERS.with_borrow(|timers| timers.iter().copied().find(is))
}

unsafe extern "system" fn set_timer(
    window: HWND,
    id: usize,
    milliseconds: u32,
    procedure: TIMERPROC,
) -> usize {
    if procedure.is_none() || !is_of_other_thread(window as isize) {
        // SAFETY: as the caller says.
        return unsafe { SetTimer(window, id, milliseconds, procedure) };
    }
    let before = find(|timer| timer.window == window && timer.id == id);
    let number = before.map_or(0, |timer| timer.number);
    // SAFETY: `relay` is a procedure for timers.
    let number = unsafe { SetTimer(std::ptr::null_mut(), number, milliseconds, Some(relay)) };
    if number == 0 {
        return 0;
    }
    TIMERS.with_borrow_mut(|timers| {
        timers.retain(|timer| timer.window != window || timer.id != id);
        timers.push(Timer {
            window,
            id,
            procedure,
            number,
        });
    });
    // Zero would say that it failed.
    id.max(1)
}

unsafe extern "system" fn kill_timer(window: HWND, id: usize) -> i32 {
    let Some(timer) = find(|timer| timer.window == window && timer.id == id) else {
        // SAFETY: the function accepts any window and number.
        return unsafe { KillTimer(window, id) };
    };
    forget(timer.number)
}

fn forget(number: usize) -> i32 {
    TIMERS.with_borrow_mut(|timers| timers.retain(|timer| timer.number != number));
    // SAFETY: the function accepts any number.
    unsafe { KillTimer(std::ptr::null_mut(), number) }
}

/// Hears of all timers of this module.
unsafe extern "system" fn relay(_window: HWND, message: u32, number: usize, time: u32) {
    let Some(timer) = find(|timer| timer.number == number) else {
        return;
    };
    // SAFETY: the function accepts any window.
    if unsafe { IsWindow(timer.window) } == 0 {
        // A timer ends with its window.
        forget(number);
        return;
    }
    if let Some(procedure) = timer.procedure {
        // SAFETY: the script gave a procedure for timers.
        unsafe { procedure(timer.window, message, timer.id, time) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_timers_are_replaced() {
        assert!(replacement("SetTimer").is_some());
        assert!(replacement("KillTimer").is_some());
        assert!(replacement("SetWindowPos").is_none());
    }

    #[test]
    fn no_window_is_of_no_other_thread() {
        assert!(!is_of_other_thread(0));
    }
}
