// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What Windows and the uninstaller know about the installed app.

use std::{fs, os::windows::fs::OpenOptionsExt};

use setup_format::model::{HeaderOptions, UninstallLogMode};
use setup_win::{
    Code,
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files,
    registry::{self, Access, Key, Root, Type, View, key_exists},
    system::Time,
};

use super::{Installation, UninstallerFile, dirs::MakeDir};
use crate::{
    Error, IS_64BIT, Result, VERSION,
    app::{bits, yes_no},
    path,
    ui::Question,
    uninstall_log::Kind,
    uninstall_messages,
};

/// The part of the name of an uninstall key that stands for the app.
pub fn key_base_name(app_id: &str) -> String {
    // Old versions of Windows ignored long names.
    if app_id.encode_utf16().count() > 57 && app_id.bytes().all(|byte| byte <= 126) {
        let checksum = crc32fast::hash(app_id.as_bytes());
        return format!("{}~{checksum:08X}", &app_id[..48]);
    }
    app_id.to_owned()
}

/// The name of the uninstall key of an app.
pub fn key_name(app_id: &str) -> String {
    format!(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{}_is1",
        key_base_name(app_id)
    )
}

/// The first two numbers of a version.
fn major_minor(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    let major = parts.next()?.trim_start().parse().ok()?;
    let minor = match parts.next() {
        Some(minor) => minor.trim_start().parse().ok()?,
        None => 0,
    };
    Some((major, minor))
}

fn mode_name(root: Root) -> &'static str {
    match root {
        Root::LOCAL_MACHINE => "administrative",
        _ => "non administrative",
    }
}

/// The new uninstall key.
struct UninstallKey<'a> {
    key: Key,
    fails: &'a dyn Fn(Code) -> Error,
}

impl UninstallKey<'_> {
    fn text(&self, name: &str, text: &str) -> Result<()> {
        self.key
            .set_string(name, Type::STRING, text)
            .map_err(self.fails)
    }

    fn number(&self, name: &str, number: u32) -> Result<()> {
        self.key.set_dword(name, number).map_err(self.fails)
    }
}

impl Installation<'_, '_> {
    /// Finds names for the uninstaller and its log, or the log of an earlier installation.
    pub(super) fn find_uninstall_files(&mut self) -> Result<()> {
        let setup = self.cx.setup.clone();
        let directory = self.cx.expand(&setup.header.uninstall_files_dir)?;
        let directory = self.cx.redirect(IS_64BIT, &directory)?;
        // The path goes into the registry and into shortcuts.
        let directory = path::to_normal(&directory);
        self.cx
            .log(format!("Directory for uninstall files: {directory}"));
        self.make_dir(&directory, MakeDir::default())?;
        let base = path::add_backslash(&directory);
        let mut exists = [false; 1000];
        for found in files::find(&format!("{base}unins???.*")) {
            let name = found.name.as_bytes();
            if name.len() >= 9
                && name[..5].eq_ignore_ascii_case(b"unins")
                && name[8] == b'.'
                && let Ok(number) = found.name[5..8].parse::<usize>()
                && name[5..8].iter().all(u8::is_ascii_digit)
            {
                exists[number] = true;
            }
        }
        let name = |number: usize| format!("{base}unins{number:03}");
        let mode = setup.header.uninstall_log_mode;
        if mode != UninstallLogMode::New {
            for number in (0..1000).filter(|&number| exists[number]) {
                let data = format!("{}.dat", name(number));
                if files::file_exists(&data) && self.can_append(&data) {
                    self.appends = mode == UninstallLogMode::Append;
                    let verb = if self.appends {
                        "append to"
                    } else {
                        "overwrite"
                    };
                    self.cx
                        .log(format!("Will {verb} existing uninstall log: {data}"));
                    self.cx.uninstall_exe = format!("{}.exe", name(number));
                    self.data_file = Some(data);
                    return Ok(());
                }
            }
        }
        let Some(number) = exists.iter().position(|exists| !exists) else {
            return Err(self
                .cx
                .messages
                .error("ErrorTooManyFilesInDir", &[&directory]));
        };
        let data = format!("{}.dat", name(number));
        self.cx.uninstall_exe = format!("{}.exe", name(number));
        self.cx.log(format!("Creating new uninstall log: {data}"));
        // An empty file reserves the name.
        fs::File::options()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&data)
            .map_err(|error| self.cx.io_error("CreateFile", &error))?;
        self.created_data_file = true;
        self.data_file = Some(data);
        Ok(())
    }

    fn can_append(&mut self, data: &str) -> bool {
        const SHARE_READ: u32 = 1;
        fs::File::options()
            .read(true)
            .share_mode(SHARE_READ)
            .open(data)
            .ok()
            .and_then(|mut file| self.log.can_append_to(&mut file))
            .is_some()
    }

    /// Replaces the uninstaller of an earlier installation.
    pub(super) fn rename_uninstaller(&mut self) -> Result<()> {
        let Some(file) = self.new_uninstaller.clone() else {
            return Ok(());
        };
        self.cx.log("Renaming uninstaller.");
        let mut retries = 4;
        let exe = self.cx.uninstall_exe.clone();
        while let Err(code) = files::replace(&file, &exe) {
            if matches!(code, Code(5 | 32)) && retries > 0 {
                self.cx.log(format!(
                    "The existing file appears to be in use ({}). Retrying.",
                    code.0
                ));
                retries -= 1;
                setup_win::messages::sleep(1000);
                self.cx.process_events()?;
                continue;
            }
            let messages = self.cx.messages.clone();
            let failed = self.cx.windows_error("MoveFileEx", code).sentence();
            let operation = messages.get("ErrorReplacingExistingFile");
            let question = Question {
                instruction: messages.get("RetryCancelSelectAction"),
                text: &format!("{exe}\r\n\r\n{operation}\r\n{failed}"),
                caption: "",
                kind: BoxKind::Error,
                buttons: Buttons::RETRY_CANCEL,
                labels: &[
                    messages.get("RetryCancelRetry"),
                    messages.get("RetryCancelCancel"),
                ],
                verification: "",
                right_to_left: false,
                shield: Answer::FAILED,
            };
            if self.cx.ask(&question, Some(Answer::CANCEL)).0 != Answer::RETRY {
                return Err(Error::Abort);
            }
        }
        self.new_uninstaller = None;
        Ok(())
    }

    /// Writes the texts of a signed uninstaller next to it.
    pub(super) fn create_message_file(&mut self) -> Result<()> {
        if self.uninstaller == UninstallerFile::None || !self.has_message_file() {
            return Ok(());
        }
        let file = path::change_extension(&self.cx.uninstall_exe, ".msg");
        self.cx.log(format!("Writing uninstaller messages: {file}"));
        self.created_message_file = self.uninstaller == UninstallerFile::New;
        uninstall_messages::encode(&self.cx.setup, self.cx.language)
            .and_then(|data| fs::write(&file, data))
            .map_err(|error| self.cx.io_error("WriteFile", &error))
    }

    pub(super) fn save_log(&mut self) -> Result<()> {
        let Some(data) = &self.data_file else {
            return Ok(());
        };
        let updates_name = self
            .cx
            .setup
            .header
            .options
            .contains(HeaderOptions::UPDATE_UNINSTALL_LOG_APP_NAME);
        fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(!self.appends)
            .share_mode(0)
            .open(data)
            .and_then(|mut file| self.log.save(&mut file, self.appends, updates_name))
            .map_err(|error| {
                let reason = self.cx.io_error("WriteFile", &error);
                format!("{data}\r\n\r\n{}", reason.text()).into()
            })
    }

    /// Adds marks to the name of an app that is also installed in another mode.
    fn mark_display_name(&mut self, name: String, view: View, root: Root, key: &str) -> String {
        let is_admin = root == Root::LOCAL_MACHINE;
        let (other_view, other_root) = (
            View::of(!view.is_64bit()),
            match is_admin {
                true => Root::CURRENT_USER,
                false => Root::LOCAL_MACHINE,
            },
        );
        let mut other_mode = key_exists(view, other_root, key);
        // `HKCU` has no part of its own for 64-bit programs.
        let is_windows_64bit = self.cx.system.is_64bit();
        let shown = match is_admin || !is_windows_64bit {
            true => mode_name(other_root).to_owned(),
            false => format!("{} {}", mode_name(other_root), bits(view.is_64bit())),
        };
        self.cx.log(format!(
            "Detected previous {shown} install? {}",
            yes_no(other_mode)
        ));
        let other_bits = is_windows_64bit && key_exists(other_view, Root::LOCAL_MACHINE, key);
        if is_windows_64bit {
            self.cx.log(format!(
                "Detected previous administrative {} install? {}",
                bits(other_view.is_64bit()),
                yes_no(other_bits)
            ));
        }
        other_mode |= other_bits && !is_admin;
        if !other_mode && !other_bits {
            return name;
        }
        let messages = &self.cx.messages;
        let user = messages.get(match is_admin {
            true => "UninstallDisplayNameMarkAllUsers",
            false => "UninstallDisplayNameMarkCurrentUser",
        });
        let bitness = messages.get(match view.is_64bit() {
            true => "UninstallDisplayNameMark64Bit",
            false => "UninstallDisplayNameMark32Bit",
        });
        let marked = match (other_mode, other_bits) {
            (true, true) => messages.format("UninstallDisplayNameMarks", &[&name, user, bitness]),
            (true, false) => messages.format("UninstallDisplayNameMark", &[&name, user]),
            _ => messages.format("UninstallDisplayNameMark", &[&name, bitness]),
        };
        self.cx.log(format!(
            "Marked uninstall display name to avoid duplicate entries. New display name: {marked}"
        ));
        marked
    }

    /// Writes the key that the settings of Windows read. `size` is that of the installed files.
    pub(super) fn register_uninstall_info(&mut self, size: i64) -> Result<()> {
        let setup = self.cx.setup.clone();
        let header = &setup.header;
        let (view, root) = (self.cx.default_view(), self.cx.install_root());
        let subkey = key_name(&self.log.app_id);
        if key_exists(view, root, &subkey) {
            let mode = mode_name(root);
            let shown = match root {
                Root::LOCAL_MACHINE if self.cx.system.is_64bit() => {
                    format!("{mode} {}", bits(view.is_64bit()))
                }
                _ => mode.to_owned(),
            };
            self.cx.log(format!(
                "Deleting uninstall key left over from previous {shown} install."
            ));
            let _ = registry::delete_tree(view, root, &subkey);
        }
        self.cx.log(format!(
            "Creating new uninstall key: {}\\{subkey}",
            root.name()
        ));
        let messages = self.cx.messages.clone();
        let fails = |function: &str, message: &str, code: Code| -> Error {
            let text = messages.format(message, &[&root.name(), &subkey]);
            let reason = messages.function_failed(function, code.0, &code.describe());
            format!("{text}\r\n\r\n{}", reason.text()).into()
        };
        let (key, _) = Key::create(view, root, &subkey, Access::Write)
            .map_err(|code| fails("RegCreateKeyEx", "ErrorRegCreateKey", code))?;
        let key = UninstallKey {
            key,
            fails: &|code| fails("RegSetValueEx", "ErrorRegWriteKey", code),
        };
        self.cx.log("Writing uninstall key values.");
        self.write_choice(&key)?;
        let name = match header.uninstall_display_name.as_str() {
            "" => self.cx.app_ver_name.clone(),
            name => self.cx.expand(name)?,
        };
        let name = self.mark_display_name(name, view, root, &subkey);
        // Windows hides an app with a longer name.
        let name: Vec<u16> = name.encode_utf16().take(259).collect();
        key.text("DisplayName", &String::from_utf16_lossy(&name))?;
        let exe = self.cx.uninstall_exe.clone();
        let logs = match header.options.contains(HeaderOptions::UNINSTALL_LOGGING) {
            true => " /LOG",
            false => "",
        };
        let optional = |this: &mut Self, name: &str, text: &str| {
            let text = this.cx.expand(text)?;
            match text.is_empty() {
                true => Ok(()),
                false => key.text(name, &text),
            }
        };
        optional(self, "DisplayIcon", &header.uninstall_display_icon)?;
        key.text("UninstallString", &format!("\"{exe}\"{logs}"))?;
        key.text("QuietUninstallString", &format!("\"{exe}\" /SILENT{logs}"))?;
        for (name, text) in [
            ("DisplayVersion", &header.app_version),
            ("Publisher", &header.app_publisher),
            ("URLInfoAbout", &header.app_publisher_url),
            ("HelpTelephone", &header.app_support_phone),
            ("HelpLink", &header.app_support_url),
            ("URLUpdateInfo", &header.app_updates_url),
            ("Readme", &header.app_readme_file),
            ("Contact", &header.app_contact),
            ("Comments", &header.app_comments),
        ] {
            optional(self, name, text)?;
        }
        match self.cx.expand(&header.app_modify_path)?.as_str() {
            "" => key.number("NoModify", 1)?,
            path => key.text("ModifyPath", path)?,
        }
        key.number("NoRepair", 1)?;
        let now = Time::now();
        key.text(
            "InstallDate",
            &format!("{:04}{:02}{:02}", now.year, now.month, now.day),
        )?;
        let version = self.cx.expand(&header.app_version)?;
        if let Some((major, minor)) = major_minor(&version) {
            // The documentation of Windows has had both names.
            key.number("MajorVersion", major)?;
            key.number("MinorVersion", minor)?;
            key.number("VersionMajor", major)?;
            key.number("VersionMinor", minor)?;
        }
        let mut size = match header.uninstall_display_size {
            0 => size + header.extra_disk_space_required,
            size => size,
        };
        if header.uninstall_display_size == 0 {
            for component in &setup.components {
                if self
                    .cx
                    .is_selected(&component.name, "", &component.languages)?
                {
                    size += component.extra_disk_space_required;
                }
            }
        }
        key.number("EstimatedSize", (size / 1024) as u32)?;
        let handle = key.key.as_raw() as i32;
        if let Err(error) = self.cx.run_event("RegisterPreviousData", &[handle.into()]) {
            self.cx.log("RegisterPreviousData raised an exception.");
            self.cx.show_error(&error);
        }
        drop(key);
        self.add_registry_record(Kind::RegDeleteEntireKey, view, root, &[&subkey]);
        Ok(())
    }

    /// Writes what the user chose, for the next installation.
    fn write_choice(&mut self, key: &UninstallKey<'_>) -> Result<()> {
        let choice = &self.cx.choice;
        let options = self.cx.setup.header.options;
        key.text("Inno Setup: Setup Version", VERSION)?;
        let dir = match self.has_app_dir() {
            true => choice.dir.as_str(),
            false => "",
        };
        key.text("Inno Setup: App Path", dir)?;
        if !dir.is_empty() {
            key.text("InstallLocation", &path::add_backslash(dir))?;
        }
        key.text("Inno Setup: Icon Group", &choice.group)?;
        if choice.no_icons {
            key.number("Inno Setup: No Icons", 1)?;
        }
        key.text("Inno Setup: User", &setup_win::system::user_name())?;
        if let Some(setup_type) = &choice.setup_type {
            key.text("Inno Setup: Setup Type", setup_type)?;
            key.text(
                "Inno Setup: Selected Components",
                &choice.components.join(","),
            )?;
            key.text(
                "Inno Setup: Deselected Components",
                &choice.deselected_components.join(","),
            )?;
        }
        if !self.cx.setup.tasks.is_empty() {
            key.text("Inno Setup: Selected Tasks", &choice.tasks.join(","))?;
            key.text(
                "Inno Setup: Deselected Tasks",
                &choice.deselected_tasks.join(","),
            )?;
        }
        if options.contains(HeaderOptions::USER_INFO_PAGE) {
            key.text("Inno Setup: User Info: Name", &choice.user_name)?;
            key.text(
                "Inno Setup: User Info: Organization",
                &choice.user_organization,
            )?;
            key.text("Inno Setup: User Info: Serial", &choice.user_serial)?;
        }
        key.text("Inno Setup: Language", self.cx.language_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions() {
        assert_eq!(major_minor("1.5"), Some((1, 5)));
        assert_eq!(major_minor("2"), Some((2, 0)));
        assert_eq!(major_minor("3.4.5-beta"), Some((3, 4)));
        assert_eq!(major_minor("x.1"), None);
    }

    #[test]
    fn shortens_long_names() {
        assert_eq!(key_base_name("My App"), "My App");
        let long = "a".repeat(60);
        let short = key_base_name(&long);
        assert_eq!(short.len(), 57);
        assert!(short.starts_with(&"a".repeat(48)));
    }
}
