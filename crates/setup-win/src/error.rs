// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Errors of Windows.

use std::{fmt, io, ptr::null};

use windows_sys::Win32::{
    Foundation::GetLastError,
    System::Diagnostics::Debug::{
        FORMAT_MESSAGE_ARGUMENT_ARRAY, FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS,
        FormatMessageW,
    },
};

/// The number of an error.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Code(pub u32);

/// The result of a function of Windows.
pub type Result<T> = std::result::Result<T, Code>;

impl Code {
    /// The error of the last function that this thread called.
    pub fn last() -> Self {
        // SAFETY: the function has no requirements.
        Self(unsafe { GetLastError() })
    }

    /// Turns the result of a function that returns 0 when it fails into a `Result`.
    pub(crate) fn check(result: i32) -> Result<()> {
        match result {
            0 => Err(Self::last()),
            _ => Ok(()),
        }
    }

    /// Turns the result of a function that returns the error into a `Result`.
    pub(crate) fn status(status: u32) -> Result<()> {
        match status {
            0 => Ok(()),
            code => Err(Self(code)),
        }
    }

    /// What Windows says about the error, without the period at the end.
    pub fn describe(self) -> String {
        let mut text = [0; 1024];
        let flags = FORMAT_MESSAGE_FROM_SYSTEM
            | FORMAT_MESSAGE_IGNORE_INSERTS
            | FORMAT_MESSAGE_ARGUMENT_ARRAY;
        // SAFETY: the buffer is as long as said.
        let length = unsafe {
            FormatMessageW(
                flags,
                null(),
                self.0,
                0,
                text.as_mut_ptr(),
                text.len() as u32,
                null(),
            )
        };
        String::from_utf16_lossy(&text[..length as usize])
            .trim_end_matches(|character| character <= ' ' || character == '.')
            .to_owned()
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe())
    }
}

impl std::error::Error for Code {}

impl From<io::Error> for Code {
    fn from(error: io::Error) -> Self {
        Self(error.raw_os_error().unwrap_or_default() as u32)
    }
}

impl From<Code> for io::Error {
    fn from(code: Code) -> Self {
        Self::from_raw_os_error(code.0 as i32)
    }
}
