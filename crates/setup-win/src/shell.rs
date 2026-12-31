// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Folders, shortcuts and fonts of the shell.

use std::ptr::null_mut;

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::{
            PKEY_AppUserModel_ExcludeFromShowInNewInstall, PKEY_AppUserModel_ID,
            PKEY_AppUserModel_PreventPinning, PKEY_AppUserModel_StartPinOption,
            PKEY_AppUserModel_ToastActivatorCLSID,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, IPersistFile, StructuredStorage::PROPVARIANT,
            },
            Ole::{LoadTypeLib, RegisterTypeLib, UnRegisterTypeLib},
        },
        UI::{
            Shell::{
                IShellItem, IShellLinkW, IStartMenuPinnedList, PropertiesSystem::IPropertyStore,
                SHCreateItemFromParsingName, ShellLink, StartMenuPin,
            },
            WindowsAndMessaging::SHOW_WINDOW_CMD,
        },
    },
    core::{GUID, HRESULT, Interface, PCWSTR},
};
use windows_sys::Win32::{
    Graphics::Gdi::{AddFontResourceW, RemoveFontResourceW},
    UI::{
        Shell::{
            KF_FLAG_CREATE, SHCNE_ASSOCCHANGED, SHCNE_CREATE, SHCNE_DELETE, SHCNE_MKDIR,
            SHCNE_RMDIR, SHCNE_UPDATEDIR, SHCNF_FLUSH, SHCNF_IDLIST, SHCNF_PATHW, SHChangeNotify,
            SHGetFolderPathW, SHGetKnownFolderPath,
        },
        WindowsAndMessaging::{HWND_BROADCAST, SendNotifyMessageW, WM_FONTCHANGE},
    },
};

use crate::{
    files,
    messages::Window,
    system,
    text::{from_pointer, from_wide, wide_zero},
};

/// Prepares this thread for objects of the shell. Has to come before the other functions here.
pub fn initialize() {
    // SAFETY: the function may be called more than once. It is never undone, as the program needs it to its end.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// The path of a folder by its old number. Creates it when it is not there.
pub fn folder(number: i32) -> Option<String> {
    const CREATE: i32 = 0x8000;
    let mut path = [0; 260];
    // SAFETY: there is room for the longest path that the function returns.
    let result = unsafe {
        SHGetFolderPathW(
            null_mut(),
            number | CREATE,
            null_mut(),
            0,
            path.as_mut_ptr(),
        )
    };
    (result == 0)
        .then(|| from_wide(&path))
        .filter(|path| !path.is_empty())
}

/// The path of a folder by its identifier. Creates it when it is not there.
pub fn known_folder(id: u128) -> Option<String> {
    let id = windows_sys::core::GUID::from_u128(id);
    let mut path = null_mut();
    // SAFETY: Windows allocates the text, which is freed here even when the function fails.
    unsafe {
        let result = SHGetKnownFolderPath(
            &raw const id,
            KF_FLAG_CREATE as u32,
            null_mut(),
            &raw mut path,
        );
        let text = String::from_utf16_lossy(&from_pointer(path));
        CoTaskMemFree(Some(path.cast()));
        (result == 0 && !text.is_empty()).then_some(text)
    }
}

/// What happened to a file or directory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    /// A file was created.
    Created,
    /// A file was deleted.
    Deleted,
    /// A directory was created.
    DirectoryCreated,
    /// A directory was deleted.
    DirectoryDeleted,
    /// Something in a directory changed.
    DirectoryUpdated,
}

/// Tells the shell about a change. With `flush`, waits until it knows about all of them.
pub fn notify(change: Change, path: &str, flush: bool) {
    let event = match change {
        Change::Created => SHCNE_CREATE,
        Change::Deleted => SHCNE_DELETE,
        Change::DirectoryCreated => SHCNE_MKDIR,
        Change::DirectoryDeleted => SHCNE_RMDIR,
        Change::DirectoryUpdated => SHCNE_UPDATEDIR,
    };
    let flags = SHCNF_PATHW | if flush { SHCNF_FLUSH } else { 0 };
    // SAFETY: the text ends with a zero.
    unsafe {
        SHChangeNotify(
            event as i32,
            flags,
            wide_zero(path).as_ptr().cast(),
            null_mut(),
        );
    }
}

/// Tells the shell that the programs for file types changed.
pub fn notify_associations() {
    // SAFETY: the event has no data.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            null_mut(),
            null_mut(),
        );
    }
}

/// Makes a font available until the next restart. Returns whether that worked.
pub fn add_font(file: &str) -> bool {
    // SAFETY: the text ends with a zero.
    let added = unsafe { AddFontResourceW(wide_zero(file).as_ptr()) } != 0;
    if added {
        notify_fonts();
    }
    added
}

/// Takes a font away from all programs. Returns whether that worked.
pub fn remove_font(file: &str) -> bool {
    // SAFETY: the text ends with a zero.
    unsafe { RemoveFontResourceW(wide_zero(file).as_ptr()) != 0 }
}

/// Tells all programs that fonts changed.
pub fn notify_fonts() {
    // SAFETY: the message carries no pointers.
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_FONTCHANGE, 0, 0) };
}

/// A shortcut to create.
#[derive(Clone, Copy, Debug, Default)]
pub struct Link<'a> {
    /// The file or program that it opens.
    pub target: &'a str,
    /// The command line.
    pub parameters: &'a str,
    /// The current directory of the program.
    pub directory: &'a str,
    /// The description.
    pub description: &'a str,
    /// The file with the icon, or an empty text for that of the target.
    pub icon: &'a str,
    /// Which icon of the file.
    pub icon_index: i32,
    /// How to show the window.
    pub show: i32,
    /// The keys that open it.
    pub hot_key: u16,
    /// The identifier that groups windows in the taskbar.
    pub app_id: &'a str,
    /// The class that handles notifications.
    pub toast_activator: Option<u128>,
    /// Whether it does not show as new, and is not pinned on installation.
    pub exclude_from_new: bool,
    /// Whether users cannot pin it.
    pub prevent_pinning: bool,
}

/// The function that failed, and its result.
#[derive(Clone, Debug)]
pub struct ComError {
    /// The function.
    pub function: String,
    /// Its result.
    pub result: i32,
}

fn failed(function: &str) -> impl FnOnce(windows::core::Error) -> ComError {
    let function = function.to_owned();
    move |error| ComError {
        function,
        result: error.code().0,
    }
}

impl Link<'_> {
    fn set_directory(&self, link: &IShellLinkW) {
        // Without a directory, the program would load libraries from wherever it is started.
        // SAFETY: the texts end with a zero.
        let set = |directory: &str| unsafe {
            let directory = wide_zero(directory);
            link.SetWorkingDirectory(PCWSTR(directory.as_ptr())).is_ok()
        };
        if !self.directory.is_empty() && set(self.directory) {
            return;
        }
        let mut path = [0; 1024];
        // SAFETY: the buffer is as long as said.
        if unsafe { link.GetPath(&mut path, null_mut(), 0) }.is_ok() {
            let path = files::full_path(&from_wide(&path)).unwrap_or_default();
            let directory = match path.rfind('\\') {
                Some(at) if path[..at].ends_with(':') => &path[..=at],
                Some(at) => &path[..at],
                None => "",
            };
            if set(directory) {
                return;
            }
        }
        set(&system::system_directory());
    }

    fn set_properties(&self, link: &IShellLinkW) -> Result<(), ComError> {
        let mut values: Vec<(&str, &PROPERTYKEY, PROPVARIANT)> = Vec::new();
        if self.prevent_pinning {
            values.push((
                "PKEY_AppUserModel_PreventPinning",
                &PKEY_AppUserModel_PreventPinning,
                true.into(),
            ));
        }
        if !self.app_id.is_empty() {
            values.push((
                "PKEY_AppUserModel_ID",
                &PKEY_AppUserModel_ID,
                self.app_id.into(),
            ));
        }
        let mut class = self.toast_activator.map(GUID::from_u128);
        if let Some(class) = &mut class {
            values.push((
                "PKEY_AppUserModel_ToastActivatorCLSID",
                &PKEY_AppUserModel_ToastActivatorCLSID,
                class_value(class),
            ));
        }
        if self.exclude_from_new {
            const DO_NOT_PIN_ON_INSTALL: u32 = 1;
            values.push((
                "PKEY_AppUserModel_ExcludeFromShowInNewInstall",
                &PKEY_AppUserModel_ExcludeFromShowInNewInstall,
                true.into(),
            ));
            values.push((
                "PKEY_AppUserModel_StartPinOption",
                &PKEY_AppUserModel_StartPinOption,
                DO_NOT_PIN_ON_INSTALL.into(),
            ));
        }
        if values.is_empty() {
            return Ok(());
        }
        let store: IPropertyStore = link.cast().map_err(failed("QueryInterface"))?;
        for (name, key, value) in &values {
            // SAFETY: the key and the value live until the function returns.
            unsafe { store.SetValue(*key, &raw const *value) }
                .map_err(failed(&format!("IPropertyStore::SetValue({name})")))?;
        }
        // The value of the class leads to memory of this function, which Windows must not free.
        for (_, _, value) in values {
            std::mem::forget(value);
        }
        // SAFETY: the object is alive.
        unsafe { store.Commit() }.map_err(failed("IPropertyStore::Commit"))
    }

    /// Creates the shortcut, and returns the path of its file, which Windows may have given another extension.
    pub fn create(&self, file: &str) -> Result<String, ComError> {
        // SAFETY: all texts end with a zero, and the objects are released with their values.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(failed("CoCreateInstance"))?;
            // As in the original, a value that Windows does not take is left out.
            let _ = link.SetPath(PCWSTR(wide_zero(self.target).as_ptr()));
            let _ = link.SetArguments(PCWSTR(wide_zero(self.parameters).as_ptr()));
            self.set_directory(&link);
            if !self.icon.is_empty() {
                let _ =
                    link.SetIconLocation(PCWSTR(wide_zero(self.icon).as_ptr()), self.icon_index);
            }
            let _ = link.SetShowCmd(SHOW_WINDOW_CMD(self.show));
            if !self.description.is_empty() {
                let _ = link.SetDescription(PCWSTR(wide_zero(self.description).as_ptr()));
            }
            if self.hot_key != 0 {
                let _ = link.SetHotkey(self.hot_key);
            }
            self.set_properties(&link)?;
            let persist: IPersistFile = link.cast().map_err(failed("QueryInterface"))?;
            persist
                .Save(PCWSTR(wide_zero(file).as_ptr()), true)
                .map_err(failed("IPersistFile::Save"))?;
            if let Ok(name) = persist.GetCurFile() {
                let path = String::from_utf16_lossy(&from_pointer(name.0));
                CoTaskMemFree(Some(name.0.cast()));
                if !path.is_empty() {
                    return Ok(path);
                }
            }
            Ok(file.to_owned())
        }
    }
}

/// A value that leads to a class identifier.
fn class_value(class: &mut GUID) -> PROPVARIANT {
    use windows::Win32::System::{
        Com::StructuredStorage::{PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
        Variant::VT_CLSID,
    };
    PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_CLSID,
                Anonymous: PROPVARIANT_0_0_0 {
                    puuid: &raw mut *class,
                },
                ..Default::default()
            }),
        },
    }
}

/// Registers a type library.
pub fn register_type_library(file: &str) -> Result<(), ComError> {
    let file = wide_zero(file);
    // SAFETY: the text ends with a zero, and the library is released with its value.
    unsafe {
        let library = LoadTypeLib(PCWSTR(file.as_ptr())).map_err(failed("LoadTypeLib"))?;
        RegisterTypeLib(&library, PCWSTR(file.as_ptr()), None).map_err(failed("RegisterTypeLib"))
    }
}

/// Unregisters a type library.
pub fn unregister_type_library(file: &str) -> Result<(), ComError> {
    let file = wide_zero(file);
    // SAFETY: the text ends with a zero, and the attributes are used only until they are given back.
    unsafe {
        let library = LoadTypeLib(PCWSTR(file.as_ptr())).map_err(failed("LoadTypeLib"))?;
        let attributes = library
            .GetLibAttr()
            .map_err(failed("ITypeLib::GetLibAttr"))?;
        let found = *attributes;
        library.ReleaseTLibAttr(attributes);
        UnRegisterTypeLib(
            &raw const found.guid,
            found.wMajorVerNum,
            found.wMinorVerNum,
            found.lcid,
            found.syskind,
        )
        .map_err(failed("UnRegisterTypeLib"))
    }
}

/// Unpins a shortcut from the start menu and the taskbar.
pub fn unpin(file: &str) {
    // SAFETY: the text ends with a zero, and the objects are released with their values.
    unsafe {
        let item: windows::core::Result<IShellItem> =
            SHCreateItemFromParsingName(PCWSTR(wide_zero(file).as_ptr()), None);
        let list: windows::core::Result<IStartMenuPinnedList> =
            CoCreateInstance(&StartMenuPin, None, CLSCTX_INPROC_SERVER);
        if let (Ok(item), Ok(list)) = (item, list) {
            // A shortcut that was not pinned is as good as unpinned.
            let _: Result<(), _> = list.RemoveFromList(&item).map_err(|_| HRESULT(0));
        }
    }
}

/// The name that the shell shows for a file or directory.
pub fn display_name(path: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW};
    let path = wide_zero(path);
    let mut info = SHFILEINFOW::default();
    // SAFETY: the path ends with a zero, and the structure is as large as said.
    let found = unsafe {
        SHGetFileInfoW(
            path.as_ptr(),
            0,
            &raw mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        )
    };
    let name = info.szDisplayName;
    (found != 0)
        .then(|| from_wide(&name))
        .filter(|name| !name.is_empty())
}

/// Asks for a directory in a window of Windows. `directory` is selected at first.
pub fn browse_for_folder(owner: Window, text: &str, directory: &str) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::{
            Shell::{
                BFFM_INITIALIZED, BFFM_SETSELECTIONW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
                BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW,
            },
            WindowsAndMessaging::SendMessageW,
        },
    };
    unsafe extern "system" fn select(
        window: HWND,
        message: u32,
        _: LPARAM,
        directory: LPARAM,
    ) -> i32 {
        const IS_PATH: usize = 1;
        if message == BFFM_INITIALIZED && directory != 0 {
            // SAFETY: the text outlives the window.
            unsafe { SendMessageW(window, BFFM_SETSELECTIONW, IS_PATH, directory) };
        }
        0
    }
    let (text, first) = (wide_zero(text), wide_zero(directory));
    let mut name = [0; 260];
    let mut path = [0; 260];
    // SAFETY: the texts end with a zero and outlive the call. The buffers are as long as Windows wants. The list is
    // freed once.
    unsafe {
        let info = BROWSEINFOW {
            hwndOwner: owner.handle(),
            pszDisplayName: name.as_mut_ptr(),
            lpszTitle: text.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            lpfn: Some(select),
            lParam: match directory {
                "" => 0,
                _ => first.as_ptr() as LPARAM,
            },
            ..BROWSEINFOW::default()
        };
        let list = SHBrowseForFolderW(&raw const info);
        if list.is_null() {
            return None;
        }
        let is_path = SHGetPathFromIDListW(list, path.as_mut_ptr()) != 0;
        CoTaskMemFree(Some(list.cast()));
        is_path.then(|| from_wide(&path))
    }
}
