// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The registry.

use std::ptr::{null, null_mut};

use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{
        HKEY, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY, REG_CREATED_NEW_KEY, REG_OPTION_NON_VOLATILE, RegCloseKey,
        RegCreateKeyExW, RegDeleteKeyExW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW,
        RegOpenKeyExW, RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
    },
};

use crate::{
    error::{Code, Result},
    text::{from_wide, wide_zero},
};

/// Which of the two registries of 64-bit Windows is meant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    /// That of this process.
    Default,
    /// That of 32-bit programs.
    Bit32,
    /// That of 64-bit programs.
    Bit64,
}

impl View {
    /// The view of programs of a kind.
    pub fn of(is_64bit: bool) -> Self {
        match is_64bit {
            true => Self::Bit64,
            false => Self::Bit32,
        }
    }

    /// Whether it is the registry of 64-bit programs.
    pub fn is_64bit(self) -> bool {
        match self {
            Self::Default => cfg!(target_pointer_width = "64"),
            Self::Bit32 => false,
            Self::Bit64 => true,
        }
    }

    fn access(self) -> u32 {
        match self {
            Self::Default => 0,
            Self::Bit32 => KEY_WOW64_32KEY,
            Self::Bit64 => KEY_WOW64_64KEY,
        }
    }
}

/// One of the keys that are always there, by its number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Root(pub u32);

impl Root {
    /// `HKEY_CLASSES_ROOT`.
    pub const CLASSES_ROOT: Self = Self(0x8000_0000);
    /// `HKEY_CURRENT_USER`.
    pub const CURRENT_USER: Self = Self(0x8000_0001);
    /// `HKEY_LOCAL_MACHINE`.
    pub const LOCAL_MACHINE: Self = Self(0x8000_0002);
    /// `HKEY_USERS`.
    pub const USERS: Self = Self(0x8000_0003);
    /// `HKEY_CURRENT_CONFIG`.
    pub const CURRENT_CONFIG: Self = Self(0x8000_0005);

    /// Whether the number is that of a root key.
    pub fn is_predefined(self) -> bool {
        self.0 >> 8 == 0x0080_0000
    }

    /// Its name.
    pub fn name(self) -> String {
        match self.0 {
            0x8000_0000 => "HKEY_CLASSES_ROOT".to_owned(),
            0x8000_0001 => "HKEY_CURRENT_USER".to_owned(),
            0x8000_0002 => "HKEY_LOCAL_MACHINE".to_owned(),
            0x8000_0003 => "HKEY_USERS".to_owned(),
            0x8000_0004 => "HKEY_PERFORMANCE_DATA".to_owned(),
            0x8000_0005 => "HKEY_CURRENT_CONFIG".to_owned(),
            0x8000_0006 => "HKEY_DYN_DATA".to_owned(),
            other => format!("[{other:x}]"),
        }
    }

    pub(crate) fn handle(self) -> HKEY {
        // The numbers of root keys are extended by their sign.
        self.0 as i32 as isize as HKEY
    }
}

/// The type of a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Type(pub u32);

impl Type {
    /// `REG_SZ`.
    pub const STRING: Self = Self(1);
    /// `REG_EXPAND_SZ`.
    pub const EXPAND_STRING: Self = Self(2);
    /// `REG_BINARY`.
    pub const BINARY: Self = Self(3);
    /// `REG_DWORD`.
    pub const DWORD: Self = Self(4);
    /// `REG_MULTI_SZ`.
    pub const MULTI_STRING: Self = Self(7);
    /// `REG_QWORD`.
    pub const QWORD: Self = Self(11);
}

/// What may be done with an open key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// Reading values.
    Read,
    /// Writing values.
    Write,
    /// Both.
    ReadWrite,
    /// Listing the subkeys.
    List,
}

impl Access {
    fn bits(self) -> u32 {
        match self {
            Self::Read => KEY_QUERY_VALUE,
            Self::Write => KEY_SET_VALUE,
            Self::ReadWrite => KEY_QUERY_VALUE | KEY_SET_VALUE,
            Self::List => KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS,
        }
    }
}

/// An open key.
pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn utf16_bytes(text: &[u16]) -> Vec<u8> {
    text.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

fn utf16_units(data: &[u8]) -> Vec<u16> {
    data.chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

impl Key {
    /// Opens a key that is there.
    pub fn open(view: View, root: Root, subkey: &str, access: Access) -> Result<Self> {
        let mut key = null_mut();
        // SAFETY: the text ends with a zero.
        Code::status(unsafe {
            RegOpenKeyExW(
                root.handle(),
                wide_zero(subkey).as_ptr(),
                0,
                access.bits() | view.access(),
                &raw mut key,
            )
        })?;
        Ok(Self(key))
    }

    /// Opens a key, and creates it when it is not there. Also returns whether it is new.
    pub fn create(view: View, root: Root, subkey: &str, access: Access) -> Result<(Self, bool)> {
        let mut key = null_mut();
        let mut disposition = 0;
        // SAFETY: the text ends with a zero.
        Code::status(unsafe {
            RegCreateKeyExW(
                root.handle(),
                wide_zero(subkey).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                access.bits() | view.access(),
                null(),
                &raw mut key,
                &raw mut disposition,
            )
        })?;
        Ok((Self(key), disposition == REG_CREATED_NEW_KEY))
    }

    /// The handle, for scripts that pass it on.
    pub fn as_raw(&self) -> isize {
        self.0 as isize
    }

    /// Uses a key by its handle, which stays open.
    pub fn with_raw<T>(handle: isize, action: impl FnOnce(&Self) -> T) -> T {
        action(&std::mem::ManuallyDrop::new(Self(handle as HKEY)))
    }

    /// Reads a value of any type.
    pub fn get(&self, name: &str) -> Result<(Type, Vec<u8>)> {
        let name = wide_zero(name);
        let mut size = 0;
        let mut kind = 0;
        // SAFETY: the text ends with a zero, and the buffer is as large as said.
        unsafe {
            Code::status(RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &raw mut kind,
                null_mut(),
                &raw mut size,
            ))?;
            loop {
                let mut data = vec![0; size as usize];
                match RegQueryValueExW(
                    self.0,
                    name.as_ptr(),
                    null(),
                    &raw mut kind,
                    data.as_mut_ptr(),
                    &raw mut size,
                ) {
                    ERROR_SUCCESS => {
                        data.truncate(size as usize);
                        return Ok((Type(kind), data));
                    }
                    // Another program made the value larger in the meantime.
                    windows_sys::Win32::Foundation::ERROR_MORE_DATA => {}
                    code => return Err(Code(code)),
                }
            }
        }
    }

    /// The type of a value.
    pub fn value_type(&self, name: &str) -> Option<Type> {
        self.get(name).ok().map(|(kind, _)| kind)
    }

    /// Whether there is a value.
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_ok()
    }

    /// Reads a text.
    pub fn string(&self, name: &str) -> Option<String> {
        match self.get(name).ok()? {
            (Type::STRING | Type::EXPAND_STRING, data) => Some(from_wide(&utf16_units(&data))),
            _ => None,
        }
    }

    /// Reads a text or a number.
    pub fn string_or_number(&self, name: &str) -> Option<String> {
        self.string(name)
            .or_else(|| self.dword(name).map(|number| number.to_string()))
    }

    /// Reads several texts, each with a zero after it.
    pub fn multi_string(&self, name: &str) -> Option<String> {
        let (Type::MULTI_STRING, data) = self.get(name).ok()? else {
            return None;
        };
        let mut units = utf16_units(&data);
        // One zero ends the list, unless it is empty.
        if units.last() == Some(&0) {
            units.pop();
        }
        if let Some(&last) = units.last()
            && last != 0
        {
            units.push(0);
        }
        Some(String::from_utf16_lossy(&units))
    }

    /// Reads a number.
    pub fn dword(&self, name: &str) -> Option<u32> {
        match self.get(name).ok()? {
            (Type::DWORD, data) => Some(u32::from_le_bytes(data.try_into().ok()?)),
            _ => None,
        }
    }

    /// Writes a value.
    pub fn set(&self, name: &str, kind: Type, data: &[u8]) -> Result<()> {
        // SAFETY: the text ends with a zero, and the data is as long as said.
        Code::status(unsafe {
            RegSetValueExW(
                self.0,
                wide_zero(name).as_ptr(),
                0,
                kind.0,
                data.as_ptr(),
                data.len() as u32,
            )
        })
    }

    /// Writes a text, or one of the types that are texts.
    pub fn set_string(&self, name: &str, kind: Type, text: &str) -> Result<()> {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        self.set(name, kind, &utf16_bytes(&units))
    }

    /// Writes a number.
    pub fn set_dword(&self, name: &str, number: u32) -> Result<()> {
        self.set(name, Type::DWORD, &number.to_le_bytes())
    }

    /// Deletes a value.
    pub fn delete(&self, name: &str) -> Result<()> {
        // SAFETY: the text ends with a zero.
        Code::status(unsafe { RegDeleteValueW(self.0, wide_zero(name).as_ptr()) })
    }

    /// The names of the subkeys.
    pub fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        loop {
            let mut name = [0; 256];
            let mut length = name.len() as u32;
            // SAFETY: the buffer is as long as said.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    names.len() as u32,
                    name.as_mut_ptr(),
                    &raw mut length,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                return names;
            }
            names.push(from_wide(&name));
        }
    }

    /// The names of the values.
    pub fn values(&self) -> Vec<String> {
        let mut names = Vec::new();
        loop {
            let mut name = vec![0; 16384];
            let mut length = name.len() as u32;
            // SAFETY: the buffer is as long as said.
            let status = unsafe {
                RegEnumValueW(
                    self.0,
                    names.len() as u32,
                    name.as_mut_ptr(),
                    &raw mut length,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                return names;
            }
            names.push(from_wide(&name));
        }
    }

    fn is_empty(&self) -> bool {
        let (mut subkeys, mut values) = (0, 0);
        // SAFETY: everything that is not asked for is null.
        let status = unsafe {
            RegQueryInfoKeyW(
                self.0,
                null_mut(),
                null_mut(),
                null(),
                &raw mut subkeys,
                null_mut(),
                null_mut(),
                &raw mut values,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        status == ERROR_SUCCESS && subkeys == 0 && values == 0
    }
}

/// Whether there is a key that can be read.
pub fn key_exists(view: View, root: Root, subkey: &str) -> bool {
    Key::open(view, root, subkey, Access::Read).is_ok()
}

fn delete_empty(view: View, root: Root, subkey: &str) -> Result<()> {
    let view = match view.is_64bit() {
        true => KEY_WOW64_64KEY,
        false => KEY_WOW64_32KEY,
    };
    // SAFETY: the text ends with a zero.
    Code::status(unsafe { RegDeleteKeyExW(root.handle(), wide_zero(subkey).as_ptr(), view, 0) })
}

/// Deletes a key and everything in it.
pub fn delete_tree(view: View, root: Root, subkey: &str) -> Result<()> {
    // An empty name would delete everything.
    if subkey.is_empty() {
        return Err(Code(
            windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER,
        ));
    }
    if let Ok(key) = Key::open(view, root, subkey, Access::List) {
        for name in key.subkeys() {
            // What cannot be deleted stops the key itself from being deleted, which reports it.
            let _ = delete_tree(view, root, &format!("{subkey}\\{name}"));
        }
    }
    delete_empty(view, root, subkey)
}

/// The error of [`delete_if_empty`] for a key that has something in it.
pub const NOT_EMPTY: Code = Code(windows_sys::Win32::Foundation::ERROR_DIR_NOT_EMPTY);

/// Deletes a key that has neither subkeys nor values.
pub fn delete_if_empty(view: View, root: Root, subkey: &str) -> Result<()> {
    let key = Key::open(view, root, subkey, Access::Read)?;
    if !key.is_empty() {
        return Err(NOT_EMPTY);
    }
    drop(key);
    delete_empty(view, root, subkey)
}
