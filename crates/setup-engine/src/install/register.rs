// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Registering libraries, now or after a restart of Windows.

use std::{fs, os::windows::fs::OpenOptionsExt};

use setup_format::{model::HeaderOptions, program};
use setup_win::{
    files,
    registry::{Access, Key, Root, Type, View},
};

use super::{Installation, Registration};
use crate::{Error, Result, app::bits, path, uninstall_messages};

const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const LABELS: [&str; 3] = [
    "AbortRetryIgnoreRetry",
    "FileAbortRetryIgnoreIgnoreNotRecommended",
    "AbortRetryIgnoreCancel",
];

impl Installation<'_, '_> {
    /// Registers all files that ask for it.
    pub(super) fn register_files(&mut self) -> Result<()> {
        let registrations = std::mem::take(&mut self.registrations);
        if self.cx.needs_restart {
            self.cx.log(
                "Delaying registration of all files until the next logon since a restart is needed.",
            );
            if let Err(error) = self.register_on_restart(&registrations) {
                self.cx.show_error(&error);
            }
            return Ok(());
        }
        for registration in &registrations {
            self.register_file(registration)?;
        }
        Ok(())
    }

    fn register_file(&mut self, registration: &Registration) -> Result<()> {
        let Registration {
            path,
            is_64bit,
            is_type_library,
            no_error,
        } = registration;
        let (kind, message) = match is_type_library {
            true => ("type library", "ErrorRegisterTypeLib"),
            false => ("DLL/OCX", "ErrorRegisterServer"),
        };
        loop {
            self.cx
                .log(format!("Registering {} {kind}: {path}", bits(*is_64bit)));
            let result = match is_type_library {
                true => self.cx.register_type_library(false, *is_64bit, path),
                false => self.cx.register_server(false, *is_64bit, path),
            };
            let Err(error) = result else {
                self.cx.log("Registration successful.");
                return Ok(());
            };
            self.cx
                .log(format!("Registration failed:\r\n{}", error.sentence()));
            if *no_error {
                return Ok(());
            }
            let text = self.cx.messages.format(message, &[&error.sentence()]);
            if self.cx.ignore_file(path, &text, LABELS)? {
                return Ok(());
            }
        }
    }

    /// Creates a copy of this program that registers files.
    fn create_registrar(&self, directory: &str) -> Result<String> {
        let failed = |error: std::io::Error| self.cx.io_error("CreateFile", &error);
        let directory = path::add_backslash(directory);
        let file = setup_win::temp::unique_name(&directory, ".exe")
            .map_err(|code| self.cx.windows_error("CreateFile", code))?;
        let mut data = fs::read(&self.cx.self_exe).map_err(failed)?;
        let is_signed = HeaderOptions::SIGNED_UNINSTALLER;
        if !self.cx.setup.header.options.contains(is_signed) {
            let mode = program::Mode::RegisterServers.to_bytes();
            data[program::MODE_OFFSET..][..mode.len()].copy_from_slice(&mode);
        }
        let result = fs::File::options()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&file)
            .and_then(|mut out| std::io::Write::write_all(&mut out, &data));
        if let Err(error) = result {
            let _ = files::delete(&file);
            return Err(failed(error));
        }
        Ok(file)
    }

    fn register_on_restart(&mut self, registrations: &[Registration]) -> Result<()> {
        let is_admin = self.cx.system.is_admin;
        let temp = setup_win::temp::directory();
        let program = match is_admin {
            true => self
                .create_registrar(&self.cx.system.windows)
                .or_else(|_| self.create_registrar(&temp))?,
            false => self.create_registrar(&temp)?,
        };
        self.cx
            .log(format!("Registration executable created: {program}"));
        let result = self.write_registrations(&program, registrations);
        if result.is_err() {
            for extension in [".lst", ".msg", ".exe"] {
                let _ = files::delete(&path::change_extension(&program, extension));
            }
        }
        result
    }

    fn write_registrations(&self, program: &str, registrations: &[Registration]) -> Result<()> {
        let failed = |error: std::io::Error| -> Error { self.cx.io_error("WriteFile", &error) };
        let messages =
            uninstall_messages::encode(&self.cx.setup, self.cx.language).map_err(failed)?;
        fs::write(path::change_extension(program, ".msg"), messages).map_err(failed)?;
        let mut list = format!(
            "\u{feff}; This file was created by the installer for:\r\n;   {}\r\n;   Location: {}\r\n\r\n; List of files to be registered on the next reboot. DO NOT EDIT!\r\n\r\n",
            self.cx.app_ver_name, self.cx.original_exe
        );
        for registration in registrations {
            let kind = match (registration.is_64bit, registration.is_type_library) {
                (false, false) => 's',
                (false, true) => 't',
                (true, false) => 'S',
                (true, true) => 'T',
            };
            let quiet = if registration.no_error { 'q' } else { '.' };
            list.push_str(&format!("[{kind}{quiet}]{}\r\n", registration.path));
        }
        fs::write(path::change_extension(program, ".lst"), list).map_err(failed)?;
        let is_admin = self.cx.system.is_admin;
        let root = match is_admin {
            true => Root::LOCAL_MACHINE,
            false => Root::CURRENT_USER,
        };
        let error = |message, function, code| {
            self.cx
                .registry_error(message, function, root, RUN_ONCE, code)
        };
        let (key, _) = Key::create(View::Default, root, RUN_ONCE, Access::ReadWrite)
            .map_err(|code| error("ErrorRegCreateKey", "RegCreateKeyEx", code))?;
        let name = (1..)
            .map(|number| format!("InnoSetupRegFile.{number:010}"))
            .find(|name| !key.has(name))
            .unwrap_or_default();
        // The switch has to be the first parameter.
        let user = if is_admin { "" } else { "U" };
        let line = format!("\"{program}\" /REG{user} /REGSVRMODE");
        key.set_string(&name, Type::STRING, &line)
            .map_err(|code| error("ErrorRegWriteKey", "RegSetValueEx", code))
    }
}
