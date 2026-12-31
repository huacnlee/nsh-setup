// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The dialogs of Windows that ask for a folder or a file.

use std::ptr::null;

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::Shell::{
            FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileDialog, IShellItem,
            SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        },
    },
    core::PCWSTR,
};
use windows_sys::Win32::{
    Foundation::LPARAM,
    System::Threading::GetCurrentThreadId,
    UI::{
        Controls::Dialogs::{
            CommDlgExtendedError, FNERR_INVALIDFILENAME, GetOpenFileNameW, GetSaveFileNameW,
            OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
            OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        Input::KeyboardAndMouse::{
            EnableWindow, GetActiveWindow, IsWindowEnabled, SetActiveWindow,
        },
        WindowsAndMessaging::{EnumThreadWindows, IsWindowVisible},
    },
};

use crate::{
    messages::Window,
    text::{from_pointer, from_wide, wide, wide_zero},
};

/// Keeps the windows of this thread from being used, until it is dropped.
struct Disabled {
    windows: Vec<windows_sys::Win32::Foundation::HWND>,
    active: windows_sys::Win32::Foundation::HWND,
}

impl Disabled {
    /// `owner` is not touched, as the dialog disables it.
    fn new(owner: Window) -> Self {
        unsafe extern "system" fn add(
            window: windows_sys::Win32::Foundation::HWND,
            found: LPARAM,
        ) -> i32 {
            // SAFETY: the function below passes this list.
            let (owner, windows) = unsafe {
                &mut *(found as *mut (Window, Vec<windows_sys::Win32::Foundation::HWND>))
            };
            // SAFETY: the window comes from Windows.
            unsafe {
                if window != owner.handle()
                    && IsWindowVisible(window) != 0
                    && IsWindowEnabled(window) != 0
                {
                    EnableWindow(window, 0);
                    windows.push(window);
                }
            }
            1
        }
        let mut found = (owner, Vec::new());
        // SAFETY: the list lives until the function returns.
        unsafe {
            let active = GetActiveWindow();
            EnumThreadWindows(GetCurrentThreadId(), Some(add), &raw mut found as LPARAM);
            Self {
                windows: found.1,
                active,
            }
        }
    }
}

impl Drop for Disabled {
    fn drop(&mut self) {
        // SAFETY: windows that are gone are ignored.
        unsafe {
            for &window in &self.windows {
                EnableWindow(window, 1);
            }
            SetActiveWindow(self.active);
        }
    }
}

/// Lets the user select a folder. `folder` is where the dialog begins.
pub fn folder(prompt: &str, folder: &str, owner: Window) -> Option<String> {
    let _disabled = Disabled::new(owner);
    // A single period at the end is not for a title.
    let title = match prompt.find('.') {
        Some(at) if at + 1 == prompt.len() => &prompt[..at],
        _ => prompt,
    };
    let (title, folder) = (wide_zero(title), wide_zero(folder));
    // SAFETY: the texts end with zeros.
    unsafe {
        let dialog: IFileDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        if title.len() > 1 {
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        }
        if folder.len() > 1 {
            let item =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(folder.as_ptr()), None);
            if let Ok(item) = item {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(Some(HWND(owner.handle()))).ok()?;
        let path = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let text = from_wide(&from_pointer(path.0));
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        Some(text)
    }
}

/// What a dialog for a file shows.
#[derive(Clone, Copy, Debug)]
pub struct FileQuestion<'a> {
    /// The title.
    pub prompt: &'a str,
    /// The file that is selected first.
    pub file: &'a str,
    /// The folder that is shown first.
    pub folder: &'a str,
    /// The kinds of files, as `Text files (*.txt)|*.txt|All files (*.*)|*.*`.
    pub filter: &'a str,
    /// The extension for names without one.
    pub extension: &'a str,
    /// Whether the file is written and need not exist.
    pub saves: bool,
}

impl FileQuestion<'_> {
    /// Asks. Returns the file, or `None` if the user cancels, or the error of the dialog.
    pub fn ask(&self, owner: Window) -> Result<Option<String>, u32> {
        let found = self.show(owner, false)?;
        Ok(found.map(|file| from_wide(&file)))
    }

    /// Asks for any number of files. Returns none if the user cancels.
    pub fn ask_many(&self, owner: Window) -> Result<Vec<String>, u32> {
        let Some(found) = self.show(owner, true)? else {
            return Ok(Vec::new());
        };
        // The folder comes first, unless there is only one file.
        let mut names = found
            .split(|unit| *unit == 0)
            .take_while(|name| !name.is_empty())
            .map(String::from_utf16_lossy);
        let first = names.next().unwrap_or_default();
        let files: Vec<String> = names.collect();
        Ok(match files.is_empty() {
            true => vec![first],
            false => files
                .iter()
                .map(|file| {
                    let path = std::path::Path::new(&first).join(file);
                    path.to_string_lossy().into_owned()
                })
                .collect(),
        })
    }

    fn show(&self, owner: Window, takes_many: bool) -> Result<Option<Vec<u16>>, u32> {
        let _disabled = Disabled::new(owner);
        let prompt = wide_zero(self.prompt);
        let folder = wide_zero(self.folder);
        let extension = wide_zero(self.extension);
        let mut filter = wide_zero(self.filter);
        filter.push(0);
        for unit in &mut filter {
            if *unit == u16::from(b'|') {
                *unit = 0;
            }
        }
        let mut file = vec![0_u16; 8192];
        for (place, unit) in file[..8191].iter_mut().zip(wide(self.file)) {
            *place = unit;
        }
        let flags = match self.saves {
            true => OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST,
            false => OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST,
        };
        let flags = match takes_many {
            true => flags | OFN_ALLOWMULTISELECT | OFN_EXPLORER,
            false => flags,
        };
        let mut question = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner.handle(),
            lpstrFilter: filter.as_ptr(),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrInitialDir: folder.as_ptr(),
            lpstrTitle: prompt.as_ptr(),
            Flags: flags | OFN_NOCHANGEDIR,
            lpstrDefExt: match self.extension.is_empty() {
                true => null(),
                false => extension.as_ptr(),
            },
            ..Default::default()
        };
        let current = std::env::current_dir();
        let mut show = || {
            // SAFETY: the texts live until the function returns, and end with zeros.
            unsafe {
                let shown = match self.saves {
                    true => GetSaveFileNameW(&raw mut question),
                    false => GetOpenFileNameW(&raw mut question),
                };
                match shown {
                    0 => Err(CommDlgExtendedError()),
                    _ => Ok(()),
                }
            }
        };
        let mut result = show();
        // Windows does not show the dialog for a name that is not valid.
        if result == Err(FNERR_INVALIDFILENAME) && !self.file.is_empty() {
            // SAFETY: the text is as long as said, and nothing else uses it now.
            unsafe { std::ptr::write_bytes(file.as_mut_ptr(), 0, file.len()) };
            result = show();
        }
        if let Ok(current) = current {
            let _ = std::env::set_current_dir(current);
        }
        match result {
            Ok(()) => Ok(Some(file)),
            Err(0) => Ok(None),
            Err(code) => Err(code),
        }
    }
}
