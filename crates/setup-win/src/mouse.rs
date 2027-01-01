//! The mouse as it is now.

use windows_sys::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON},
    },
};

fn is_down(key: u16) -> bool {
    // SAFETY: the function has no conditions.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

/// Where it is on the screen.
pub fn position() -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: there is a place for the point.
    unsafe { GetCursorPos(&raw mut point) };
    (point.x, point.y)
}

/// Whether its first button is pressed.
pub fn is_pressed() -> bool {
    // SAFETY: the function has no conditions.
    let is_swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    is_down(if is_swapped { VK_RBUTTON } else { VK_LBUTTON })
}

/// Whether the Escape key is pressed, or was since the last call.
pub fn is_escaped() -> bool {
    // SAFETY: the function has no conditions.
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) != 0 }
}
