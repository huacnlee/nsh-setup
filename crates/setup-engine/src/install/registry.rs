// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Values and keys in the registry.

use setup_format::model::{HKEY_AUTO, Registry, RegistryOptions, ValueType};
use setup_win::{
    Code,
    registry::{self, Access, Key, Root, Type, View},
    security,
};

use super::Installation;
use crate::{Error, Result, app::bits, uninstall_log::Kind};

/// Whether a key may be deleted. An empty name, for example from a function of the script, would delete a whole root.
fn is_deletable(subkey: &str) -> bool {
    subkey.chars().any(|c| c != '\\')
}

fn invalid_number(text: &str) -> Error {
    format!("'{text}' is not a valid integer value").into()
}

impl Installation<'_, '_> {
    /// Creates the values and keys of `[Registry]`.
    pub(super) fn create_registry_entries(&mut self) -> Result<()> {
        let setup = self.cx.setup.clone();
        for entry in &setup.registry {
            if self.cx.should_process(&entry.conditions)? {
                self.create_registry_entry(entry)?;
            }
        }
        self.cx.add_done(1000)
    }

    fn grant_on_key(&mut self, entry: &Registry, view: View, root: Root, subkey: &str) {
        let Some(index) = entry.permissions else {
            return;
        };
        self.cx.log(format!(
            "Setting permissions on key: {}\\{subkey}",
            root.name()
        ));
        let setup = self.cx.setup.clone();
        let permissions = &setup.permissions[index as usize];
        match security::grant_on_key(view, root, subkey, permissions) {
            Ok(()) => {}
            Err(Code(2)) => self
                .cx
                .log("Could not set permissions on the key because it currently does not exist."),
            Err(code) => self.cx.log(format!(
                "Failed to set permissions on the key ({}).",
                code.0
            )),
        }
    }

    fn create_registry_entry(&mut self, entry: &Registry) -> Result<()> {
        self.cx.before(&entry.conditions);
        self.cx.log("-- Registry entry --");
        let root = match entry.root {
            HKEY_AUTO => self.cx.install_root(),
            root => Root(root),
        };
        let subkey = self.cx.expand(&entry.subkey)?;
        self.cx.log(format!("Key: {}\\{subkey}", root.name()));
        let name = self.cx.expand(&entry.value_name)?;
        if !name.is_empty() {
            self.cx.log(format!("Value name: {name}"));
        }
        let is_64bit = self.cx.is_64bit(entry.bitness)?;
        let view = View::of(is_64bit);
        if view != self.cx.default_view() {
            self.cx
                .log(format!("Non-default bitness: {}", bits(is_64bit)));
        }
        while let Err(error) = self.set_registry_entry(entry, view, root, &subkey, &name) {
            if self.ignore(&error)? {
                break;
            }
            self.cx.log("Retrying.");
        }
        let options = entry.options;
        let deletable = is_deletable(&subkey);
        if options.contains(RegistryOptions::UNINS_DELETE_ENTIRE_KEY) && deletable {
            self.add_registry_record(Kind::RegDeleteEntireKey, view, root, &[&subkey]);
        }
        if options.contains(RegistryOptions::UNINS_DELETE_ENTIRE_KEY_IF_EMPTY) && deletable {
            self.add_registry_record(Kind::RegDeleteKeyIfEmpty, view, root, &[&subkey]);
        }
        // The uninstaller goes backwards, so the value is gone before the key is looked at.
        if options.contains(RegistryOptions::UNINS_DELETE_VALUE) {
            self.add_registry_record(Kind::RegDeleteValue, view, root, &[&subkey, &name]);
        }
        if options.contains(RegistryOptions::UNINS_CLEAR_VALUE) {
            self.add_registry_record(Kind::RegClearValue, view, root, &[&subkey, &name]);
        }
        self.cx.after(&entry.conditions);
        Ok(())
    }

    fn set_registry_entry(
        &mut self,
        entry: &Registry,
        view: View,
        root: Root,
        subkey: &str,
        name: &str,
    ) -> Result<()> {
        let options = entry.options;
        let has_value = entry.value_type != ValueType::None;
        if options.contains(RegistryOptions::DELETE_KEY) {
            if is_deletable(subkey) {
                self.cx.log("Deleting the key.");
                let _ = registry::delete_tree(view, root, subkey);
                if !has_value {
                    self.cx.log("Successfully deleted the key.");
                }
            } else {
                self.cx.log("Key to delete is not deletable.");
            }
            if !has_value {
                return Ok(());
            }
        }
        let deletes_value = options.contains(RegistryOptions::DELETE_VALUE);
        if deletes_value && !has_value {
            // A key that is not there is not created for this.
            match Key::open(view, root, subkey, Access::Write) {
                Ok(key) => {
                    self.cx.log("Deleting the value.");
                    let _ = key.delete(name);
                    self.cx.log("Successfully deleted the value.");
                }
                Err(_) => self.cx.log("Key of value to delete does not exist."),
            }
            return Ok(());
        }
        // The permissions may be needed for opening the key.
        self.grant_on_key(entry, view, root, subkey);
        let shows_errors = !options.contains(RegistryOptions::NO_ERROR);
        let key = if !options.contains(RegistryOptions::DONT_CREATE_KEY) {
            self.cx.log("Creating or opening the key.");
            match Key::create(view, root, subkey, Access::ReadWrite) {
                Ok((key, is_new)) => {
                    if is_new && entry.permissions.is_some() {
                        self.cx
                            .log("New key created, need to set permissions again.");
                        self.grant_on_key(entry, view, root, subkey);
                    }
                    key
                }
                Err(code) if shows_errors => {
                    let (message, function) = ("ErrorRegCreateKey", "RegCreateKeyEx");
                    return Err(self
                        .cx
                        .registry_error(message, function, root, subkey, code));
                }
                Err(_) => return Ok(()),
            }
        } else if has_value {
            self.cx.log("Opening the key.");
            match Key::open(view, root, subkey, Access::ReadWrite) {
                Ok(key) => key,
                Err(code) if shows_errors && code != Code(2) => {
                    let (message, function) = ("ErrorRegOpenKey", "RegOpenKeyEx");
                    return Err(self
                        .cx
                        .registry_error(message, function, root, subkey, code));
                }
                Err(_) => return Ok(()),
            }
        } else {
            self.cx.log(
                "Not creating the key or a value, skipping the key and only updating uninstall log.",
            );
            return Ok(());
        };
        if deletes_value {
            self.cx.log("Deleting the value.");
            let _ = key.delete(name);
        }
        let creates = has_value
            && !(options.contains(RegistryOptions::CREATE_VALUE_IF_DOESNT_EXIST) && key.has(name));
        if !creates {
            self.cx.log(match deletes_value {
                true => "Successfully deleted the value.",
                false => "Successfully created the key.",
            });
            return Ok(());
        }
        self.cx.log("Creating or setting the value.");
        if let Err(code) = self.set_registry_value(entry, &key, name)?
            && shows_errors
        {
            let (message, function) = ("ErrorRegWriteKey", "RegSetValueEx");
            return Err(self
                .cx
                .registry_error(message, function, root, subkey, code));
        }
        self.cx.log("Successfully created or set the value.");
        Ok(())
    }

    fn set_registry_value(
        &mut self,
        entry: &Registry,
        key: &Key,
        name: &str,
    ) -> Result<setup_win::Result<()>> {
        let data = &entry.value_data;
        let uses_old = data.contains("{olddata}");
        Ok(match entry.value_type {
            ValueType::None => Ok(()),
            ValueType::String | ValueType::ExpandString => {
                let old = uses_old.then(|| key.string(name)).flatten();
                let kind = match key.value_type(name) {
                    Some(kind @ (Type::STRING | Type::EXPAND_STRING))
                        if entry
                            .options
                            .contains(RegistryOptions::PRESERVE_STRING_TYPE) =>
                    {
                        kind
                    }
                    _ if entry.value_type == ValueType::String => Type::STRING,
                    _ => Type::EXPAND_STRING,
                };
                let old = old.unwrap_or_default();
                let value = self.cx.expand_with(data, &[("olddata", &old)])?;
                key.set_string(name, kind, &value)
            }
            ValueType::MultiString => {
                let old = uses_old.then(|| key.multi_string(name)).flatten();
                let old = old.unwrap_or_default();
                let mut value = self
                    .cx
                    .expand_with(data, &[("olddata", &old), ("break", "\0")])?;
                // One zero ends the last text, and another one the list.
                if !value.is_empty() && !value.ends_with('\0') {
                    value.push('\0');
                }
                key.set_string(name, Type::MULTI_STRING, &value)
            }
            ValueType::DWord => {
                let text = self.cx.expand(data)?;
                let number =
                    iss::number::str_to_dword(&text).ok_or_else(|| invalid_number(&text))?;
                key.set_dword(name, number)
            }
            ValueType::QWord => {
                let text = self.cx.expand(data)?;
                let number =
                    iss::number::str_to_qword(&text).ok_or_else(|| invalid_number(&text))?;
                key.set(name, Type::QWORD, &number.to_le_bytes())
            }
            ValueType::Binary => {
                let data: Vec<u8> = data.chars().map(|c| c as u8).collect();
                key.set(name, Type::BINARY, &data)
            }
        })
    }
}
