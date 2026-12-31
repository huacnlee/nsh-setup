// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The computer that the program runs on.

use setup_win::{
    registry::{Access, Key, Root, View},
    system::{self, Machine, Version},
};

use crate::{Result, path, redirect::Redirection};

/// What Windows says about itself. The directories have no backslashes at their ends.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "each field is what its name says")]
pub struct System {
    pub machine: Machine,
    pub version: Version,
    pub is_admin: bool,
    pub windows: String,
    pub system32: String,
    pub sys_wow64: String,
    pub sys_native: String,
    pub drive: String,
    pub program_files_32: String,
    pub common_files_32: String,
    pub program_files_64: String,
    pub common_files_64: String,
    pub user_name: String,
    pub user_organization: String,
    pub redirection: Redirection,
}

impl System {
    /// Asks Windows.
    pub fn detect() -> Result<Self> {
        let windows = system::windows_directory();
        let system32 = system::system_directory();
        let sys_wow64 = system::wow64_directory();
        let sys_native = path::combine(&windows, "Sysnative");
        let setup_path = |view: View, name: &str| {
            let key = r"Software\Microsoft\Windows\CurrentVersion";
            Key::open(view, Root::LOCAL_MACHINE, key, Access::Read)
                .ok()?
                .string(name)
                .filter(|path| !path.is_empty())
        };
        let drive = std::env::var("SystemDrive")
            .ok()
            .filter(|drive| !drive.is_empty())
            .or_else(|| Some(path::drive(&windows).to_owned()).filter(|drive| !drive.is_empty()))
            .unwrap_or_else(|| "C:".to_owned());
        let program_files_32 = setup_path(View::Bit32, "ProgramFilesDir")
            .unwrap_or_else(|| format!(r"{drive}\Program Files"));
        let common_files_32 = setup_path(View::Bit32, "CommonFilesDir")
            .unwrap_or_else(|| path::combine(&program_files_32, "Common Files"));
        let program_files_64 = setup_path(View::Bit64, "ProgramFilesDir")
            .ok_or("Failed to get path of 64-bit Program Files directory")?;
        let common_files_64 = setup_path(View::Bit64, "CommonFilesDir")
            .ok_or("Failed to get path of 64-bit Common Files directory")?;
        let owner = Key::open(
            View::Bit64,
            Root::LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            Access::Read,
        )
        .ok();
        let owner = |name: &str| {
            owner
                .as_ref()
                .and_then(|key| key.string(name))
                .unwrap_or_default()
        };
        Ok(Self {
            machine: Machine::detect(),
            version: Version::detect(),
            is_admin: system::is_admin(),
            redirection: Redirection::new(&system32, &sys_wow64, &sys_native)?,
            user_name: owner("RegisteredOwner"),
            user_organization: owner("RegisteredOrganization"),
            windows,
            system32,
            sys_wow64,
            sys_native,
            drive,
            program_files_32,
            common_files_32,
            program_files_64,
            common_files_64,
        })
    }
}
