//! Windows for controls that are only drawn.
//!
//! Scripts give the handle of a control to functions of Windows. Each of these windows stands for one control: nobody
//! sees it, and it tells of what it is asked for.

use std::cell::Cell;

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetParent,
                GetWindowLongPtrW, GetWindowTextW, IsWindowVisible, RegisterClassW, SW_HIDE,
                SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
                WINDOWPOS, WM_CREATE, WM_PARENTNOTIFY, WM_WINDOWPOSCHANGING, WNDCLASSW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::BOOL,
};

use crate::{
    error::{Code, Result},
    library::Function,
    text::wide_zero,
};

/// What a window is asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// A message, with its two parameters.
    Message(u32, usize, isize),
    /// To go to another place beside its parent.
    Move(i32, i32),
    /// To get another size.
    Resize(i32, i32),
    /// To show or to hide itself.
    Show(bool),
    /// Whether the user sees it.
    IsVisible,
    /// The window of its form.
    Parent,
    /// Another program made a window within it, which nobody will see.
    Child,
}

/// Answers an event of a window. Nothing stands for what Windows does by itself.
pub type Handler = fn(window: isize, event: Event) -> Option<isize>;

thread_local! {
    static HANDLER: Cell<Option<Handler>> = const { Cell::new(None) };

    /// Whether this program moves the window, and no script does.
    static IS_OURS: Cell<bool> = const { Cell::new(false) };
}

/// Marks the windows of this module.
const MARK: isize = 0x6e73_6877;

fn ask(window: HWND, event: Event) -> Option<isize> {
    if IS_OURS.get() {
        return None;
    }
    HANDLER.get()?(window as isize, event)
}

fn ours<T>(work: impl FnOnce() -> T) -> T {
    let before = IS_OURS.replace(true);
    let result = work();
    IS_OURS.set(before);
    result
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_WINDOWPOSCHANGING && !IS_OURS.get() {
        // SAFETY: Windows passes the address of this structure, which may be changed.
        let position = unsafe { &mut *(lparam as *mut WINDOWPOS) };
        let flags = position.flags;
        position.flags |= SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
        position.flags &= !(SWP_SHOWWINDOW | SWP_HIDEWINDOW);
        let (x, y, width, height) = (position.x, position.y, position.cx, position.cy);
        if flags & SWP_NOMOVE == 0 {
            ask(window, Event::Move(x, y));
        }
        if flags & SWP_NOSIZE == 0 {
            ask(window, Event::Resize(width, height));
        }
        if flags & (SWP_SHOWWINDOW | SWP_HIDEWINDOW) != 0 {
            ask(window, Event::Show(flags & SWP_SHOWWINDOW != 0));
        }
        return 0;
    }
    let event = match message {
        WM_PARENTNOTIFY if wparam as u32 & 0xFFFF == WM_CREATE => Event::Child,
        _ => Event::Message(message, wparam, lparam),
    };
    ask(window, event).unwrap_or_else(|| {
        // SAFETY: the values are those of this message.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    })
}

/// Makes a window for a control of a class.
pub fn create(class: &str, handler: Handler) -> Result<isize> {
    HANDLER.set(Some(handler));
    let name = wide_zero(class);
    // SAFETY: the texts end with a zero, and the structure is complete.
    let window = ours(|| unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let info = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..WNDCLASSW::default()
        };
        // It fails for the second control of a class, which is there already.
        RegisterClassW(&raw const info);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    });
    if window.is_null() {
        return Err(Code::last());
    }
    // SAFETY: the window was just made.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, MARK as _) };
    Ok(window as isize)
}

/// Puts a window where its control is on the screen: its left and top edge, its width and its height.
pub fn place(window: isize, [left, top, width, height]: [i32; 4], is_enabled: bool) {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: the functions accept a window that is gone.
    ours(|| unsafe {
        let window = window as HWND;
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            left,
            top,
            width,
            height,
            flags,
        );
        EnableWindow(window, i32::from(is_enabled));
    });
}

/// Removes a window.
pub fn destroy(window: isize) {
    // SAFETY: the function accepts a window that is gone.
    ours(|| unsafe { DestroyWindow(window as HWND) });
}

/// Sets the title of a window of this program.
pub fn set_title(window: isize, title: &str) {
    // SAFETY: the text ends with a zero. A window that is gone has no effect.
    unsafe { SetWindowTextW(window as HWND, wide_zero(title).as_ptr()) };
}

/// Where the inside of a window starts on the screen.
pub fn client_origin(window: isize) -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: there is a place for the point.
    unsafe { ClientToScreen(window as HWND, &raw mut point) };
    (point.x, point.y)
}

/// Reads the text that a message points to.
///
/// # Safety
/// `address` must be 0, or the address of a text that ends with a zero.
pub unsafe fn read_text(address: isize) -> String {
    let address = address as *const u16;
    if address.is_null() {
        return String::new();
    }
    let mut length = 0;
    // SAFETY: as the caller says.
    unsafe {
        while *address.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(address, length))
    }
}

/// Writes a text with a zero behind it, cut to so many units with the zero. Returns how many were written without it.
///
/// # Safety
/// `address` must be 0, or have room for so many units.
pub unsafe fn write_text(address: isize, room: usize, text: &str) -> usize {
    let address = address as *mut u16;
    let Some(room) = room.checked_sub(1).filter(|_| !address.is_null()) else {
        return 0;
    };
    let units: Vec<u16> = text.encode_utf16().take(room).collect();
    // SAFETY: as the caller says.
    unsafe {
        address.copy_from_nonoverlapping(units.as_ptr(), units.len());
        address.add(units.len()).write(0);
    }
    units.len()
}

/// Writes a number, if there is a place for it.
///
/// # Safety
/// `address` must be 0, or the address of such a number.
pub unsafe fn write_number(address: usize, number: u32) {
    if address != 0 {
        // SAFETY: as the caller says.
        unsafe { (address as *mut u32).write_unaligned(number) }
    }
}

fn is_control(window: HWND) -> bool {
    // SAFETY: the function accepts any window.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as isize == MARK }
}

/// The function to call in place of one of `user32.dll`, by its name, as Windows knows that these windows are hidden.
pub fn replacement(name: &str) -> Option<Function> {
    let show: unsafe extern "system" fn(HWND, i32) -> BOOL = show_window;
    let is_visible: unsafe extern "system" fn(HWND) -> BOOL = is_window_visible;
    let parent: unsafe extern "system" fn(HWND) -> HWND = get_parent;
    match name {
        "ShowWindow" => Some(Function::at(show as usize)),
        "IsWindowVisible" => Some(Function::at(is_visible as usize)),
        "GetParent" => Some(Function::at(parent as usize)),
        _ => None,
    }
}

unsafe extern "system" fn show_window(window: HWND, command: i32) -> BOOL {
    if !is_control(window) {
        // SAFETY: the function accepts any window.
        return unsafe { ShowWindow(window, command) };
    }
    let was_visible = ask(window, Event::IsVisible).unwrap_or_default();
    ask(window, Event::Show(command != SW_HIDE));
    was_visible as BOOL
}

unsafe extern "system" fn is_window_visible(window: HWND) -> BOOL {
    match is_control(window) {
        true => ask(window, Event::IsVisible).unwrap_or_default() as BOOL,
        // SAFETY: the function accepts any window.
        false => unsafe { IsWindowVisible(window) },
    }
}

unsafe extern "system" fn get_parent(window: HWND) -> HWND {
    match is_control(window) {
        true => ask(window, Event::Parent).unwrap_or_default() as HWND,
        // SAFETY: the function accepts any window.
        false => unsafe { GetParent(window) },
    }
}

/// The text of a window.
pub fn text_of(window: isize) -> String {
    let mut units = [0_u16; 512];
    // SAFETY: there is room for so many units.
    let length = unsafe { GetWindowTextW(window as HWND, units.as_mut_ptr(), units.len() as i32) };
    String::from_utf16_lossy(&units[..length as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(_window: isize, event: Event) -> Option<isize> {
        const WM_GETTEXT: u32 = 13;
        match event {
            Event::Message(WM_GETTEXT, room, address) => {
                // SAFETY: Windows passes the room that there is.
                Some(unsafe { write_text(address, room, "Next") } as isize)
            }
            Event::IsVisible => Some(1),
            _ => None,
        }
    }

    #[test]
    fn a_window_answers_for_its_control() {
        let window = create("TNewButton", answer).unwrap();
        assert!(create("TNewButton", answer).is_ok());
        place(window, [10, 20, 75, 25], true);
        assert_eq!(client_origin(window), (10, 20));
        assert_eq!(text_of(window), "Next");
        // SAFETY: the functions accept any window.
        unsafe {
            assert_eq!(is_window_visible(window as HWND), 1);
            assert_eq!(IsWindowVisible(window as HWND), 0);
            // A script cannot bring it to the screen.
            ShowWindow(window as HWND, 5);
            assert_eq!(IsWindowVisible(window as HWND), 0);
        }
        destroy(window);
    }

    #[test]
    fn a_text_is_cut_to_the_room() {
        let mut units = [1_u16; 4];
        // SAFETY: there is so much room.
        let written = unsafe { write_text(units.as_mut_ptr() as isize, 4, "Install") };
        assert_eq!((written, units), (3, [73, 110, 115, 0]));
        // SAFETY: the text ends with a zero.
        assert_eq!(unsafe { read_text(units.as_ptr() as isize) }, "Ins");
    }
}
