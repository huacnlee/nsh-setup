// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Work on files and their registration that installers and uninstallers share.

use setup_win::{
    Code,
    files::{self, Attributes},
    process::{self, Command, Wait},
    registry::{Access, Key, Root, Type, View},
    shell::{self, Change},
};

use crate::{
    Error, IS_64BIT, Result,
    app::{App, bits},
    path,
    redirect::Target,
};

const SHARED_DLLS: &str = r"Software\Microsoft\Windows\CurrentVersion\SharedDLLs";
pub(crate) const FONTS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts";
const NORMAL_WINDOW: i32 = 1;

/// Deletes files, or a directory with what is in it.
pub struct Tree<'a> {
    /// Whether the path is that of a directory, rather than a pattern of files.
    pub is_dir: bool,
    /// Whether to clear the read-only attribute first.
    pub strip_read_only: bool,
    /// Whether to delete files.
    pub delete_files: bool,
    /// Whether to delete directories in the directory.
    pub delete_subdirs: bool,
    /// Whether to stop at the first failure.
    pub break_on_error: bool,
    /// Deletes a file, or an empty directory when the second value is true. Returns whether that worked.
    pub remove: &'a mut dyn FnMut(&str, bool) -> bool,
}

/// Deletes a file or an empty directory.
pub fn remove(path: &str, is_dir: bool) -> bool {
    match is_dir {
        true => files::remove_dir(path).is_ok(),
        false => files::delete(path).is_ok(),
    }
}

impl Tree<'_> {
    /// Deletes `path`. Returns whether everything is gone.
    pub fn delete(&mut self, path: &str) -> bool {
        self.delete_in(path, self.is_dir)
    }

    fn delete_in(&mut self, path: &str, is_dir: bool) -> bool {
        let mut done = true;
        let is_plain = |path| {
            files::attributes(path)
                .is_ok_and(|found| found.is_directory() && !found.is_reparse_point())
        };
        if self.delete_files && (!is_dir || is_plain(path)) {
            let (base, pattern) = match is_dir {
                true => (
                    path::add_backslash(path),
                    format!("{}*", path::add_backslash(path)),
                ),
                false => (path::dir_with_slash(path).into(), path.to_owned()),
            };
            for found in files::find(&pattern) {
                if matches!(found.name.as_str(), "." | "..") {
                    continue;
                }
                let is_dir = found.attributes.is_directory();
                let file = format!("{base}{}", found.name);
                if self.strip_read_only
                    && found.attributes.is_read_only()
                    && (!is_dir || self.delete_subdirs)
                {
                    let _ = files::set_attributes(&file, found.attributes.writable());
                }
                done &= match is_dir {
                    false => (self.remove)(&file, false),
                    true => !self.delete_subdirs || self.delete_in(&file, true),
                };
                if self.break_on_error && !done {
                    break;
                }
            }
        }
        if is_dir && (done || !self.break_on_error) {
            done &= (self.remove)(path, true);
        }
        done
    }
}

/// Splits a list of mutexes at commas without a backslash before them.
fn mutexes(list: &str) -> impl Iterator<Item = String> {
    let mut names = vec![String::new()];
    let mut previous = '\0';
    for c in list.chars() {
        if c == ',' && previous != '\\' {
            names.push(String::new());
        } else if let Some(name) = names.last_mut() {
            name.push(c);
        }
        previous = c;
    }
    names
        .into_iter()
        .map(|name| iss::text::trim(&name).replace("\\,", ","))
        .filter(|name| !name.is_empty())
}

/// Whether one of the mutexes exists.
pub fn any_mutex_exists(list: &str) -> bool {
    mutexes(list).any(|name| process::mutex_exists(&name))
}

/// Creates mutexes.
pub fn create_mutexes(list: &str) {
    mutexes(list).for_each(|name| process::create_mutex(&name));
}

/// Tells the shell about a change, and remembers its directory.
pub fn notify_shell(change: Change, path: &str, flush: bool, dirs: Option<&mut Vec<String>>) {
    if let Some(path) = path::to_usable_normal(path) {
        shell::notify(change, &path, flush);
    }
    if let Some(dirs) = dirs
        && let Some(dir) = path::to_usable_normal(path::dir(path))
        && !dirs.contains(&dir)
    {
        dirs.push(dir);
    }
}

/// How often a shared file is used, in the way that it is stored.
fn read_count(key: &Key, name: &str) -> Option<(Type, i32)> {
    let (kind, data) = key.get(name).ok()?;
    let count = match kind {
        Type::STRING => iss::number::str_to_int(&key.string(name)?)?,
        Type::BINARY | Type::DWORD if (1..=4).contains(&data.len()) => {
            let mut bytes = [0; 4];
            bytes[..data.len()].copy_from_slice(&data);
            i32::from_le_bytes(bytes)
        }
        _ => return None,
    };
    Some((kind, count))
}

fn write_count(key: &Key, name: &str, kind: Type, count: i32) {
    // As in the original, a failure is of no consequence.
    let _ = match kind {
        Type::STRING => key.set_string(name, kind, &count.to_string()),
        _ => key.set(name, kind, &count.to_le_bytes()),
    };
}

impl App {
    /// The text of a problem with a registry key.
    pub fn registry_error(
        &self,
        message: &str,
        function: &str,
        root: Root,
        key: &str,
        code: Code,
    ) -> Error {
        let text = self.messages.format(message, &[&root.name(), key]);
        format!(
            "{text}\r\n\r\n{}",
            self.windows_error(function, code).text()
        )
        .into()
    }

    /// Deletes or replaces a file when Windows starts the next time.
    pub fn replace_on_restart(&self, from: &str, to: Option<&str>) -> Result<()> {
        let native = |path: &str| {
            self.system
                .redirection
                .apply(IS_64BIT, path, Target::Native)
        };
        let to = to.map(native).transpose()?;
        files::replace_on_restart(&native(from)?, to.as_deref())
            .map_err(|code| self.windows_error("MoveFileEx", code))
    }

    /// The path that is registered for a file which this process sees as `path`.
    pub fn registered_path(&self, as_64bit: bool, path: &str) -> Result<String> {
        self.system.redirection.for_registration(as_64bit, path)
    }

    /// Counts one more user of a shared file.
    pub fn increment_shared_count(
        &mut self,
        in_64bit: bool,
        path: &str,
        already_existed: bool,
    ) -> Result<()> {
        if in_64bit && !self.system.is_64bit() {
            return Err(
                self.internal_error("Cannot access 64-bit SharedDLLs key on 32-bit Windows")
            );
        }
        let path = self.registered_path(in_64bit, path)?;
        self.log(format!(
            "Incrementing shared file reference count ({} SharedDLLs key): {path}",
            bits(in_64bit)
        ));
        let root = Root::LOCAL_MACHINE;
        let (key, _) = Key::create(View::of(in_64bit), root, SHARED_DLLS, Access::ReadWrite)
            .map_err(|code| {
                self.registry_error("ErrorRegOpenKey", "RegCreateKeyEx", root, SHARED_DLLS, code)
            })?;
        let (kind, count) = read_count(&key, &path).unwrap_or((Type::DWORD, 0));
        let count = count.max(0);
        let first = i32::from(count == 0 && already_existed);
        write_count(&key, &path, kind, count + first + 1);
        Ok(())
    }

    /// Counts one user of a shared file less. Returns whether there are none left.
    pub fn decrement_shared_count(&mut self, in_64bit: bool, path: &str) -> Result<bool> {
        if in_64bit && !self.system.is_64bit() {
            return Err(
                self.internal_error("Cannot access 64-bit SharedDLLs key on 32-bit Windows")
            );
        }
        let path = self.registered_path(in_64bit, path)?;
        self.log(format!(
            "Decrementing shared file reference count ({} SharedDLLs key): {path}",
            bits(in_64bit)
        ));
        let root = Root::LOCAL_MACHINE;
        let key = match Key::open(View::of(in_64bit), root, SHARED_DLLS, Access::ReadWrite) {
            Ok(key) => key,
            Err(Code(2)) => return Ok(false),
            Err(code) => {
                return Err(self.registry_error(
                    "ErrorRegOpenKey",
                    "RegOpenKeyEx",
                    root,
                    SHARED_DLLS,
                    code,
                ));
            }
        };
        // What cannot be read is left alone.
        let Some((kind, count)) = read_count(&key, &path) else {
            return Ok(false);
        };
        if count <= 1 {
            self.log("Shared file reference count reached zero.");
            let _ = key.delete(&path);
            return Ok(true);
        }
        write_count(&key, &path, kind, count - 1);
        Ok(false)
    }

    /// Runs `regsvr32`, which registers or unregisters a library.
    pub fn register_server(&mut self, unregister: bool, is_64bit: bool, path: &str) -> Result<()> {
        if is_64bit && !self.system.is_64bit() {
            return Err(
                self.internal_error("Cannot register 64-bit DLLs on this version of Windows")
            );
        }
        let directory = match is_64bit || !self.system.is_64bit() {
            true => &self.system.system32,
            false => &self.system.sys_wow64,
        };
        let directory = directory.clone();
        let path = self.registered_path(is_64bit, path)?;
        let switch = if unregister { " /u" } else { "" };
        let line = format!("\"{directory}\\regsvr32.exe\"{switch} /s \"{path}\"");
        self.log(format!("Spawning {} RegSvr32: {line}", bits(is_64bit)));
        let command = Command {
            filename: ">",
            parameters: &line,
            directory: &directory,
            wait: Wait::UntilTerminated,
            show: NORMAL_WINDOW,
            hide_console: false,
            native_files: self.system.is_64bit(),
        };
        let code = command
            .run(None, &mut || setup_win::messages::process_messages())
            .map_err(|code| self.windows_error("CreateProcess", code))?;
        match code {
            0 => Ok(()),
            code => Err(self
                .messages
                .error("ErrorRegSvr32Failed", &[&format!("0x{code:X}")])),
        }
    }

    /// Registers or unregisters a type library.
    pub fn register_type_library(
        &mut self,
        unregister: bool,
        is_64bit: bool,
        path: &str,
    ) -> Result<()> {
        if is_64bit != IS_64BIT {
            let program = if unregister { "Uninstall" } else { "Setup" };
            let verb = if unregister { "unregister" } else { "register" };
            let text = format!(
                "Cannot {verb} {} type libraries on this version of {program}",
                bits(is_64bit)
            );
            return Err(match unregister {
                true => text.into(),
                false => self.internal_error(text),
            });
        }
        let path = self.registered_path(IS_64BIT, path)?;
        let result = match unregister {
            true => shell::unregister_type_library(&path),
            false => shell::register_type_library(&path),
        };
        result.map_err(|error| self.object_error(&error))
    }

    /// Makes an error of an object of Windows that failed.
    pub fn object_error(&self, error: &shell::ComError) -> Error {
        let description = Code(error.result as u32).describe();
        self.messages
            .object_failed(&error.function, error.result, &description)
    }

    /// Takes a font away from Windows.
    pub fn unregister_font(&mut self, name: &str, path: &str, per_user: bool) {
        let root = match per_user {
            true => Root::CURRENT_USER,
            false => Root::LOCAL_MACHINE,
        };
        if let Ok(key) = Key::open(View::Default, root, FONTS, Access::Write) {
            let _ = key.delete(name);
        }
        if shell::remove_font(&path::to_normal(path)) {
            shell::notify_fonts();
        }
    }

    /// Clears the read-only attribute, and logs it.
    pub(crate) fn strip_read_only(&mut self, path: &str, found: Attributes) {
        self.log(match files::set_attributes(path, found.writable()) {
            Ok(()) => "Stripped read-only attribute.",
            Err(_) => "Failed to strip read-only attribute.",
        });
    }

    /// The paths that a program gets. They are normal, as it may have problems with others.
    pub fn redirect_run(
        &self,
        is_64bit: bool,
        filename: &str,
        dir: &str,
    ) -> Result<(String, String)> {
        let target = match is_64bit {
            true => Target::Native,
            false => Target::Current,
        };
        let redirect = |path: &str| self.system.redirection.apply_normal(is_64bit, path, target);
        Ok((
            match path::is_rooted(filename) {
                true => redirect(filename)?,
                false => filename.to_owned(),
            },
            match dir {
                "" => String::new(),
                dir => redirect(dir)?,
            },
        ))
    }
}

/// Creates a directory and those above it.
pub fn force_directories(path: &str) -> setup_win::Result<()> {
    let path = path::remove_backslash_unless_root(path);
    if path::name(path).is_empty() || files::dir_exists(path) {
        return Ok(());
    }
    force_directories(path::dir(path))?;
    files::create_dir(path)
}
