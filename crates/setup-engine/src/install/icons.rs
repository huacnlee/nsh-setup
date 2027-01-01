// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Shortcuts.

use std::fs;

use setup_format::model::{CloseOnExit, Icon, IconOptions};
use setup_win::{
    files, ini,
    registry::{Access, Key, Root},
    shell::{Change, Link},
};

use super::{Installation, dirs::MakeDir};
use crate::{
    Error, Result,
    files::notify_shell,
    path,
    uninstall_log::{FileFlags, Kind},
};

/// Whether a text starts with the name of a protocol.
fn is_url(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Deletes a shortcut to a directory that Windows shows as one.
fn delete_folder_shortcut(dir: &str) {
    const CLASS: &str = "{0AFACED1-E828-11D1-9187-B532F1E9575D}";
    let Some(found) = files::attributes(dir)
        .ok()
        .filter(|found| found.is_directory())
    else {
        return;
    };
    let file = path::combine(dir, "desktop.ini");
    if ini::get(".ShellClassInfo", "CLSID2", "", &file).eq_ignore_ascii_case(CLASS) {
        let _ = files::delete(&file);
        let _ = files::delete(&path::combine(dir, "target.lnk"));
        let _ = files::set_attributes(dir, found.writable());
        let _ = files::remove_dir(dir);
    }
}

/// Changes whether the window of an old DOS program closes with it.
fn set_close_on_exit(file: &str, closes: bool) {
    const OFFSET: usize = 0x63;
    const BIT: u8 = 0x10;
    if let Ok(mut data) = fs::read(file)
        && data.len() >= 0x171
        && (data[OFFSET] & BIT != 0) != closes
    {
        data[OFFSET] ^= BIT;
        let _ = fs::write(file, data);
    }
}

impl Installation<'_, '_> {
    /// Finds a program that is registered by its name.
    fn find_registered_app(&self, name: &str) -> Option<String> {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}");
        let view = self.cx.default_view();
        Key::open(view, Root::LOCAL_MACHINE, &key, Access::Read)
            .ok()?
            .string("")
    }

    fn create_icon(&mut self, entry: &Icon, target: &str) -> Result<()> {
        let texts = [
            &entry.comment,
            &entry.parameters,
            &entry.working_dir,
            &entry.icon_filename,
            &entry.app_user_model_id,
        ];
        let mut expanded = texts.map(|_| String::new());
        for (text, out) in texts.into_iter().zip(&mut expanded) {
            *out = self.cx.expand(text)?;
        }
        let [description, parameters, directory, mut icon, app_id] = expanded;
        if self.cx.system.is_64bit() {
            // Windows would write `%ProgramFiles%`, which is another directory to 64-bit programs.
            let programs = path::add_backslash(&self.cx.system.program_files_32);
            icon = icon.replace(&programs, r"%ProgramFiles(x86)%\");
        }
        let stays = entry.options.contains(IconOptions::UNINS_NEVER_UNINSTALL);
        let name = self.cx.expand(&entry.name)?;
        // Expanding removes spaces at the end, so the extension has to be there first.
        let [link_file, pif_file, url_file, dir] = [".lnk", ".pif", ".url", ""]
            .map(|extension| path::expand_or_empty(&format!("{name}{extension}")));
        let is_url = is_url(target);
        let file = if is_url { &url_file } else { &link_file };
        self.cx.log(format!("Dest filename: {file}"));
        self.cx.ui.change().set_filename(file);
        let how = MakeDir {
            stays,
            always_uninstall: !stays && entry.name.starts_with("{group}\\"),
            temporary: false,
            notify: true,
        };
        self.make_dir(path::dir(file), how)?;
        let _ = files::delete(&link_file);
        let _ = files::delete(&pif_file);
        if files::file_exists(&url_file) {
            ini::flush(&url_file);
        }
        let _ = files::delete(&url_file);
        delete_folder_shortcut(&dir);
        self.cx.log("Creating the icon.");
        let created = if is_url {
            let mut text = format!("[InternetShortcut]\r\nURL={target}\r\n");
            if !icon.is_empty() {
                text.push_str(&format!(
                    "IconFile={icon}\r\nIconIndex={}\r\n",
                    entry.icon_index
                ));
            }
            fs::write(&url_file, encode_text(&text)).map_err(|error| error.to_string())?;
            url_file.clone()
        } else {
            let link = Link {
                target,
                parameters: &parameters,
                directory: &directory,
                description: &description,
                icon: &icon,
                icon_index: entry.icon_index,
                show: entry.show_cmd,
                hot_key: entry.hot_key,
                app_id: &app_id,
                toast_activator: entry.app_user_model_toast_activator_clsid,
                exclude_from_new: entry
                    .options
                    .contains(IconOptions::EXCLUDE_FROM_SHOW_IN_NEW_INSTALL),
                prevent_pinning: entry.options.contains(IconOptions::PREVENT_PINNING),
            };
            let created = link
                .create(&link_file)
                .map_err(|error| self.cx.object_error(&error))?;
            if entry.close_on_exit != CloseOnExit::NoSetting
                && path::extension(&created).eq_ignore_ascii_case(".pif")
            {
                set_close_on_exit(&created, entry.close_on_exit == CloseOnExit::Yes);
            }
            created
        };
        self.cx.log("Successfully created the icon.");
        self.cx.created_icon = true;
        notify_shell(Change::Created, &created, false, None);
        notify_shell(Change::DirectoryUpdated, path::dir(&created), true, None);
        if !stays {
            // The user may change the kind of the shortcut later.
            let files = match is_url {
                true => vec![&created],
                false => vec![&link_file, &pif_file],
            };
            for file in files {
                let flags = FileFlags::CALL_CHANGE_NOTIFY.bits();
                self.log.add(Kind::DeleteFile, flags, &[file]);
            }
        }
        Ok(())
    }

    fn install_icon(&mut self, entry: &Icon) -> Result<()> {
        if !self.cx.should_process_icon(entry)? {
            return Ok(());
        }
        self.cx.before(&entry.conditions);
        self.cx.log("-- Icon entry --");
        let mut target = self.cx.expand(&entry.filename)?;
        if entry.options.contains(IconOptions::USE_APP_PATHS)
            && let Some(found) = self.find_registered_app(&target)
        {
            target = found;
        }
        let needs_target = entry
            .options
            .contains(IconOptions::CREATE_ONLY_IF_FILE_EXISTS);
        if needs_target && !files::file_exists(&self.cx.redirect(true, &target)?) {
            self.cx
                .log("Skipping due to \"createonlyiffileexists\" flag.");
        } else {
            self.create_icon(entry, &target)?;
        }
        self.cx.add_done(1000)?;
        self.cx.after(&entry.conditions);
        Ok(())
    }

    /// Creates the shortcuts of `[Icons]`. One that fails does not stop the installation.
    pub(super) fn create_icons(&mut self) -> Result<()> {
        let setup = self.cx.setup.clone();
        for entry in &setup.icons {
            match self.install_icon(entry) {
                Err(Error::Abort) => return Err(Error::Abort),
                Err(error) => self.cx.show_error(&error),
                Ok(()) => {}
            }
            self.cx.process_events()?;
            self.cx.ui.change().set_filename("");
        }
        Ok(())
    }
}

/// Encodes a text in the code page of the system, or in UTF-8 when that has not all of its characters.
fn encode_text(text: &str) -> Vec<u8> {
    let ansi = setup_win::system::wide_to_ansi(&setup_win::text::wide(text));
    if setup_win::system::from_ansi(&ansi) == text {
        return ansi;
    }
    [b"\xef\xbb\xbf", text.as_bytes()].concat()
}
