//! Window procedures of scripts, for windows that belong to another thread.
//!
//! A script replaces the procedure of a window with `SetWindowLong` and passes what it does not want to
//! `CallWindowProc`. Windows calls a procedure on the thread of its window, but a procedure of the script has to run on
//! that of the script, and the procedure before it on that of the window. So [`relay`] takes the place of the script's
//! procedure, and each side asks the other with a message that it sends. A thread that waits for the answer to such a
//! message still answers those that others send to it, so the two never wait for each other.

use std::{
    cell::Cell,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicIsize, AtomicU8, Ordering},
    },
    time::Duration,
};

#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrA, GetWindowLongPtrW, SetWindowLongPtrA,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CallWindowProcA, CallWindowProcW, CreateWindowExW, DefWindowProcA, DefWindowProcW,
        GWLP_WNDPROC, GetWindowLongA, GetWindowLongW, HWND_MESSAGE, MSG, PM_NOREMOVE,
        PM_QS_SENDMESSAGE, PeekMessageW, RegisterClassW, RegisterWindowMessageW, SMTO_NORMAL,
        SendMessageTimeoutW, SendMessageW, SetWindowLongA, SetWindowLongPtrW, SetWindowLongW,
        WM_NCDESTROY, WNDCLASSW, WNDPROC,
    },
};

use crate::{library::Function, text::wide_zero, timers::is_of_other_thread};

/// How long a window waits for a script that is busy. Then the message goes to the procedure of the window itself.
const PATIENCE: u32 = 2000;

/// The name of a window on the thread of the script, and of the message that both sides send.
const NAME: &str = "NSH Setup window procedure";

/// A window whose procedure a script replaced.
#[derive(Clone, Copy)]
struct Hook {
    window: isize,
    /// The procedure of the window itself.
    original: isize,
    /// That of the script, or the original after the script has put it back.
    current: isize,
    /// The window on the thread of the script that calls it.
    caller: isize,
}

static HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());

thread_local! {
    /// The window on this thread that calls procedures of the script.
    static CALLER: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
}

const WAITING: u8 = 0;
const STARTED: u8 = 1;
const CANCELLED: u8 = 2;
const DONE: u8 = 3;

/// A message for a procedure of the script.
struct Call {
    procedure: isize,
    window: isize,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    result: AtomicIsize,
    /// The script may come to a call after the window has given up on it. What it points to is gone then.
    state: AtomicU8,
}

/// A message for the procedure of the window itself.
struct Original {
    /// Zero asks for `DefWindowProc`.
    procedure: isize,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
}

fn hooks() -> MutexGuard<'static, Vec<Hook>> {
    HOOKS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hook(window: HWND) -> Option<Hook> {
    hooks()
        .iter()
        .copied()
        .find(|hook| hook.window == window as isize)
}

/// The number of the message that the two sides send.
fn ask() -> u32 {
    static ASK: OnceLock<u32> = OnceLock::new();
    *ASK.get_or_init(|| {
        let name = wide_zero(NAME);
        // SAFETY: the text ends with a zero.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

/// # Safety
///
/// `address` is that of a window procedure, or what Windows gave for one.
unsafe fn procedure(address: isize) -> WNDPROC {
    // SAFETY: as the caller says. Zero is `None`.
    unsafe { std::mem::transmute::<isize, WNDPROC>(address) }
}

/// The function to call in place of one of `user32.dll`, by its name.
pub fn replacement(name: &str) -> Option<Function> {
    type Set = unsafe extern "system" fn(HWND, i32, i32) -> i32;
    type Get = unsafe extern "system" fn(HWND, i32) -> i32;
    type CallProcedure = unsafe extern "system" fn(isize, HWND, u32, WPARAM, LPARAM) -> LRESULT;
    type CallDefault = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

    let address = match name {
        "SetWindowLongA" => set_long::<false> as Set as usize,
        "SetWindowLongW" => set_long::<true> as Set as usize,
        "GetWindowLongA" => get_long::<false> as Get as usize,
        "GetWindowLongW" => get_long::<true> as Get as usize,
        "CallWindowProcA" => call_procedure::<false> as CallProcedure as usize,
        "CallWindowProcW" => call_procedure::<true> as CallProcedure as usize,
        "DefWindowProcA" => call_default::<false> as CallDefault as usize,
        "DefWindowProcW" => call_default::<true> as CallDefault as usize,
        #[cfg(target_pointer_width = "64")]
        _ => return wide::replacement(name),
        #[cfg(not(target_pointer_width = "64"))]
        _ => return None,
    };
    Some(Function::at(address))
}

/// The functions that only the 64-bit `user32.dll` has.
#[cfg(target_pointer_width = "64")]
mod wide {
    use super::*;

    type Set = unsafe extern "system" fn(HWND, i32, isize) -> isize;
    type Get = unsafe extern "system" fn(HWND, i32) -> isize;

    pub(super) fn replacement(name: &str) -> Option<Function> {
        let address = match name {
            "SetWindowLongPtrA" => set_pointer::<false> as Set as usize,
            "SetWindowLongPtrW" => set_pointer::<true> as Set as usize,
            "GetWindowLongPtrA" => get_pointer::<false> as Get as usize,
            "GetWindowLongPtrW" => get_pointer::<true> as Get as usize,
            _ => return None,
        };
        Some(Function::at(address))
    }

    unsafe extern "system" fn set_pointer<const WIDE: bool>(
        window: HWND,
        index: i32,
        value: isize,
    ) -> isize {
        if index == GWLP_WNDPROC
            && let Some(before) = replace(window, value)
        {
            return before;
        }
        // SAFETY: as the caller says.
        unsafe {
            match WIDE {
                true => SetWindowLongPtrW(window, index, value),
                false => SetWindowLongPtrA(window, index, value),
            }
        }
    }

    unsafe extern "system" fn get_pointer<const WIDE: bool>(window: HWND, index: i32) -> isize {
        if index == GWLP_WNDPROC
            && let Some(hook) = hook(window)
        {
            return hook.current;
        }
        // SAFETY: as the caller says.
        unsafe {
            match WIDE {
                true => GetWindowLongPtrW(window, index),
                false => GetWindowLongPtrA(window, index),
            }
        }
    }
}

unsafe extern "system" fn set_long<const WIDE: bool>(window: HWND, index: i32, value: i32) -> i32 {
    if index == GWLP_WNDPROC
        && let Some(before) = replace(window, value as isize)
    {
        return before as i32;
    }
    // SAFETY: as the caller says.
    unsafe {
        match WIDE {
            true => SetWindowLongW(window, index, value),
            false => SetWindowLongA(window, index, value),
        }
    }
}

unsafe extern "system" fn get_long<const WIDE: bool>(window: HWND, index: i32) -> i32 {
    if index == GWLP_WNDPROC
        && let Some(hook) = hook(window)
    {
        return hook.current as i32;
    }
    // SAFETY: as the caller says.
    unsafe {
        match WIDE {
            true => GetWindowLongW(window, index),
            false => GetWindowLongA(window, index),
        }
    }
}

unsafe extern "system" fn call_procedure<const WIDE: bool>(
    address: isize,
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if hook(window).is_some_and(|hook| hook.original == address) {
        return ask_window(window, address, message, wparam, lparam);
    }
    // SAFETY: as the caller says.
    unsafe {
        let procedure = procedure(address);
        match WIDE {
            true => CallWindowProcW(procedure, window, message, wparam, lparam),
            false => CallWindowProcA(procedure, window, message, wparam, lparam),
        }
    }
}

unsafe extern "system" fn call_default<const WIDE: bool>(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if hook(window).is_some() {
        return ask_window(window, 0, message, wparam, lparam);
    }
    // SAFETY: as the caller says.
    unsafe {
        match WIDE {
            true => DefWindowProcW(window, message, wparam, lparam),
            false => DefWindowProcA(window, message, wparam, lparam),
        }
    }
}

/// Gives a window of another thread a procedure of the script. Returns the one before, or `None` for a window that
/// Windows can do this for.
fn replace(window: HWND, new: isize) -> Option<isize> {
    let is_other = is_of_other_thread(window as isize);
    if is_other && CALLER.get().is_null() {
        CALLER.set(create_caller());
    }
    let caller = CALLER.get() as isize;
    let mut hooks = hooks();
    if let Some(hook) = hooks.iter_mut().find(|hook| hook.window == window as isize) {
        return Some(std::mem::replace(&mut hook.current, new));
    }
    if !is_other || caller == 0 {
        return None;
    }
    // SAFETY: the window belongs to this program. `relay` waits for the lock, and finds the hook then.
    let original = unsafe {
        SetWindowLongPtrW(window, GWLP_WNDPROC, relay as *const () as isize as _) as isize
    };
    if original != 0 {
        hooks.push(Hook {
            window: window as isize,
            original,
            current: new,
            caller,
        });
    }
    Some(original)
}

/// Gives all windows their own procedures back, as those of the script cannot run anymore.
pub fn release() {
    for hook in hooks().iter_mut() {
        hook.current = hook.original;
    }
}

/// Makes the window on this thread that calls procedures of the script.
fn create_caller() -> HWND {
    let name = wide_zero(NAME);
    // SAFETY: the texts end with a zero, and the structure is complete.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let info = WNDCLASSW {
            lpfnWndProc: Some(caller),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..WNDCLASSW::default()
        };
        // It fails if the class is there already.
        RegisterClassW(&raw const info);
        CreateWindowExW(
            0,
            name.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    }
}

/// Calls the procedure of the window itself, on its thread.
fn ask_window(
    window: HWND,
    procedure: isize,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let original = Original {
        procedure,
        message,
        wparam,
        lparam,
    };
    // SAFETY: `relay` reads the structure before this returns.
    unsafe { SendMessageW(window, ask(), 0, (&raw const original) as LPARAM) }
}

/// Calls a procedure of the script, on its thread. Returns `None` if the script was busy for too long.
fn ask_script(hook: &Hook, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let call = Arc::new(Call {
        procedure: hook.current,
        window: hook.window,
        message,
        wparam,
        lparam,
        result: AtomicIsize::new(0),
        state: AtomicU8::new(WAITING),
    });
    // The caller's window owns this. It is lost if the message never arrives.
    let passed = Arc::into_raw(call.clone());
    // SAFETY: the window takes the address of a call.
    unsafe {
        SendMessageTimeoutW(
            hook.caller as HWND,
            ask(),
            0,
            passed as LPARAM,
            SMTO_NORMAL,
            PATIENCE,
            std::ptr::null_mut(),
        );
    }
    let cancelled =
        call.state
            .compare_exchange(WAITING, CANCELLED, Ordering::AcqRel, Ordering::Acquire);
    if cancelled.is_ok() {
        return None;
    }
    // The script is at it, and may use what the message points to. So this waits, and answers what the script asks.
    while call.state.load(Ordering::Acquire) != DONE {
        let mut message = MSG::default();
        // SAFETY: there is a place for the message. It answers the messages that were sent.
        unsafe {
            PeekMessageW(
                &raw mut message,
                std::ptr::null_mut(),
                0,
                0,
                PM_NOREMOVE | PM_QS_SENDMESSAGE,
            );
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Some(call.result.load(Ordering::Acquire))
}

/// The procedure of the windows in [`HOOKS`], on their threads.
unsafe extern "system" fn relay(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let Some(hook) = hook(window) else {
        // SAFETY: the values are those of this message.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    if message == ask() {
        // SAFETY: only `ask_window` sends this message, with the address of this structure, and waits for the answer.
        unsafe {
            let call = &*(lparam as *const Original);
            return match procedure(call.procedure) {
                None => DefWindowProcW(window, call.message, call.wparam, call.lparam),
                original => {
                    CallWindowProcW(original, window, call.message, call.wparam, call.lparam)
                }
            };
        }
    }
    let answer = match hook.current == hook.original {
        true => None,
        false => ask_script(&hook, message, wparam, lparam),
    };
    let result = answer.unwrap_or_else(|| {
        // SAFETY: the values are those of this message, and the procedure is that of the window.
        unsafe { CallWindowProcW(procedure(hook.original), window, message, wparam, lparam) }
    });
    if message == WM_NCDESTROY {
        hooks().retain(|hook| hook.window != window as isize);
    }
    result
}

/// The procedure of the window on the thread of the script.
unsafe extern "system" fn caller(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != ask() || lparam == 0 {
        // SAFETY: the values are those of this message.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // SAFETY: only `ask_script` sends this message, and gives up what it points to.
    let call = unsafe { Arc::from_raw(lparam as *const Call) };
    let started =
        call.state
            .compare_exchange(WAITING, STARTED, Ordering::AcqRel, Ordering::Acquire);
    if started.is_err() {
        return 0;
    }
    // SAFETY: the script gave a window procedure. The window waits, so the values are still good.
    let result = unsafe {
        CallWindowProcW(
            procedure(call.procedure),
            call.window as HWND,
            call.message,
            call.wparam,
            call.lparam,
        )
    };
    call.result.store(result, Ordering::Release);
    call.state.store(DONE, Ordering::Release);
    0
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyWindow, DispatchMessageW, GetMessageW, GetWindowLongPtrW, PostMessageW,
        PostQuitMessage, WM_APP, WM_DESTROY,
    };

    use super::{
        AtomicIsize, CreateWindowExW, DefWindowProcW, GWLP_WNDPROC, HWND, HWND_MESSAGE, LPARAM,
        LRESULT, MSG, Mutex, OnceLock, Ordering, PM_NOREMOVE, PeekMessageW, RegisterClassW,
        SendMessageW, WNDCLASSW, WPARAM, call_procedure, hook, hooks, replace, replacement,
        wide_zero,
    };

    static THREADS: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
    static SCRIPT: OnceLock<std::thread::ThreadId> = OnceLock::new();
    static ORIGINAL: AtomicIsize = AtomicIsize::new(0);

    fn note(message: u32) {
        let is_script = SCRIPT.get() == Some(&std::thread::current().id());
        THREADS.lock().unwrap().push((message, is_script));
    }

    /// The window's own procedure.
    unsafe extern "system" fn own(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_APP => {
                note(message);
                (wparam + 1) as LRESULT
            }
            WM_DESTROY => {
                // SAFETY: it only leaves the loop of this thread.
                unsafe { PostQuitMessage(0) };
                0
            }
            // SAFETY: the values are those of this message.
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    /// The procedure of a script. It passes each message on, and asks for twice as much.
    unsafe extern "system" fn script(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_APP {
            note(message + 1);
        }
        let original = ORIGINAL.load(Ordering::SeqCst);
        // SAFETY: the values are those of this message.
        let result = unsafe { call_procedure::<true>(original, window, message, wparam, lparam) };
        if message == WM_APP {
            result * 2
        } else {
            result
        }
    }

    #[test]
    fn each_procedure_runs_on_its_thread() {
        SCRIPT.set(std::thread::current().id()).unwrap();
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let name = wide_zero("NSH Setup test");
            // SAFETY: the texts end with a zero, and the structures are complete.
            unsafe {
                let info = WNDCLASSW {
                    lpfnWndProc: Some(own),
                    lpszClassName: name.as_ptr(),
                    ..WNDCLASSW::default()
                };
                RegisterClassW(&raw const info);
                let none = std::ptr::null_mut;
                let window = CreateWindowExW(
                    0,
                    name.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    none(),
                    none(),
                    std::ptr::null(),
                );
                sender.send(window as isize).unwrap();
                let mut message = MSG::default();
                while GetMessageW(&raw mut message, none(), 0, 0) > 0 {
                    if message.message == WM_APP + 9 {
                        DestroyWindow(window);
                    }
                    DispatchMessageW(&raw const message);
                }
            }
        });
        let window = receiver.recv().unwrap() as HWND;
        // SAFETY: the window is there until the end.
        unsafe {
            let own_address = GetWindowLongPtrW(window, GWLP_WNDPROC) as isize;
            let original = replace(window, script as *const () as isize).unwrap();
            assert_eq!(original, own_address);
            ORIGINAL.store(original, Ordering::SeqCst);

            // The window hears of it from a third thread, as the system would tell it.
            let target = window as isize;
            let (sender, answer) = mpsc::channel();
            std::thread::spawn(move || sender.send(SendMessageW(target as HWND, WM_APP, 20, 0)));
            let value = loop {
                let mut message = MSG::default();
                PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                if let Ok(value) = answer.try_recv() {
                    break value;
                }
            };
            assert_eq!(value, 42);
            assert_eq!(
                *THREADS.lock().unwrap(),
                [(WM_APP + 1, true), (WM_APP, false)]
            );

            // The script can send a message itself.
            assert_eq!(SendMessageW(window, WM_APP, 1, 0), 4);
            assert_eq!(hook(window).unwrap().current, script as *const () as isize);

            replace(window, original);
            assert_eq!(SendMessageW(window, WM_APP, 1, 0), 2);
            PostMessageW(window, WM_APP + 9, 0, 0);
        }
        thread.join().unwrap();
        assert!(hooks().is_empty());
    }

    #[test]
    fn only_functions_for_procedures_are_replaced() {
        assert!(replacement("SetWindowLongW").is_some());
        assert!(replacement("CallWindowProcA").is_some());
        assert_eq!(
            replacement("SetWindowLongPtrW").is_some(),
            cfg!(target_pointer_width = "64")
        );
        assert!(replacement("SetWindowTextW").is_none());
    }
}
