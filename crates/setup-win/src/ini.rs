// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! INI files.

use std::ptr::null;

use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileStringW, GetProfileStringW, WritePrivateProfileStringW, WriteProfileStringW,
};

use crate::text::wide_zero;

fn read(section: Option<&str>, key: Option<&str>, default: &str, file: &str) -> Vec<u16> {
    let section = section.map(wide_zero);
    let key = key.map(wide_zero);
    let (section, key) = (
        section.as_ref().map_or(null(), |text| text.as_ptr()),
        key.as_ref().map_or(null(), |text| text.as_ptr()),
    );
    let default = wide_zero(default);
    let path = wide_zero(file);
    let mut buffer = vec![0; 1024];
    loop {
        let size = buffer.len() as u32;
        // SAFETY: the texts end with a zero, and the buffer is as long as said.
        let length = unsafe {
            if file.is_empty() {
                GetProfileStringW(section, key, default.as_ptr(), buffer.as_mut_ptr(), size)
            } else {
                GetPrivateProfileStringW(
                    section,
                    key,
                    default.as_ptr(),
                    buffer.as_mut_ptr(),
                    size,
                    path.as_ptr(),
                )
            }
        } as usize;
        // One less than the size means that the value did not fit, or two less for a list.
        if length + 2 < buffer.len() || buffer.len() >= 1 << 20 {
            buffer.truncate(length);
            return buffer;
        }
        buffer.resize(buffer.len() * 4, 0);
    }
}

fn write(section: &str, key: Option<&str>, value: Option<&str>, file: &str) -> bool {
    let section = wide_zero(section);
    let key = key.map(wide_zero);
    let value = value.map(wide_zero);
    let path = wide_zero(file);
    let (key, value) = (
        key.as_ref().map_or(null(), |text| text.as_ptr()),
        value.as_ref().map_or(null(), |text| text.as_ptr()),
    );
    // SAFETY: the texts end with a zero.
    unsafe {
        if file.is_empty() {
            WriteProfileStringW(section.as_ptr(), key, value) != 0
        } else {
            WritePrivateProfileStringW(section.as_ptr(), key, value, path.as_ptr()) != 0
        }
    }
}

/// Reads a value. An empty file name means `win.ini`.
pub fn get(section: &str, key: &str, default: &str, file: &str) -> String {
    String::from_utf16_lossy(&read(Some(section), Some(key), default, file))
}

/// Whether there is a key.
pub fn key_exists(section: &str, key: &str, file: &str) -> bool {
    // One of two different defaults differs from the value, whatever it is.
    ["X1234567890", "Y1234567890"]
        .iter()
        .any(|default| get(section, key, default, file) != *default)
}

/// Whether a section has no keys.
pub fn section_is_empty(section: &str, file: &str) -> bool {
    keys(section, file).is_empty()
}

/// The names of the keys in a section.
pub fn keys(section: &str, file: &str) -> Vec<String> {
    read(Some(section), None, "", file)
        .split(|&unit| unit == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Sets a value. Returns whether that worked.
pub fn set(section: &str, key: &str, value: &str, file: &str) -> bool {
    write(section, Some(key), Some(value), file)
}

/// Deletes a key. Returns whether that worked.
pub fn delete_key(section: &str, key: &str, file: &str) -> bool {
    write(section, Some(key), None, file)
}

/// Deletes a section. Returns whether that worked.
pub fn delete_section(section: &str, file: &str) -> bool {
    write(section, None, None, file)
}

/// Writes what Windows still keeps in memory of a file.
pub fn flush(file: &str) {
    let path = wide_zero(file);
    // SAFETY: the text ends with a zero.
    unsafe { WritePrivateProfileStringW(null(), null(), null(), path.as_ptr()) };
}
