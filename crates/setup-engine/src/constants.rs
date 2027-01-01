// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Replacing constants, such as `{app}`, with their values.

use iss::{
    constants::renamed,
    text::{const_pos, const_split_once, decode_const_percent, skip_past_const},
};
use setup_win::{
    registry::{Access, Key, Root, View},
    shell,
};

use crate::{Error, Result, app::Cx, dotnet, messages, path};

/// The folders of the shell: the constants for the user and for all users, and the numbers of both.
const FOLDERS: [(&str, &str, i32, i32); 10] = [
    ("userdesktop", "commondesktop", 0x10, 0x19),
    ("userstartmenu", "commonstartmenu", 0x0b, 0x16),
    ("userprograms", "commonprograms", 0x02, 0x17),
    ("userstartup", "commonstartup", 0x07, 0x18),
    ("userappdata", "commonappdata", 0x1a, 0x23),
    ("userdocs", "commondocs", 0x05, 0x2e),
    ("usertemplates", "commontemplates", 0x15, 0x2d),
    ("userfavorites", "commonfavorites", 0x06, 0x1f),
    ("usersendto", "", 0x09, 0),
    ("localappdata", "", 0x1c, 0),
];
const FONTS: i32 = 0x14;
const USER_PROGRAM_FILES: u128 = 0x5cd7_aee2_2219_4a67_b85d_6c9c_e156_60cb;
const USER_COMMON_FILES: u128 = 0xbcbd_3057_ca5c_4622_b42d_bc56_db0a_e516;
const SAVED_GAMES: u128 = 0x4c5c_32ff_bb9d_43b0_b5b4_2d72_e54e_aaa4;

const NOT_IN_UNINSTALLERS: [&str; 6] = [
    "src",
    "srcexe",
    "userinfoname",
    "userinfoorg",
    "userinfoserial",
    "wizardhwnd",
];

/// Constants that only some texts have, with their values.
type Custom<'a> = &'a [(&'a str, &'a str)];

/// Splits `name|default`.
fn split_default(text: &str) -> (&str, &str) {
    const_split_once(text, '|').unwrap_or((text, ""))
}

impl Cx<'_> {
    /// Replaces the constants in a text.
    pub fn expand(&mut self, text: &str) -> Result<String> {
        self.expand_with(text, &[])
    }

    /// Replaces the constants in a text, among them some that only this text has.
    pub fn expand_with(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while let Some(found) = text[at..].find('{') {
            let start = at + found;
            out.push_str(&text[at..start]);
            if text[start + 1..].starts_with('{') {
                out.push('{');
                at = start + 2;
                continue;
            }
            at = skip_past_const(text, start)
                .ok_or_else(|| self.internal_error("Unclosed constant"))?;
            let value = self.constant(&text[start + 1..at - 1], custom)?;
            out.push_str(&value);
            if value.ends_with('\\') && text[at..].starts_with('\\') {
                at += 1;
            }
        }
        out.push_str(&text[at..]);
        Ok(out)
    }

    /// Replaces the constants in a text of the script that starts with `expand:`.
    pub fn expand_if_prefixed(&mut self, text: &str) -> Result<String> {
        let Some(text) = text.strip_prefix("expand:") else {
            return Ok(text.to_owned());
        };
        self.code_constants_disabled += 1;
        let result = self.expand(text);
        self.code_constants_disabled -= 1;
        result
    }

    /// Finds the text of a custom message.
    pub fn custom_message(&self, name: &str) -> Option<String> {
        self.setup
            .custom_messages
            .iter()
            .rfind(|message| {
                message.name.eq_ignore_ascii_case(name)
                    && message
                        .language
                        .is_none_or(|language| language as usize == self.language)
            })
            .map(|message| message.value.clone())
    }

    fn uninitialized(&self, name: &str) -> Error {
        self.internal_error(format!(
            "An attempt was made to expand the \"{name}\" constant before it was initialized"
        ))
    }

    /// The value of the constant `{app}`.
    pub fn app_dir(&self, name: &str) -> Result<String> {
        if !self.is_uninstaller {
            return match self.choice.dir.as_str() {
                "" => Err(self.uninitialized(name)),
                directory => Ok(directory.to_owned()),
            };
        }
        match self.installed.app.as_str() {
            "" => Err(self.internal_error(format!(
                "An attempt was made to expand the \"{name}\" constant but Setup didn't create the \"app\" dir"
            ))),
            directory => Ok(directory.to_owned()),
        }
    }

    fn installed_value(&self, name: &str, value: &str) -> Result<String> {
        match value {
            "" => Err(self.internal_error(format!(
                "Cannot expand \"{name}\" constant because it was not available at install time"
            ))),
            value => Ok(value.to_owned()),
        }
    }

    /// Returns the value of one constant.
    fn constant(&mut self, original: &str, custom: Custom<'_>) -> Result<String> {
        let mut name = renamed(original).unwrap_or(original).to_owned();
        if let Some(rest) = name.strip_prefix("auto") {
            let area = if self.is_admin_install_mode {
                "common"
            } else {
                "user"
            };
            let rest = match rest {
                "pf32" | "pf64" | "cf32" | "cf64" if !self.is_admin_install_mode => &rest[..2],
                rest => rest,
            };
            name = format!("{area}{rest}");
        }
        if self.is_uninstaller && NOT_IN_UNINSTALLERS.contains(&&*name) {
            return Err(self.internal_error(format!(
                "Cannot evaluate \"{name}\" constant during Uninstall"
            )));
        }
        let system = &self.system;
        Ok(match name.as_str() {
            "\\" => "\\".to_owned(),
            "app" => return self.app_dir(original),
            "win" => system.windows.clone(),
            "sys" => system.system32.clone(),
            "syswow64" | "sysnative" if !system.is_64bit() => system.system32.clone(),
            "syswow64" => system.sys_wow64.clone(),
            "sysnative" => system.sys_native.clone(),
            "src" => path::dir(&self.original_exe).to_owned(),
            "srcexe" => self.original_exe.clone(),
            "tmp" => self.temp_dir.clone(),
            "sd" => system.drive.clone(),
            "commonpf" if self.is_64bit_install_mode => system.program_files_64.clone(),
            "commoncf" if self.is_64bit_install_mode => system.common_files_64.clone(),
            "commonpf" | "commonpf32" => system.program_files_32.clone(),
            "commoncf" | "commoncf32" => system.common_files_32.clone(),
            "commonpf64" | "commoncf64" | "dotnet2064" | "dotnet4064" if !system.is_64bit() => {
                return Err(self.internal_error(format!(
                    "Cannot expand \"{original}\" constant on this version of Windows"
                )));
            }
            "commonpf64" => system.program_files_64.clone(),
            "commoncf64" => system.common_files_64.clone(),
            "userfonts" => {
                return self.expand(r"{localappdata}\Microsoft\Windows\Fonts");
            }
            "dao" => return self.expand(r"{commoncf}\Microsoft Shared\DAO"),
            "cmd" => path::combine(&system.system32, "cmd.exe"),
            "computername" => setup_win::system::computer_name(),
            "username" => setup_win::system::user_name(),
            "groupname" if self.is_uninstaller => {
                return self.installed_value(original, &self.installed.group_name);
            }
            "group" if self.is_uninstaller => {
                return self.installed_value(original, &self.installed.group);
            }
            "groupname" | "group" if self.choice.group.is_empty() => {
                return Err(self.uninitialized(original));
            }
            "groupname" => self.choice.group.clone(),
            "group" => {
                let personal = setup_format::model::HeaderOptions::ALWAYS_USE_PERSONAL_GROUP;
                let is_common =
                    self.is_admin_install_mode && !self.setup.header.options.contains(personal);
                let name = match is_common {
                    true => "commonprograms",
                    false => "userprograms",
                };
                let programs = self.shell_folder(name).unwrap_or_default();
                if programs.is_empty() {
                    return Err(
                        self.internal_error(format!("Failed to expand \"{original}\" constant"))
                    );
                }
                path::combine(&programs, &self.choice.group)
            }
            "sysuserinfoname" => system.user_name.clone(),
            "sysuserinfoorg" => system.user_organization.clone(),
            "userinfoname" => self.choice.user_name.clone(),
            "userinfoorg" => self.choice.user_organization.clone(),
            "userinfoserial" => self.choice.user_serial.clone(),
            "uninstallexe" => self.uninstall_exe.clone(),
            "language" => self.language_name().to_owned(),
            "wizardhwnd" => {
                let form = self.ui.get().wizard.as_ref().map(|form| form.form);
                form.map_or(0, |form| self.ui.change().window_of(form))
                    .to_string()
            }
            "log" => self.log_file.filename().to_owned(),
            "dotnet11" => dotnet::version_directory(View::Bit32, Some("1.1"), &self.messages)?,
            "dotnet20" | "dotnet2032" | "dotnet2064" | "dotnet40" | "dotnet4032" | "dotnet4064" => {
                let view = match name.get(8..) {
                    Some("32") => View::Bit32,
                    Some("64") => View::Bit64,
                    _ => self.default_view(),
                };
                let version = if name.starts_with("dotnet2") {
                    "2.0"
                } else {
                    "4.0"
                };
                dotnet::version_directory(view, Some(version), &self.messages)?
            }
            other => {
                if let Some(variable) = other.strip_prefix('%') {
                    return self.environment_constant(variable, custom);
                }
                if let Some((kind, parameter)) = other.split_once(':') {
                    let value = match kind {
                        "reg" => Some(self.registry_constant(parameter, custom)),
                        "ini" => Some(self.ini_constant(parameter, custom)),
                        "param" => Some(self.parameter_constant(parameter, custom)),
                        "code" => Some(self.code_constant(parameter, custom)),
                        "drive" => Some(self.drive_constant(parameter, custom)),
                        "cm" => Some(self.message_constant(parameter, custom)),
                        _ => None,
                    };
                    if let Some(value) = value {
                        return value;
                    }
                }
                if let Some(folder) = self.shell_folder(other) {
                    if folder.is_empty() {
                        return Err(self.internal_error(format!(
                            "Failed to expand shell folder constant \"{original}\""
                        )));
                    }
                    return Ok(folder);
                }
                let custom = custom.iter().find(|(name, _)| *name == other);
                return match custom {
                    Some((_, value)) => Ok((*value).to_owned()),
                    None => Err(self.internal_error(format!("Unknown constant \"{original}\""))),
                };
            }
        })
    }

    /// Returns a folder of the shell: `None` when there is none of the name, and an empty path when Windows has none.
    pub fn shell_folder(&mut self, name: &str) -> Option<String> {
        let (is_common, id, number) = match name {
            "commonfonts" => (true, "commonfonts", FONTS),
            "userpf" => (false, "userpf", 0),
            "usercf" => (false, "usercf", 0),
            "usersavedgames" => (false, "usersavedgames", 0),
            "" => return None,
            name => FOLDERS.iter().find_map(|&(user, common, id, common_id)| {
                (name == user)
                    .then_some((false, user, id))
                    .or((name == common).then_some((true, common, common_id)))
            })?,
        };
        if let Some(folder) = self.shell_folders.get(&(is_common, id)) {
            return Some(folder.clone());
        }
        // Wine does not know the folders for programs of a user.
        let folder = match id {
            "userpf" => shell::known_folder(USER_PROGRAM_FILES)
                .or_else(|| self.expand(r"{localappdata}\Programs").ok()),
            "usercf" => shell::known_folder(USER_COMMON_FILES)
                .or_else(|| self.expand(r"{localappdata}\Programs\Common").ok()),
            "usersavedgames" => shell::known_folder(SAVED_GAMES),
            _ => shell::folder(number).map(|folder| {
                let folder = path::expand_or_empty(&folder);
                path::remove_backslash_unless_root(&folder).to_owned()
            }),
        };
        if folder.is_none() {
            self.log(format!(
                "Warning: Windows has no path for the folder \"{id}\""
            ));
        }
        let folder = folder.unwrap_or_default();
        self.shell_folders.insert((is_common, id), folder.clone());
        Some(folder)
    }

    fn unparsed(&self, kind: &str) -> Error {
        self.internal_error(format!("Failed to parse \"{kind}\" constant"))
    }

    /// Replaces the `%xx` and then the constants in the parameters of a constant.
    fn decode<const N: usize>(
        &mut self,
        kind: &str,
        texts: [&str; N],
        custom: Custom<'_>,
    ) -> Result<[String; N]> {
        let mut out = std::array::from_fn(|_| String::new());
        for (text, out) in texts.into_iter().zip(&mut out) {
            *out = decode_const_percent(text).ok_or_else(|| self.unparsed(kind))?;
        }
        for text in &mut out {
            *text = self.expand_with(text, custom)?;
        }
        Ok(out)
    }

    fn environment_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let (name, default) = split_default(text);
        let (Some(name), Some(default)) =
            (decode_const_percent(name), decode_const_percent(default))
        else {
            return Ok(String::new());
        };
        let name = self.expand_with(&name, custom)?;
        match std::env::var_os(name) {
            Some(value) if !value.is_empty() => Ok(value.to_string_lossy().into_owned()),
            _ => self.expand_with(&default, custom),
        }
    }

    fn registry_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let unparsed = self.unparsed("reg");
        let Some((root, rest)) = const_split_once(text, '\\') else {
            return Err(unparsed);
        };
        let (root, view) = if let Some(root) = root.strip_suffix("32") {
            (root, View::Bit32)
        } else if let Some(root) = root.strip_suffix("64") {
            if !self.system.is_64bit() {
                return Err(self.internal_error(
                    "Cannot access a 64-bit key in a \"reg\" constant on this version of Windows",
                ));
            }
            (root, View::Bit64)
        } else {
            (root, self.default_view())
        };
        let root = match root.to_ascii_uppercase().as_str() {
            "HKA" => self.install_root(),
            "HKCR" => Root::CLASSES_ROOT,
            "HKCU" => Root::CURRENT_USER,
            "HKLM" => Root::LOCAL_MACHINE,
            "HKU" => Root::USERS,
            "HKCC" => Root::CURRENT_CONFIG,
            _ => return Err(unparsed),
        };
        let (value, default) = split_default(rest);
        let Some((subkey, value)) = const_split_once(value, ',') else {
            return Err(unparsed);
        };
        let [subkey, value, default] = self.decode("reg", [subkey, value, default], custom)?;
        Ok(Key::open(view, root, &subkey, Access::Read)
            .ok()
            .and_then(|key| key.string_or_number(&value))
            .unwrap_or(default))
    }

    fn ini_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let unparsed = self.unparsed("ini");
        let Some((file, rest)) = const_split_once(text, ',').filter(|(file, _)| !file.is_empty())
        else {
            return Err(unparsed);
        };
        let (rest, default) = split_default(rest);
        let Some((section, key)) = const_split_once(rest, ',') else {
            return Err(unparsed);
        };
        let [file, section, key, default] =
            self.decode("ini", [file, section, key, default], custom)?;
        Ok(setup_win::ini::get(&section, &key, &default, &file))
    }

    fn parameter_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let (name, default) = split_default(text);
        let [name, default] = self.decode("param", [name, default], custom)?;
        Ok(self.command_line_parameter(&name).unwrap_or(default))
    }

    /// The value of a parameter `/NAME=value` on the command line.
    pub fn command_line_parameter(&self, name: &str) -> Option<String> {
        let prefix = format!("/{name}=");
        let command_line = setup_win::system::command_line();
        let tail = String::from_utf16_lossy(crate::command_line::tail(&command_line));
        crate::command_line::split(&tail)
            .into_iter()
            .find_map(|parameter| {
                parameter
                    .get(..prefix.len())
                    .filter(|start| start.eq_ignore_ascii_case(&prefix))
                    .map(|_| parameter[prefix.len()..].to_owned())
            })
    }

    fn code_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        if self.code_constants_disabled > 0 {
            return Err(
                "Cannot evaluate \"code\" constant because of possible side effects".into(),
            );
        }
        let (function, default) = split_default(text);
        let function = decode_const_percent(function).ok_or_else(|| self.unparsed("code"))?;
        let [default] = self.decode("code", [default], custom)?;
        if self.vm.is_none() {
            return Err(self.internal_error("\"code\" constant with no CodeRunner"));
        }
        let result = self.run_function(&function, &[default.into()])?;
        Ok(result
            .and_then(|result| result.as_string())
            .unwrap_or_default())
    }

    fn drive_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let [text] = self.decode("drive", [text], custom)?;
        Ok(path::drive(&text).to_owned())
    }

    fn message_constant(&mut self, text: &str, custom: Custom<'_>) -> Result<String> {
        let (name, mut rest) = match const_pos(',', text) {
            Some(at) => (&text[..at], Some(&text[at + 1..])),
            None => (text, None),
        };
        let mut arguments = Vec::new();
        while let Some(text) = rest.filter(|_| arguments.len() < 9) {
            let (argument, next) = match const_split_once(text, ',') {
                Some((argument, next)) => (argument, Some(next)),
                None => (text, None),
            };
            let [argument] = self.decode("cm", [argument], custom)?;
            arguments.push(argument);
            rest = next;
        }
        let text = self.custom_message(name).ok_or_else(|| {
            self.internal_error(format!(
                "Unknown custom message name \"{name}\" in \"cm\" constant"
            ))
        })?;
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        Ok(messages::format(&text, &arguments))
    }
}
