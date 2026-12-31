// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Keys in INI files.

use setup_format::model::{Ini, IniOptions};
use setup_win::ini;

use super::{Installation, dirs::MakeDir};
use crate::{
    Result, path,
    uninstall_log::{INI_ONLY_IF_EMPTY, Kind},
};

impl Installation<'_, '_> {
    /// Creates the keys of `[INI]`.
    pub(super) fn create_ini_entries(&mut self) -> Result<()> {
        let setup = self.cx.setup.clone();
        for entry in &setup.ini {
            if self.cx.should_process(&entry.conditions)? {
                self.create_ini_entry(entry)?;
            }
        }
        self.cx.add_done(1000)
    }

    fn create_ini_entry(&mut self, entry: &Ini) -> Result<()> {
        self.cx.before(&entry.conditions);
        self.cx.log("-- INI entry --");
        let section = self.cx.expand(&entry.section)?;
        let key = self.cx.expand(&entry.key)?;
        let value = self.cx.expand(&entry.value)?;
        let filename = self.cx.expand(&entry.filename)?;
        let options = entry.options;
        let has_value = options.contains(IniOptions::HAS_VALUE);
        self.cx.log(format!("Dest filename: {filename}"));
        self.cx.log(format!("Section: {section}"));
        if !key.is_empty() {
            self.cx.log(format!("Entry: {key}"));
        }
        if has_value {
            self.cx.log(format!("Value: {value}"));
        }
        if !key.is_empty()
            && has_value
            && !(options.contains(IniOptions::CREATE_KEY_IF_DOESNT_EXIST)
                && ini::key_exists(&section, &key, &filename))
        {
            self.set_ini_value(&section, &key, &value, &filename)?;
        } else {
            self.cx
                .log("Skipping updating the .INI file, only updating uninstall log.");
        }
        let (kind, texts) = (Kind::IniDeleteSection, [&*filename, &*section]);
        if options.contains(IniOptions::UNINS_DELETE_ENTIRE_SECTION) {
            self.log.add(kind, 0, &texts);
        }
        if options.contains(IniOptions::UNINS_DELETE_SECTION_IF_EMPTY) {
            self.log.add(kind, INI_ONLY_IF_EMPTY, &texts);
        }
        // The uninstaller goes backwards, so the key is gone before the section is looked at.
        if options.contains(IniOptions::UNINS_DELETE_ENTRY) && !key.is_empty() {
            self.log
                .add(Kind::IniDeleteEntry, 0, &[&filename, &section, &key]);
        }
        self.cx.after(&entry.conditions);
        Ok(())
    }

    fn set_ini_value(&mut self, section: &str, key: &str, value: &str, file: &str) -> Result<()> {
        let dir = path::dir(file);
        while !dir.is_empty() {
            match self.make_dir(dir, MakeDir::default()) {
                Ok(()) => break,
                Err(error) if self.ignore(&error)? => return Ok(()),
                Err(_) => {}
            }
        }
        self.cx.log("Updating the .INI file.");
        loop {
            if ini::set(section, key, value, file) {
                self.cx.log("Successfully updated the .INI file.");
                return Ok(());
            }
            let error = self.cx.messages.error("ErrorIniEntry", &[file]);
            if self.ignore(&error)? {
                return Ok(());
            }
        }
    }
}
