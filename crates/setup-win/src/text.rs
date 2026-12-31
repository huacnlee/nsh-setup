// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Texts as Windows takes them.

use std::{ffi::OsStr, os::windows::ffi::OsStrExt, slice};

/// Encodes a text without a zero at its end.
pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().collect()
}

/// Encodes a text with a zero at its end. A zero inside of it ends it, as for any text of Windows.
pub fn wide_zero(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref()
        .encode_wide()
        .take_while(|&unit| unit != 0)
        .chain([0])
        .collect()
}

/// Decodes a text up to the first zero, or whole when there is none.
pub fn from_wide(text: &[u16]) -> String {
    let length = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..length])
}

/// Copies a text that Windows owns.
///
/// # Safety
///
/// The pointer is null or leads to a text that ends with a zero.
pub(crate) unsafe fn from_pointer(text: *const u16) -> Vec<u16> {
    if text.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller says that the text ends with a zero.
    unsafe {
        let length = (0..).take_while(|&at| *text.add(at) != 0).count();
        slice::from_raw_parts(text, length).to_vec()
    }
}

/// Compares two texts in the order of the user's language.
#[cfg(windows)]
pub fn compare(a: &str, b: &str, is_case_sensitive: bool) -> std::cmp::Ordering {
    use windows_sys::Win32::Globalization::{
        CSTR_EQUAL, CompareStringW, LOCALE_USER_DEFAULT, NORM_IGNORECASE,
    };
    let (a, b) = (wide(a), wide(b));
    let flags = match is_case_sensitive {
        true => 0,
        false => NORM_IGNORECASE,
    };
    // SAFETY: the texts are as long as said.
    let result = unsafe {
        CompareStringW(
            LOCALE_USER_DEFAULT,
            flags,
            a.as_ptr(),
            a.len() as i32,
            b.as_ptr(),
            b.len() as i32,
        )
    };
    result.cmp(&CSTR_EQUAL)
}
