// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Message boxes that Windows draws.

use std::ptr::{null, null_mut};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
        UI::{
            Controls::{
                TASKDIALOG_BUTTON, TASKDIALOG_COMMON_BUTTON_FLAGS, TASKDIALOGCONFIG,
                TASKDIALOGCONFIG_0, TD_ERROR_ICON, TD_INFORMATION_ICON, TD_WARNING_ICON,
                TDCBF_CANCEL_BUTTON, TDCBF_NO_BUTTON, TDCBF_OK_BUTTON, TDCBF_RETRY_BUTTON,
                TDCBF_YES_BUTTON, TDF_RTL_LAYOUT, TDF_SIZE_TO_CONTENT, TDF_USE_COMMAND_LINKS,
                TDM_SET_BUTTON_ELEVATION_REQUIRED_STATE, TDN_CREATED,
            },
            WindowsAndMessaging::{
                MB_ICONEXCLAMATION, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONSTOP, MB_RIGHT,
                MB_RTLREADING, MB_SETFOREGROUND, MessageBoxW, SendMessageW,
            },
        },
    },
    core::{BOOL, HRESULT, PCWSTR, w},
};

use crate::{messages::Window, text::wide_zero};

/// What a message box is about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Something to know.
    Information,
    /// A question.
    Confirmation,
    /// A problem that can be solved.
    Error,
    /// A problem that ends the program.
    CriticalError,
}

/// The buttons of a message box, by the numbers of Windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Buttons(pub u32);

impl Buttons {
    /// The same buttons, with another one that the Enter key presses, counted from 1.
    #[must_use]
    pub fn with_default(self, number: u32) -> Self {
        Self(self.0 | (number - 1) << 8)
    }

    /// OK.
    pub const OK: Self = Self(0);
    /// OK and Cancel.
    pub const OK_CANCEL: Self = Self(1);
    /// Abort, Retry and Ignore.
    pub const ABORT_RETRY_IGNORE: Self = Self(2);
    /// Yes, No and Cancel.
    pub const YES_NO_CANCEL: Self = Self(3);
    /// Yes and No.
    pub const YES_NO: Self = Self(4);
    /// Retry and Cancel.
    pub const RETRY_CANCEL: Self = Self(5);

    /// A flag that puts the box in front of all windows.
    pub const SET_FOREGROUND: u32 = MB_SETFOREGROUND;

    /// The buttons without the other flags.
    pub fn kind(self) -> Self {
        Self(self.0 & 0xf)
    }
}

/// The button that closed a message box, by the numbers of Windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Answer(pub i32);

impl Answer {
    /// Windows could not show the box.
    pub const FAILED: Self = Self(0);
    /// OK.
    pub const OK: Self = Self(1);
    /// Cancel.
    pub const CANCEL: Self = Self(2);
    /// Abort.
    pub const ABORT: Self = Self(3);
    /// Retry.
    pub const RETRY: Self = Self(4);
    /// Ignore.
    pub const IGNORE: Self = Self(5);
    /// Yes.
    pub const YES: Self = Self(6);
    /// No.
    pub const NO: Self = Self(7);
}

/// Shows a simple message box. `buttons` may have more flags of Windows.
pub fn message(
    owner: Window,
    text: &str,
    caption: &str,
    kind: Kind,
    buttons: Buttons,
    right_to_left: bool,
) -> Answer {
    let mut flags = buttons.0;
    flags |= match kind {
        Kind::Information => MB_ICONINFORMATION,
        Kind::Confirmation => MB_ICONQUESTION,
        Kind::Error => MB_ICONEXCLAMATION,
        Kind::CriticalError => MB_ICONSTOP,
    };
    if right_to_left {
        flags |= MB_RTLREADING | MB_RIGHT;
    }
    // SAFETY: both texts end with a zero.
    Answer(unsafe {
        MessageBoxW(
            owner.handle(),
            wide_zero(text).as_ptr(),
            wide_zero(caption).as_ptr(),
            flags,
        )
    })
}

/// A message box whose buttons say what they do.
#[derive(Clone, Copy, Debug)]
pub struct TaskDialog<'a> {
    /// The question or the main point.
    pub instruction: &'a str,
    /// The details.
    pub text: &'a str,
    /// The title of the window.
    pub caption: &'a str,
    /// What it is about.
    pub kind: Kind,
    /// What the buttons answer.
    pub buttons: Buttons,
    /// The texts of the buttons, in the order in which they are shown: Retry and Ignore come before Abort.
    pub labels: &'a [&'a str],
    /// The text of a check box, or an empty text.
    pub verification: &'a str,
    /// Whether the language is written from right to left.
    pub right_to_left: bool,
    /// The button that shows a shield, or [`Answer::FAILED`] for none.
    pub shield: Answer,
}

/// Puts the shield on a button when the box opens.
unsafe extern "system" fn show_shield(
    window: HWND,
    message: u32,
    _: WPARAM,
    _: LPARAM,
    button: isize,
) -> HRESULT {
    if message == TDN_CREATED as u32 {
        // SAFETY: the window is the box that calls this function.
        unsafe {
            SendMessageW(
                window,
                TDM_SET_BUTTON_ELEVATION_REQUIRED_STATE as u32,
                button as usize,
                1,
            )
        };
    }
    0
}

/// The numbers of the buttons with labels, and the flags of those that Windows labels.
fn button_ids(buttons: Buttons, labels: usize) -> (Vec<Answer>, TASKDIALOG_COMMON_BUTTON_FLAGS) {
    let (ids, common, cancel): (&[Answer], _, _) = match buttons.kind() {
        Buttons::OK => (&[Answer::OK], TDCBF_OK_BUTTON, false),
        Buttons::OK_CANCEL => (&[Answer::OK], TDCBF_OK_BUTTON, true),
        Buttons::YES_NO => (
            &[Answer::YES, Answer::NO],
            TDCBF_YES_BUTTON | TDCBF_NO_BUTTON,
            false,
        ),
        Buttons::YES_NO_CANCEL => (
            &[Answer::YES, Answer::NO],
            TDCBF_YES_BUTTON | TDCBF_NO_BUTTON,
            true,
        ),
        Buttons::RETRY_CANCEL => (&[Answer::RETRY], TDCBF_RETRY_BUTTON, true),
        _ => (&[Answer::RETRY, Answer::IGNORE, Answer::ABORT], 0, false),
    };
    let cancel_flag = if cancel { TDCBF_CANCEL_BUTTON } else { 0 };
    let mut ids = ids.to_vec();
    match labels {
        0 => (Vec::new(), common | cancel_flag),
        labels if cancel && labels > ids.len() => {
            ids.push(Answer::CANCEL);
            (ids, 0)
        }
        labels => {
            ids.truncate(labels);
            (ids, cancel_flag)
        }
    }
}

type Indirect =
    unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

/// Finds the function when it is needed. A program without the right manifest gets a library that does not have it,
/// and would not start if it asked for it in advance.
fn task_dialog_indirect() -> Option<Indirect> {
    // SAFETY: the function has this type in every library that has it.
    unsafe {
        let library = LoadLibraryW(w!("comctl32.dll"));
        if library.is_null() {
            return None;
        }
        let function = GetProcAddress(library, c"TaskDialogIndirect".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Indirect,
        >(function))
    }
}

impl TaskDialog<'_> {
    /// Shows the box. Also returns whether the check box is checked.
    pub fn show(&self, owner: Window) -> (Answer, bool) {
        let labels: Vec<Vec<u16>> = self.labels.iter().map(wide_zero).collect();
        let (ids, common) = button_ids(self.buttons, labels.len());
        let buttons: Vec<TASKDIALOG_BUTTON> = labels
            .iter()
            .zip(ids)
            .map(|(label, id)| TASKDIALOG_BUTTON {
                nButtonID: id.0,
                pszButtonText: label.as_ptr(),
            })
            .collect();
        let icon: PCWSTR = match self.kind {
            Kind::Information => TD_INFORMATION_ICON,
            Kind::Confirmation => null(),
            Kind::Error => TD_WARNING_ICON,
            Kind::CriticalError => TD_ERROR_ICON,
        };
        let mut flags = 0;
        // Paths must not be broken into lines.
        if self.text.contains(":\\") || self.text.contains("\\\\") {
            flags |= TDF_SIZE_TO_CONTENT;
        }
        if self.right_to_left {
            flags |= TDF_RTL_LAYOUT;
        }
        if !buttons.is_empty() {
            flags |= TDF_USE_COMMAND_LINKS;
        }
        let caption = wide_zero(self.caption);
        let instruction = wide_zero(self.instruction);
        let text = wide_zero(self.text);
        let verification = wide_zero(self.verification);
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: owner.handle(),
            dwFlags: flags,
            dwCommonButtons: common,
            pszWindowTitle: caption.as_ptr(),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: icon },
            pszMainInstruction: instruction.as_ptr(),
            pszContent: text.as_ptr(),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            pszVerificationText: match self.verification {
                "" => null(),
                _ => verification.as_ptr(),
            },
            pfCallback: (self.shield != Answer::FAILED).then_some(show_shield),
            lpCallbackData: self.shield.0 as isize,
            ..Default::default()
        };
        let Some(task_dialog_indirect) = task_dialog_indirect() else {
            return (Answer::FAILED, false);
        };
        let (mut button, mut checked) = (0, 0);
        // SAFETY: all texts end with a zero, there are as many buttons as said, and both live until the box closes.
        let result = unsafe {
            task_dialog_indirect(
                &raw const config,
                &raw mut button,
                null_mut(),
                &raw mut checked,
            )
        };
        match result {
            0 => (Answer(button), checked != 0),
            _ => (Answer::FAILED, false),
        }
    }
}

/// The window that has the attention of the user, if it belongs to this thread.
pub fn active_window() -> Window {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    // SAFETY: the function has no requirements.
    let window: HWND = unsafe { GetActiveWindow() };
    Window(window as usize as u32)
}

/// The window of this program that owns message boxes: the one in front, or else any that can be seen.
pub fn front_window() -> Window {
    use windows_sys::{
        Win32::{
            Foundation::LPARAM,
            System::Threading::GetCurrentProcessId,
            UI::WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowThreadProcessId,
                IsWindowVisible,
            },
        },
        core::BOOL,
    };
    fn is_own(window: HWND) -> bool {
        let mut process = 0;
        // SAFETY: the functions accept any window, even one that is gone.
        unsafe {
            GetWindowThreadProcessId(window, &raw mut process);
            process == GetCurrentProcessId() && IsWindowVisible(window) != 0
        }
    }
    unsafe extern "system" fn check(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the function accepts any window.
        let is_owned = unsafe { !GetWindow(window, GW_OWNER).is_null() };
        if is_owned || !is_own(window) {
            return 1;
        }
        // SAFETY: `found` passes the address of a value that outlives the search.
        unsafe { *(found as *mut HWND) = window };
        0
    }
    // SAFETY: `check` gets the address of `found` as it expects it.
    unsafe {
        let mut found = GetForegroundWindow();
        if !is_own(found) {
            found = std::ptr::null_mut();
            EnumWindows(Some(check), &raw mut found as LPARAM);
        }
        Window(found as usize as u32)
    }
}
