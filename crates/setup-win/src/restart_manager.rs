// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Closing programs that use the files of an installation, and starting them again.

use std::ptr::null;

use windows_sys::Win32::{
    Foundation::ERROR_MORE_DATA,
    System::RestartManager::{
        CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmForceShutdown, RmGetList,
        RmRegisterResources, RmRestart, RmShutdown, RmStartSession,
    },
};

use crate::{
    error::{Code, Result},
    text::{from_wide, wide_zero},
};

/// The error for programs that did not close.
pub const FAILED_TO_SHUT_DOWN: Code = Code(351);
/// The error for programs that did not start again.
pub const FAILED_TO_RESTART: Code = Code(352);

/// A session of the Restart Manager, which ends with this value.
pub struct Session(u32);

/// The programs that use the files.
#[derive(Clone, Debug, Default)]
pub struct Programs {
    /// Their names.
    pub names: Vec<String>,
    /// Why the computer would have to restart, as the flags of Windows, or 0.
    pub reboot_reasons: u32,
    /// Whether one of them is this program or a critical one, which cannot be closed.
    pub critical: bool,
}

impl Session {
    /// Starts a session.
    pub fn start() -> Result<Self> {
        let mut handle = 0;
        // Windows does not always end the key with a zero.
        let mut key = [0; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: there is room for the key.
        Code::status(unsafe { RmStartSession(&raw mut handle, 0, key.as_mut_ptr()) })?;
        Ok(Self(handle))
    }

    /// Adds files to look for.
    pub fn register(&self, files: &[String]) -> Result<()> {
        let files: Vec<Vec<u16>> = files.iter().map(wide_zero).collect();
        let pointers: Vec<*const u16> = files.iter().map(|file| file.as_ptr()).collect();
        // SAFETY: there are as many names as said, and each ends with a zero.
        Code::status(unsafe {
            RmRegisterResources(
                self.0,
                pointers.len() as u32,
                pointers.as_ptr(),
                0,
                null(),
                0,
                null(),
            )
        })
    }

    /// Finds the programs that use the files.
    pub fn programs(&self) -> Result<Programs> {
        let mut found: Vec<RM_PROCESS_INFO> = Vec::new();
        let mut reasons = 0;
        loop {
            let (mut needed, mut count) = (0, found.len() as u32);
            // SAFETY: there is room for as many programs as said.
            let status = unsafe {
                RmGetList(
                    self.0,
                    &raw mut needed,
                    &raw mut count,
                    found.as_mut_ptr(),
                    &raw mut reasons,
                )
            };
            match status {
                // Another program may have started in the meantime.
                ERROR_MORE_DATA => {
                    found.resize_with(needed as usize + 1, RM_PROCESS_INFO::default);
                }
                status => {
                    Code::status(status)?;
                    found.truncate(count as usize);
                    break;
                }
            }
        }
        const CRITICAL: i32 = 1000;
        Ok(Programs {
            names: found
                .iter()
                .map(|program| from_wide(&program.strAppName))
                .collect(),
            reboot_reasons: reasons as u32,
            critical: found
                .iter()
                .any(|program| program.ApplicationType == CRITICAL),
        })
    }

    /// Closes the programs. `force` also ends those that do not answer.
    pub fn shut_down(&self, force: bool) -> Result<()> {
        let flags = if force { RmForceShutdown as u32 } else { 0 };
        // SAFETY: the session is open.
        Code::status(unsafe { RmShutdown(self.0, flags, None) })
    }

    /// Starts the programs again.
    pub fn restart(&self) -> Result<()> {
        // SAFETY: the session is open.
        Code::status(unsafe { RmRestart(self.0, 0, None) })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the session ends once.
        unsafe { RmEndSession(self.0) };
    }
}
