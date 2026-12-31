// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The sections of entries other than `[Files]` and `[Languages]`.

use iss::{
    constants::Allowed,
    number::{str_to_dword, str_to_int, str_to_qword, str_to_size},
    params::{Param, Values},
    text::{extract_str, is_valid_ident, trim},
};
use setup_format::{
    issig::{self, PublicKey},
    model::{
        Bitness, CloseOnExit, Component, ComponentOptions, Delete, DeleteType, Dir, DirOptions,
        HKEY_AUTO, Icon, IconOptions, Ini, IniOptions, IsSigKey, Registry, RegistryOptions, Run,
        RunOptions, RunWait, SetupType, Task, TaskOptions, TypeKind, ValueType,
    },
};

use crate::{
    compiler::{CodeKind, Compiler, exclude_both, flags, same_text},
    error::{Result, abort, message},
    path,
};

/// The types that exist when a script has components and no `[Types]` section.
const DEFAULT_TYPES: [(&str, TypeKind); 3] = [
    ("full", TypeKind::DefaultFull),
    ("compact", TypeKind::DefaultCompact),
    ("custom", TypeKind::DefaultCustom),
];

pub(crate) const FILE_ACCESS: &[(&str, u32)] = &[
    ("full", 0x001f_01ff),
    ("modify", 0x0013_01bf),
    ("readexec", 0x0012_00a9),
];
const REGISTRY_ACCESS: &[(&str, u32)] = &[
    ("full", 0x000f_003f),
    ("modify", 0x0003_001f),
    ("read", 0x0002_0019),
];

const SW_HIDE: i32 = 0;
pub(crate) const SW_SHOW_NORMAL: i32 = 1;
const SW_SHOW_MAXIMIZED: i32 = 3;
const SW_SHOW_MIN_NO_ACTIVE: i32 = 7;

/// The parameters of a section, followed by those that most sections have.
macro_rules! with_common {
    ($($param:expr),* $(,)?) => {
        &[
            $($param,)*
            Param::new("Components"),
            Param::new("Tasks"),
            Param::new("Languages"),
            Param::new("Check"),
            Param::new("BeforeInstall"),
            Param::new("AfterInstall"),
            Param::new("MinVersion"),
            Param::new("OnlyBelowVersion"),
        ]
    };
}
pub(crate) use with_common;

/// The names that a script gives a signature key, which only the compiler uses.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyNames {
    pub name: String,
    pub groups: Vec<String>,
}

impl KeyNames {
    pub(crate) fn in_group(&self, name: &str) -> bool {
        self.groups.iter().any(|group| same_text(group, name))
    }
}

/// Reads an `Attribs` parameter.
pub(crate) fn attributes(values: &Values) -> Result<u32> {
    const ATTRIBUTES: [u32; 4] = [0x1, 0x2, 0x4, 0x2000];
    let found = flags(
        values,
        "Attribs",
        &["readonly", "hidden", "system", "notcontentindexed"],
    )?;
    Ok(found
        .into_iter()
        .fold(0, |all, flag| all | ATTRIBUTES[flag]))
}

/// Applies a `32bit` or `64bit` flag.
pub(crate) fn set_bitness(bitness: &mut Bitness, new: Bitness) -> Result<()> {
    exclude_both(
        *bitness != new && *bitness != Bitness::InstallDefault,
        "32bit",
        "64bit",
    )?;
    *bitness = new;
    Ok(())
}

impl Compiler<'_> {
    pub(crate) fn type_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = &[
            Param::new("Flags"),
            Param::new("Name").required().no_empty(),
            Param::new("Description").required().no_empty(),
            Param::new("Languages"),
            Param::new("Check"),
            Param::new("MinVersion"),
            Param::new("OnlyBelowVersion"),
        ];
        let values = Values::parse(line, PARAMS)?;
        let is_custom = !flags(&values, "Flags", &["iscustom"])?.is_empty();
        let entry = SetupType {
            name: values.get("Name").to_lowercase(),
            description: values.get("Description").to_owned(),
            languages: self.languages(values.get("Languages"))?,
            check: values.get("Check").to_owned(),
            versions: self.versions(&values)?,
            is_custom,
            kind: TypeKind::User,
        };
        if is_custom && self.setup.types.iter().any(|t| t.is_custom) {
            abort!(TYPES_CUSTOM_TYPE_ALREADY_DEFINED);
        }
        self.check_all_constants(&[&entry.description])?;
        self.check_code("Check", &entry.check, CodeKind::Check)?;
        self.setup.types.push(entry);
        Ok(())
    }

    /// Adds the default types when there are components and the script defines no types.
    pub(crate) fn add_default_types(&mut self) {
        if self.setup.components.is_empty() || !self.setup.types.is_empty() {
            return;
        }
        let versions = self.setup.header.versions;
        self.setup
            .types
            .extend(DEFAULT_TYPES.map(|(name, kind)| SetupType {
                name: name.to_owned(),
                versions,
                is_custom: kind == TypeKind::DefaultCustom,
                kind,
                ..SetupType::default()
            }));
    }

    pub(crate) fn component_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = &[
            Param::new("Flags"),
            Param::new("Name").required().no_empty(),
            Param::new("Description").required().no_empty(),
            Param::new("ExtraDiskSpaceRequired"),
            Param::new("Types"),
            Param::new("Languages"),
            Param::new("Check"),
            Param::new("MinVersion"),
            Param::new("OnlyBelowVersion"),
        ];
        const FLAGS: [&str; 6] = [
            "fixed",
            "restart",
            "disablenouninstallwarning",
            "exclusive",
            "dontinheritcheck",
            "checkablealone",
        ];
        let values = Values::parse(line, PARAMS)?;
        let mut entry = Component::default();
        for flag in flags(&values, "Flags", &FLAGS)? {
            entry.options |= match flag {
                0 => ComponentOptions::FIXED,
                1 => ComponentOptions::RESTART,
                2 => ComponentOptions::DISABLE_NO_UNINSTALL_WARNING,
                3 => ComponentOptions::EXCLUSIVE,
                4 => ComponentOptions::DONT_INHERIT_CHECK,
                _ => {
                    entry.used = true;
                    continue;
                }
            };
        }
        let previous = self
            .setup
            .components
            .last()
            .map(|component| component.level);
        (entry.name, entry.level) = tree_name(values.get("Name"), previous, || {
            message!(COMPONENTS_INVALID_LEVEL)
        })?;
        values.get("Description").clone_into(&mut entry.description);
        if let Some(size) = values.find("ExtraDiskSpaceRequired") {
            entry.extra_disk_space_required = match str_to_size(size) {
                Some(size) => size,
                None => abort!(PARAM_INVALID2, "ExtraDiskSpaceRequired"),
            };
        }
        entry.types = self.component_types(values.get("Types"))?;
        entry.languages = self.languages(values.get("Languages"))?;
        values.get("Check").clone_into(&mut entry.check);
        entry.versions = self.versions(&values)?;
        let options = entry.options;
        exclude_both(
            options.contains(ComponentOptions::DONT_INHERIT_CHECK | ComponentOptions::EXCLUSIVE),
            "dontinheritcheck",
            "exclusive",
        )?;
        self.check_all_constants(&[&entry.description])?;
        self.check_code("Check", &entry.check, CodeKind::Check)?;
        self.setup.components.push(entry);
        Ok(())
    }

    /// Reads the `Types` of a component, and returns their names separated by commas.
    fn component_types(&self, mut list: &str) -> Result<String> {
        let mut types = Vec::new();
        loop {
            let name = extract_str(&mut list, ' ');
            if name.is_empty() {
                return Ok(types.join(","));
            }
            let defined = &self.setup.types;
            let found = if defined.is_empty() {
                DEFAULT_TYPES
                    .iter()
                    .map(|(name, _)| *name)
                    .find(|default| same_text(default, name))
            } else {
                defined
                    .iter()
                    .map(|t| t.name.as_str())
                    .find(|defined| same_text(defined, name))
            };
            match found {
                Some(name) => types.push(name),
                None => abort!(PARAM_UNKNOWN_TYPE, "Types"),
            }
        }
    }

    pub(crate) fn task_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = &[
            Param::new("Flags"),
            Param::new("Name").required().no_empty().no_quotes(),
            Param::new("Description").required().no_empty(),
            Param::new("GroupDescription").no_empty(),
            Param::new("Components"),
            Param::new("Languages"),
            Param::new("Check"),
            Param::new("MinVersion"),
            Param::new("OnlyBelowVersion"),
        ];
        const FLAGS: [&str; 6] = [
            "exclusive",
            "unchecked",
            "restart",
            "checkedonce",
            "dontinheritcheck",
            "checkablealone",
        ];
        let values = Values::parse(line, PARAMS)?;
        let mut entry = Task::default();
        for flag in flags(&values, "Flags", &FLAGS)? {
            entry.options |= match flag {
                0 => TaskOptions::EXCLUSIVE,
                1 => TaskOptions::UNCHECKED,
                2 => TaskOptions::RESTART,
                3 => TaskOptions::CHECKED_ONCE,
                4 => TaskOptions::DONT_INHERIT_CHECK,
                _ => {
                    entry.used = true;
                    continue;
                }
            };
        }
        let previous = self.setup.tasks.last().map(|task| task.level);
        (entry.name, entry.level) = tree_name(values.get("Name"), previous, || {
            message!(TASKS_INVALID_LEVEL)
        })?;
        values.get("Description").clone_into(&mut entry.description);
        values
            .get("GroupDescription")
            .clone_into(&mut entry.group_description);
        entry.components = self.components(values.get("Components"))?;
        entry.languages = self.languages(values.get("Languages"))?;
        values.get("Check").clone_into(&mut entry.check);
        entry.versions = self.versions(&values)?;
        exclude_both(
            entry
                .options
                .contains(TaskOptions::DONT_INHERIT_CHECK | TaskOptions::EXCLUSIVE),
            "dontinheritcheck",
            "exclusive",
        )?;
        self.check_all_constants(&[&entry.description, &entry.group_description])?;
        self.check_code("Check", &entry.check, CodeKind::Check)?;
        self.setup.tasks.push(entry);
        Ok(())
    }

    pub(crate) fn dir_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = with_common![
            Param::new("Flags"),
            Param::new("Name").required().no_empty().no_quotes(),
            Param::new("Attribs"),
            Param::new("Permissions"),
        ];
        const FLAGS: [&str; 5] = [
            "uninsneveruninstall",
            "deleteafterinstall",
            "uninsalwaysuninstall",
            "setntfscompression",
            "unsetntfscompression",
        ];
        use DirOptions as O;
        let values = Values::parse(line, PARAMS)?;
        let options = flags(&values, "Flags", &FLAGS)?.into_iter().map(|flag| {
            [
                O::UNINS_NEVER_UNINSTALL,
                O::DELETE_AFTER_INSTALL,
                O::UNINS_ALWAYS_UNINSTALL,
                O::SET_NTFS_COMPRESSION,
                O::UNSET_NTFS_COMPRESSION,
            ][flag]
        });
        let entry = Dir {
            options: options.collect(),
            name: values.get("Name").to_owned(),
            attribs: attributes(&values)?,
            permissions: self.permissions(values.get("Permissions"), FILE_ACCESS)?,
            conditions: self.conditions(&values)?,
        };
        let has = |options| entry.options.contains(options);
        exclude_both(
            has(O::UNINS_NEVER_UNINSTALL | O::UNINS_ALWAYS_UNINSTALL),
            "uninsneveruninstall",
            "uninsalwaysuninstall",
        )?;
        exclude_both(
            has(O::SET_NTFS_COMPRESSION | O::UNSET_NTFS_COMPRESSION),
            "setntfscompression",
            "unsetntfscompression",
        )?;
        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[&entry.name])?;
        self.setup.dirs.push(entry);
        Ok(())
    }

    pub(crate) fn icon_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = with_common![
            Param::new("Flags"),
            Param::new("Name").required().no_empty().no_quotes(),
            Param::new("Filename").required().no_empty().no_quotes(),
            Param::new("Parameters"),
            Param::new("WorkingDir").no_quotes(),
            Param::new("HotKey"),
            Param::new("IconFilename").no_quotes(),
            Param::new("IconIndex"),
            Param::new("Comment"),
            Param::new("AppUserModelID"),
            Param::new("AppUserModelToastActivatorCLSID"),
        ];
        const FLAGS: [&str; 9] = [
            "uninsneveruninstall",
            "runminimized",
            "createonlyiffileexists",
            "useapppaths",
            "closeonexit",
            "dontcloseonexit",
            "runmaximized",
            "excludefromshowinnewinstall",
            "preventpinning",
        ];
        let values = Values::parse(line, PARAMS)?;
        let mut entry = Icon {
            show_cmd: SW_SHOW_NORMAL,
            ..Icon::default()
        };
        for flag in flags(&values, "Flags", &FLAGS)? {
            match flag {
                0 => entry.options |= IconOptions::UNINS_NEVER_UNINSTALL,
                1 => entry.show_cmd = SW_SHOW_MIN_NO_ACTIVE,
                2 => entry.options |= IconOptions::CREATE_ONLY_IF_FILE_EXISTS,
                3 => entry.options |= IconOptions::USE_APP_PATHS,
                4 => entry.close_on_exit = CloseOnExit::Yes,
                5 => entry.close_on_exit = CloseOnExit::No,
                6 => entry.show_cmd = SW_SHOW_MAXIMIZED,
                7 => entry.options |= IconOptions::EXCLUDE_FROM_SHOW_IN_NEW_INSTALL,
                _ => entry.options |= IconOptions::PREVENT_PINNING,
            }
        }
        let text = |name| values.get(name).to_owned();
        entry.name = text("Name");
        entry.filename = text("Filename");
        entry.parameters = text("Parameters");
        entry.working_dir = text("WorkingDir");
        if let Some(key) = values.find("HotKey") {
            entry.hot_key = match parse_hot_key(key) {
                Some(key) => key,
                None => abort!(PARAM_INVALID2, "HotKey"),
            };
        }
        entry.icon_filename = text("IconFilename");
        if let Some(index) = values.find("IconIndex") {
            entry.icon_index = match str_to_int(index) {
                Some(index) => index,
                None => abort!(ICONS_ICON_INDEX_INVALID),
            };
        }
        entry.comment = text("Comment");
        entry.app_user_model_id = text("AppUserModelID");
        let clsid = values.get("AppUserModelToastActivatorCLSID");
        if !clsid.is_empty() {
            let Some(guid) = parse_guid(clsid) else {
                return Err(format!("'{{{clsid}}}' is not a valid GUID value").into());
            };
            entry.app_user_model_toast_activator_clsid = Some(guid);
        }
        entry.conditions = self.conditions(&values)?;
        if !entry.name.contains('\\') {
            abort!(ICONS_NAME_PATH_NOT_SPECIFIED);
        }
        if entry.icon_index != 0 && entry.icon_filename.is_empty() {
            entry.icon_filename.clone_from(&entry.filename);
        }
        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[
            entry.name.strip_prefix("{group}\\").unwrap_or(&entry.name),
            &entry.filename,
            &entry.parameters,
            &entry.working_dir,
            &entry.icon_filename,
            &entry.comment,
            &entry.app_user_model_id,
        ])?;
        self.setup.icons.push(entry);
        Ok(())
    }

    pub(crate) fn ini_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = with_common![
            Param::new("Flags"),
            Param::new("Filename").required().no_quotes(),
            Param::new("Section").required().no_empty(),
            Param::new("Key").no_empty(),
            Param::new("String"),
        ];
        const FLAGS: [&str; 4] = [
            "uninsdeleteentry",
            "uninsdeletesection",
            "createkeyifdoesntexist",
            "uninsdeletesectionifempty",
        ];
        use IniOptions as O;
        let values = Values::parse(line, PARAMS)?;
        let options = flags(&values, "Flags", &FLAGS)?.into_iter().map(|flag| {
            [
                O::UNINS_DELETE_ENTRY,
                O::UNINS_DELETE_ENTIRE_SECTION,
                O::CREATE_KEY_IF_DOESNT_EXIST,
                O::UNINS_DELETE_SECTION_IF_EMPTY,
            ][flag]
        });
        let mut entry = Ini {
            options: options.collect(),
            filename: values.get("Filename").to_owned(),
            section: values.get("Section").to_owned(),
            key: values.get("Key").to_owned(),
            value: values.get("String").to_owned(),
            conditions: self.conditions(&values)?,
        };
        entry
            .options
            .set(O::HAS_VALUE, values.find("String").is_some());
        let has = |options| entry.options.contains(options);
        exclude_both(
            has(O::UNINS_DELETE_ENTRY | O::UNINS_DELETE_ENTIRE_SECTION),
            "uninsdeleteentry",
            "uninsdeletesection",
        )?;
        exclude_both(
            has(O::UNINS_DELETE_ENTIRE_SECTION | O::UNINS_DELETE_SECTION_IF_EMPTY),
            "uninsdeletesection",
            "uninsdeletesectionifempty",
        )?;
        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[&entry.filename, &entry.section, &entry.key, &entry.value])?;
        self.setup.ini.push(entry);
        Ok(())
    }

    pub(crate) fn registry_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = with_common![
            Param::new("Flags"),
            Param::new("Root").required(),
            Param::new("Subkey").required().no_empty(),
            Param::new("ValueType"),
            Param::new("ValueName"),
            Param::new("ValueData"),
            Param::new("Permissions"),
        ];
        const FLAGS: [&str; 10] = [
            "createvalueifdoesntexist",
            "uninsdeletevalue",
            "uninsdeletekey",
            "uninsdeletekeyifempty",
            "uninsclearvalue",
            "preservestringtype",
            "deletekey",
            "deletevalue",
            "noerror",
            "dontcreatekey",
        ];
        const TYPES: [(&str, ValueType); 7] = [
            ("none", ValueType::None),
            ("string", ValueType::String),
            ("expandsz", ValueType::ExpandString),
            ("multisz", ValueType::MultiString),
            ("dword", ValueType::DWord),
            ("qword", ValueType::QWord),
            ("binary", ValueType::Binary),
        ];
        use RegistryOptions as O;
        let values = Values::parse(line, PARAMS)?;
        let options = flags(&values, "Flags", &FLAGS)?.into_iter().map(|flag| {
            [
                O::CREATE_VALUE_IF_DOESNT_EXIST,
                O::UNINS_DELETE_VALUE,
                O::UNINS_DELETE_ENTIRE_KEY,
                O::UNINS_DELETE_ENTIRE_KEY_IF_EMPTY,
                O::UNINS_CLEAR_VALUE,
                O::PRESERVE_STRING_TYPE,
                O::DELETE_KEY,
                O::DELETE_VALUE,
                O::NO_ERROR,
                O::DONT_CREATE_KEY,
            ][flag]
        });
        let mut entry = Registry {
            options: options.collect(),
            ..Registry::default()
        };

        let root = trim(values.get("Root")).to_ascii_uppercase();
        let (name, bitness) = if let Some(name) = root.strip_suffix("32") {
            (name, Bitness::Bit32)
        } else if let Some(name) = root.strip_suffix("64") {
            (name, Bitness::Bit64)
        } else {
            (root.as_str(), Bitness::InstallDefault)
        };
        entry.bitness = bitness;
        entry.root = match name {
            "HKA" => HKEY_AUTO,
            "HKCR" => 0x8000_0000,
            "HKCU" => {
                self.use_user_area(name);
                0x8000_0001
            }
            "HKLM" => 0x8000_0002,
            "HKU" => 0x8000_0003,
            "HKCC" => 0x8000_0005,
            _ => abort!(PARAM_INVALID2, "Root"),
        };
        if values.get("Subkey").starts_with('\\') {
            abort!(PARAM_NO_PRECEDING_BACKSLASH, "Subkey");
        }
        values.get("Subkey").clone_into(&mut entry.subkey);
        if let Some(name) = values.find("ValueType") {
            entry.value_type = match TYPES.iter().find(|(known, _)| same_text(known, trim(name))) {
                Some((_, value_type)) => *value_type,
                None => abort!(PARAM_INVALID2, "ValueType"),
            };
        }
        values.get("ValueName").clone_into(&mut entry.value_name);
        entry.permissions = self.permissions(values.get("Permissions"), REGISTRY_ACCESS)?;
        entry.conditions = self.conditions(&values)?;

        let has = |options| entry.options.contains(options);
        exclude_both(
            has(O::UNINS_DELETE_ENTIRE_KEY | O::UNINS_DELETE_ENTIRE_KEY_IF_EMPTY),
            "uninsdeletekey",
            "uninsdeletekeyifempty",
        )?;
        exclude_both(
            has(O::UNINS_DELETE_ENTIRE_KEY | O::UNINS_CLEAR_VALUE),
            "uninsclearvalue",
            "uninsdeletekey",
        )?;
        exclude_both(
            has(O::UNINS_DELETE_VALUE | O::UNINS_DELETE_ENTIRE_KEY),
            "uninsdeletevalue",
            "uninsdeletekey",
        )?;
        exclude_both(
            has(O::UNINS_DELETE_VALUE | O::UNINS_CLEAR_VALUE),
            "uninsdeletevalue",
            "uninsclearvalue",
        )?;
        if entry
            .options
            .intersects(O::UNINS_DELETE_ENTIRE_KEY | O::DELETE_KEY)
            && same_text(
                &entry.subkey,
                "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment",
            )
        {
            abort!(REGISTRY_DELETE_KEY_PROHIBITED);
        }

        let data = values.get("ValueData");
        entry.value_data = match entry.value_type {
            ValueType::None => String::new(),
            ValueType::String | ValueType::ExpandString | ValueType::MultiString => data.to_owned(),
            ValueType::DWord => number_data(data, |text| str_to_dword(text).map(u64::from))?,
            ValueType::QWord => number_data(data, str_to_qword)?,
            ValueType::Binary => match binary_data(data) {
                Some(data) => data,
                None => abort!(PARAM_INVALID2, "ValueData"),
            },
        };

        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[&entry.subkey, &entry.value_name])?;
        let allowed = match entry.value_type {
            ValueType::None | ValueType::Binary => None,
            ValueType::DWord | ValueType::QWord => Some(Allowed::default()),
            ValueType::String | ValueType::ExpandString => Some(Allowed::default().old_data(true)),
            ValueType::MultiString => Some(Allowed::default().old_data(true).line_break(true)),
        };
        if let Some(allowed) = allowed {
            self.check_constants(&entry.value_data, allowed)?;
        }
        self.setup.registry.push(entry);
        Ok(())
    }

    pub(crate) fn delete_entry(&mut self, line: &str) -> Result<Delete> {
        const PARAMS: &[Param] = with_common![
            Param::new("Type").required(),
            Param::new("Name").required().no_empty()
        ];
        let values = Values::parse(line, PARAMS)?;
        let delete_type = match trim(values.get("Type")).to_ascii_lowercase().as_str() {
            "files" => DeleteType::Files,
            "filesandordirs" => DeleteType::FilesAndOrSubdirs,
            "dirifempty" => DeleteType::DirIfEmpty,
            _ => abort!(PARAM_INVALID2, "Type"),
        };
        let conditions = self.conditions(&values)?;
        let entry = Delete {
            delete_type,
            name: values.get("Name").to_owned(),
            conditions,
        };
        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[&entry.name])?;
        Ok(entry)
    }

    pub(crate) fn run_entry(&mut self, line: &str, uninstall: bool) -> Result<Run> {
        const PARAMS: &[Param] = with_common![
            Param::new("Flags"),
            Param::new("Filename").required().no_empty().no_quotes(),
            Param::new("Parameters"),
            Param::new("WorkingDir"),
            Param::new("RunOnceId"),
            Param::new("Description"),
            Param::new("StatusMsg"),
            Param::new("Verb"),
            Param::new("OnLog"),
        ];
        const FLAGS: [&str; 20] = [
            "nowait",
            "waituntilidle",
            "shellexec",
            "skipifdoesntexist",
            "runminimized",
            "runmaximized",
            "showcheckbox",
            "postinstall",
            "unchecked",
            "skipifsilent",
            "skipifnotsilent",
            "hidewizard",
            "runhidden",
            "waituntilterminated",
            "32bit",
            "64bit",
            "runasoriginaluser",
            "runascurrentuser",
            "dontlogparameters",
            "logoutput",
        ];
        use RunOptions as O;
        let values = Values::parse(line, PARAMS)?;
        let mut entry = Run {
            show_cmd: SW_SHOW_NORMAL,
            ..Run::default()
        };
        let mut wait = None;
        let (mut as_original_user, mut as_current_user) = (false, false);
        // The flags are applied one by one, as an unknown one is reported only when those before it are in order.
        let mut list = values.get("Flags");
        while let Some(flag) = crate::compiler::next_flag(&mut list, &FLAGS) {
            let Some(flag) = flag else {
                abort!(PARAM_UNKNOWN_FLAG2, "Flags")
            };
            if uninstall && matches!(flag, 6..=10 | 16) {
                abort!(PARAM_UNSUPPORTED_FLAG, "Flags");
            }
            match flag {
                0 | 1 | 13 => {
                    if wait.is_some() {
                        abort!(RUN_MULTIPLE_WAIT_FLAGS);
                    }
                    wait = Some(match flag {
                        0 => RunWait::NoWait,
                        1 => RunWait::UntilIdle,
                        _ => RunWait::UntilTerminated,
                    });
                }
                2 => entry.options |= O::SHELL_EXEC,
                3 => entry.options |= O::SKIP_IF_DOESNT_EXIST,
                4 => entry.show_cmd = SW_SHOW_MIN_NO_ACTIVE,
                5 => entry.show_cmd = SW_SHOW_MAXIMIZED,
                6 => {
                    self.warn(message!(RUN_FLAG_OBSOLETE, "showcheckbox", "postinstall"));
                    entry.options |= O::POST_INSTALL;
                }
                7 => entry.options |= O::POST_INSTALL,
                8 => entry.options |= O::UNCHECKED,
                9 => entry.options |= O::SKIP_IF_SILENT,
                10 => entry.options |= O::SKIP_IF_NOT_SILENT,
                11 => entry.options |= O::HIDE_WIZARD,
                12 => entry.show_cmd = SW_HIDE,
                14 => set_bitness(&mut entry.bitness, Bitness::Bit32)?,
                15 => set_bitness(&mut entry.bitness, Bitness::Bit64)?,
                16 => as_original_user = true,
                17 => as_current_user = true,
                18 => entry.options |= O::DONT_LOG_PARAMETERS,
                _ => entry.options |= O::LOG_OUTPUT,
            }
        }
        let shell_exec = entry.options.contains(O::SHELL_EXEC);
        entry.wait = wait.unwrap_or(if shell_exec {
            RunWait::NoWait
        } else {
            RunWait::UntilTerminated
        });
        exclude_both(
            shell_exec && entry.bitness != Bitness::InstallDefault,
            "shellexec",
            if entry.bitness == Bitness::Bit64 {
                "64bit"
            } else {
                "32bit"
            },
        )?;
        exclude_both(
            as_original_user && as_current_user,
            "runasoriginaluser",
            "runascurrentuser",
        )?;
        let post_install = entry.options.contains(O::POST_INSTALL);
        entry.options.set(
            O::RUN_AS_ORIGINAL_USER,
            as_original_user || !as_current_user && post_install,
        );
        let log_output = entry.options.contains(O::LOG_OUTPUT);
        if log_output {
            exclude_both(shell_exec, "logoutput", "shellexec")?;
            if entry.wait != RunWait::UntilTerminated {
                abort!(PARAM_FLAG_MISSING, "waituntilterminated", "logoutput");
            }
            exclude_both(as_original_user, "logoutput", "runasoriginaluser")?;
            if entry.options.contains(O::RUN_AS_ORIGINAL_USER) {
                abort!(
                    PARAM_FLAG_MISSING3,
                    "runascurrentuser",
                    "logoutput",
                    "postinstall"
                );
            }
        }

        let text = |name| values.get(name).to_owned();
        entry.filename = text("Filename");
        entry.parameters = text("Parameters");
        entry.working_dir = text("WorkingDir");
        entry.run_once_id = text("RunOnceId");
        if entry.run_once_id.is_empty() {
            self.missing_run_once_ids |= uninstall;
        } else if !uninstall {
            abort!(RUN_CANT_USE_PARAMETER, "RunOnceId");
        }
        entry.description = text("Description");
        if uninstall && !entry.description.is_empty() {
            abort!(UNINSTALL_RUN_CANT_USE_PARAMETER, "Description");
        }
        entry.status_msg = text("StatusMsg");
        if !shell_exec && values.find("Verb").is_some() {
            abort!(PARAM_FLAG_MISSING2, "shellexec", "Verb");
        }
        entry.verb = text("Verb");
        if uninstall && !values.get("OnLog").is_empty() {
            abort!(UNINSTALL_RUN_CANT_USE_PARAMETER, "OnLog");
        }
        // The installer uses this as a name, not as an expression.
        entry.on_log = trim(values.get("OnLog")).to_owned();
        entry.conditions = self.conditions(&values)?;
        if !entry.on_log.is_empty() && !log_output {
            abort!(PARAM_FLAG_MISSING2, "logoutput", "OnLog");
        }

        self.check_code("OnLog", &entry.on_log, CodeKind::OnLog)?;
        self.check_conditions(&entry.conditions)?;
        self.check_all_constants(&[
            &entry.filename,
            &entry.parameters,
            &entry.working_dir,
            &entry.run_once_id,
            &entry.description,
            &entry.status_msg,
            &entry.verb,
        ])?;
        Ok(entry)
    }

    pub(crate) fn issig_key_entry(&mut self, line: &str) -> Result<()> {
        const PARAMS: &[Param] = &[
            Param::new("Name").required().no_empty(),
            Param::new("Group"),
            Param::new("KeyFile").no_empty(),
            Param::new("KeyID").no_empty(),
            Param::new("PublicX").no_empty(),
            Param::new("PublicY").no_empty(),
            Param::new("RuntimeID").no_empty(),
        ];
        let values = Values::parse(line, PARAMS)?;
        let mut names = KeyNames {
            name: values.get("Name").to_owned(),
            groups: Vec::new(),
        };
        let is_key = |name: &str| self.key_names.iter().any(|key| same_text(&key.name, name));
        if !is_valid_ident(&names.name, false, false) {
            abort!(LANGUAGES_OR_IS_SIG_KEYS_BAD_NAME, "Name");
        }
        if is_key(&names.name) || self.key_names.iter().any(|key| key.in_group(&names.name)) {
            abort!(IS_SIG_KEYS_NAME_OR_RUNTIME_ID_EXISTS, "Name", names.name);
        }
        let mut list = values.get("Group");
        loop {
            let group = extract_str(&mut list, ' ');
            if group.is_empty() {
                break;
            }
            if !is_valid_ident(group, false, false) {
                abort!(LANGUAGES_OR_IS_SIG_KEYS_BAD_GROUP_NAME, "Group");
            }
            if same_text(&names.name, group) || is_key(group) {
                abort!(IS_SIG_KEYS_NAME_OR_RUNTIME_ID_EXISTS, "Name", group);
            }
            if !names.in_group(group) {
                names.groups.push(group.to_owned());
            }
        }

        let key_file = self.in_source_dir(values.get("KeyFile"))?;
        let (x, y) = (values.get("PublicX"), values.get("PublicY"));
        if key_file.is_empty() && x.is_empty() && y.is_empty() {
            abort!(IS_SIG_KEYS_KEY_NOT_SPECIFIED);
        }
        let key = if key_file.is_empty() {
            for (name, value) in [("PublicX", x), ("PublicY", y)] {
                if value.is_empty() {
                    abort!(PARAM_NOT_SPECIFIED, name);
                }
            }
            for (name, value) in [("PublicX", x), ("PublicY", y)] {
                if let Err(error) = issig::parse_hash(value) {
                    abort!(PARAM_INVALID_WITH_ERROR, name, error);
                }
            }
            PublicKey::new(x, y)?
        } else {
            for (name, value) in [("PublicX", x), ("PublicY", y)] {
                if !value.is_empty() {
                    abort!(PARAM_CONFLICT, "KeyFile", name);
                }
            }
            let data = std::fs::read(path::on_disk(&key_file)).map_err(|error| {
                format!(
                    "Cannot open file \"{key_file}\". {}",
                    ispp::system_message(&error)
                )
            })?;
            match PublicKey::parse(issig::decode(&data)) {
                Some(key) => key,
                None => abort!(IS_SIG_KEYS_BAD_KEY_FILE),
            }
        };
        let key_id = values.get("KeyID");
        if !key_id.is_empty() {
            if let Err(error) = issig::parse_hash(key_id) {
                abort!(PARAM_INVALID_WITH_ERROR, "KeyID", error);
            }
            if !key.has_id(key_id) {
                abort!(IS_SIG_KEYS_BAD_KEY_ID);
            }
        }
        let runtime_id = values.get("RuntimeID");
        if !runtime_id.is_empty()
            && self
                .setup
                .issig_keys
                .iter()
                .any(|key| same_text(&key.runtime_id, runtime_id))
        {
            abort!(
                IS_SIG_KEYS_NAME_OR_RUNTIME_ID_EXISTS,
                "RuntimeID",
                runtime_id
            );
        }
        let (public_x, public_y) = key.coordinates();
        self.setup.issig_keys.push(IsSigKey {
            public_x,
            public_y,
            runtime_id: runtime_id.to_owned(),
        });
        self.key_names.push(names);
        Ok(())
    }
}

/// Reads the name of a component or task, and returns it with its depth in the tree.
fn tree_name(
    name: &str,
    previous: Option<u8>,
    invalid_level: impl Fn() -> String,
) -> Result<(String, u8)> {
    let name = name.to_lowercase().replace('/', "\\");
    if !is_valid_ident(&name, true, false) {
        abort!(COMPONENTS_OR_TASKS_BAD_NAME);
    }
    let level = u8::try_from(name.matches('\\').count()).map_err(|_| invalid_level())?;
    if i32::from(level) > previous.map_or(-1, i32::from) + 1 {
        return Err(invalid_level().into());
    }
    Ok((name, level))
}

/// Checks the data of a number value, unless it starts with a constant.
fn number_data(text: &str, parse: impl Fn(&str) -> Option<u64>) -> Result<String> {
    let text = trim(text);
    if text.starts_with('{') {
        return Ok(text.to_owned());
    }
    match parse(text) {
        Some(value) => Ok(format!("${value:X}")),
        None => abort!(PARAM_INVALID2, "ValueData"),
    }
}

/// Reads bytes of two hexadecimal digits each, which spaces may separate, into a text of one character for each.
fn binary_data(text: &str) -> Option<String> {
    let mut data = String::new();
    let mut byte = String::new();
    // The space after the text ends the last byte.
    for c in text.chars().chain([' ']) {
        if c == ' ' {
            match byte.len() {
                0 => {}
                2 => data.push(char::from(u8::from_str_radix(&byte, 16).ok()?)),
                _ => return None,
            }
            byte.clear();
        } else if c.is_ascii_hexdigit() && byte.len() < 2 {
            byte.push(c);
        } else {
            return None;
        }
    }
    Some(data)
}

/// Reads a GUID without its braces.
fn parse_guid(text: &str) -> Option<u128> {
    let parts: Vec<&str> = text.split('-').collect();
    let valid = parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|part| part.bytes().all(|b| b.is_ascii_hexdigit()));
    if valid {
        u128::from_str_radix(&parts.concat(), 16).ok()
    } else {
        None
    }
}

/// Reads a shortcut key such as `Ctrl+Alt+K`, with the virtual key in the low byte and the modifiers in the high one.
fn parse_hot_key(text: &str) -> Option<u16> {
    const MODIFIERS: [(&str, u16); 4] = [("Shift+", 1), ("^", 2), ("Ctrl+", 2), ("Alt+", 4)];
    const NAMES: [(&str, u16); 15] = [
        ("BkSp", 0x08),
        ("Tab", 0x09),
        ("Enter", 0x0d),
        ("Esc", 0x1b),
        ("Space", 0x20),
        ("PgUp", 0x21),
        ("PgDn", 0x22),
        ("End", 0x23),
        ("Home", 0x24),
        ("Left", 0x25),
        ("Up", 0x26),
        ("Right", 0x27),
        ("Down", 0x28),
        ("Ins", 0x2d),
        ("Del", 0x2e),
    ];
    /// The keys of punctuation, on a US keyboard.
    const PUNCTUATION: [(char, u16); 11] = [
        (';', 0xba),
        ('=', 0xbb),
        (',', 0xbc),
        ('-', 0xbd),
        ('.', 0xbe),
        ('/', 0xbf),
        ('`', 0xc0),
        ('[', 0xdb),
        ('\\', 0xdc),
        (']', 0xdd),
        ('\'', 0xde),
    ];
    let mut rest = text;
    let mut modifiers = 0;
    let strip = |rest: &str| {
        MODIFIERS.iter().find_map(|(name, bit)| {
            let front = rest.get(..name.len())?;
            same_text(front, name).then_some((name.len(), *bit))
        })
    };
    while let Some((len, bit)) = strip(rest) {
        rest = &rest[len..];
        modifiers |= bit;
    }
    let named = NAMES
        .iter()
        .find(|(name, _)| same_text(name, rest))
        .map(|(_, key)| *key);
    let key = named.or_else(|| {
        let mut chars = rest.chars();
        match (chars.next()?, chars.next()) {
            (c, None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase() as u16),
            (c, None) => PUNCTUATION
                .iter()
                .find(|(name, _)| *name == c)
                .map(|(_, key)| *key),
            ('F' | 'f', Some(first)) if first != '0' && first.is_ascii_digit() => rest[1..]
                .parse()
                .ok()
                .filter(|number| (1..=24).contains(number))
                .map(|number: u16| 0x6f + number),
            _ => None,
        }
    })?;
    Some(key | modifiers << 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hot_keys() {
        assert_eq!(parse_hot_key("ctrl+alt+k"), Some(0x064b));
        assert_eq!(parse_hot_key("^Shift+F12"), Some(0x037b));
        assert_eq!(parse_hot_key("Ctrl+;"), Some(0x02ba));
        assert_eq!(parse_hot_key("Del"), Some(0x2e));
        assert_eq!(parse_hot_key("Ctrl+"), None);
        assert_eq!(parse_hot_key("F25"), None);
    }

    #[test]
    fn reads_registry_data() {
        assert_eq!(binary_data("00 ff 7F"), Some("\0\u{ff}\u{7f}".to_owned()));
        assert_eq!(binary_data(""), Some(String::new()));
        assert_eq!(binary_data("0"), None);
        assert_eq!(binary_data("123"), None);
        assert_eq!(
            number_data(" 255 ", |t| str_to_dword(t).map(u64::from)).unwrap(),
            "$FF"
        );
        assert_eq!(number_data("{code:X}", |_| None).unwrap(), "{code:X}");
    }

    #[test]
    fn reads_guids() {
        assert_eq!(
            parse_guid("00000001-0002-0003-0004-000000000005"),
            Some(0x0000_0001_0002_0003_0004_0000_0000_0005)
        );
        assert_eq!(parse_guid("{00000001-0002-0003-0004-000000000005}"), None);
    }
}
