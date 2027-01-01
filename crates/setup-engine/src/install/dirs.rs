// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Directories.

use setup_format::model::DirOptions;
use setup_win::{files, security, shell::Change};

use super::Installation;
use crate::{
    Result,
    app::App,
    files::notify_shell,
    path,
    uninstall_log::{DirFlags, Kind},
};

/// How to create a directory.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MakeDir {
    /// Leaves it to the user to delete it.
    pub(super) stays: bool,
    /// Has the uninstaller delete it even when it was there before.
    pub(super) always_uninstall: bool,
    /// Deletes it at the end of the installation.
    pub(super) temporary: bool,
    /// Tells the shell.
    pub(super) notify: bool,
}

impl App {
    /// Grants the permissions of an entry.
    pub(super) fn grant_on_dir(&mut self, path: &str, permissions: Option<u32>) {
        let Some(index) = permissions else {
            return;
        };
        self.log(format!("Setting permissions on directory: {path}"));
        let setup = self.setup.clone();
        if let Err(code) = security::grant_on_file(path, &setup.permissions[index as usize]) {
            self.log(format!(
                "Failed to set permissions on directory ({}).",
                code.0
            ));
        }
    }

    /// Turns the compression of the file system on or off.
    pub(super) fn set_compression(&mut self, path: &str, is_dir: bool, compress: bool) {
        let verb = if compress { "Setting" } else { "Unsetting" };
        let kind = if is_dir { "directory" } else { "file" };
        self.log(format!("{verb} NTFS compression on {kind}: {path}"));
        if let Err(code) = files::set_compression(path, compress) {
            self.log(format!(
                "Failed to set NTFS compression state ({}).",
                code.0
            ));
        }
    }
}

impl Installation<'_, '_> {
    /// Creates a directory and those above it, for the uninstaller to delete.
    pub(super) fn make_dir(&mut self, dir: &str, how: MakeDir) -> Result<()> {
        self.make_dir_in(dir, how, 0)
    }

    fn make_dir_in(&mut self, dir: &str, how: MakeDir, depth: u32) -> Result<()> {
        let dir = path::expand_or_empty(dir);
        let dir = path::remove_backslash_unless_root(&dir);
        if path::name(dir).is_empty() {
            return Ok(());
        }
        if files::dir_exists(dir) {
            if !how.always_uninstall {
                return Ok(());
            }
        } else {
            if depth >= 50 {
                return Err(self.cx.internal_error(
                    "MakeDir: Path requires more than 50 directory components to be created",
                ));
            }
            let above = MakeDir {
                always_uninstall: false,
                ..how
            };
            self.make_dir_in(path::dir(dir), above, depth + 1)?;
            self.cx.log(format!("Creating directory: {dir}"));
            files::create_dir(dir).map_err(|code| {
                let shown = path::to_normal(dir);
                let text = self.cx.messages.format("ErrorCreatingDir", &[&shown]);
                self.cx.last_error(&text, code)
            })?;
            if how.notify {
                notify_shell(Change::DirectoryCreated, dir, false, None);
                notify_shell(Change::DirectoryUpdated, path::dir(dir), true, None);
            }
        }
        if how.temporary {
            self.cx.delete_dirs.push(dir.to_owned());
        } else if !how.stays {
            let mut flags = DirFlags::IS_DIR | DirFlags::own_bitness();
            flags.set(DirFlags::CALL_CHANGE_NOTIFY, how.notify);
            self.log.add(Kind::DeleteDirOrFiles, flags.bits(), &[dir]);
        }
        Ok(())
    }

    /// Creates the directory of the app and those of `[Dirs]`.
    pub(super) fn create_dirs(&mut self) -> Result<()> {
        let app = self.cx.choice.dir.clone();
        if !app.is_empty() {
            let app = self.cx.redirect_default(&app)?;
            self.make_dir(&app, MakeDir::default())?;
        }
        let setup = self.cx.setup.clone();
        for entry in &setup.dirs {
            if !self.cx.should_process(&entry.conditions)? {
                continue;
            }
            self.cx.before(&entry.conditions);
            let path = self.cx.expand(&entry.name)?;
            let path = self.cx.redirect_default(&path)?;
            let path = path::remove_backslash_unless_root(&path);
            let options = entry.options;
            let how = MakeDir {
                stays: options.contains(DirOptions::UNINS_NEVER_UNINSTALL),
                always_uninstall: options.contains(DirOptions::UNINS_ALWAYS_UNINSTALL),
                temporary: options.contains(DirOptions::DELETE_AFTER_INSTALL),
                notify: false,
            };
            self.make_dir(path, how)?;
            files::add_attributes(path, entry.attribs);
            self.cx.grant_on_dir(path, entry.permissions);
            let compress = options.contains(DirOptions::SET_NTFS_COMPRESSION);
            if compress || options.contains(DirOptions::UNSET_NTFS_COMPRESSION) {
                self.cx.set_compression(path, true, compress);
            }
            self.cx.after(&entry.conditions);
        }
        Ok(())
    }
}
