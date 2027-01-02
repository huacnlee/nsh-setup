// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The pages of an installer: what they hold, and in which order they come.
//!
//! This is all of the wizard but its look. A silent installation goes through the same pages without showing them.

mod archives;

use pascal_script::vm::{ObjectRef, Value};
use setup_format::{
    crypto::EncryptionUse,
    model::{
        ComponentOptions, DirExistsWarning, DisablePage, HeaderOptions, RunOptions, TaskOptions,
    },
};
use setup_win::{
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files,
    registry::{Access, Key},
};

use crate::{
    Error, Result,
    app::{Cx, yes_no},
    check_list::{CheckList, Item, ItemKind, Operation, State},
    command_line::Mode,
    conditions::{Fit, fits},
    install::key_name,
    path,
};

/// The number of a page, as scripts know it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PageId(pub i32);

#[allow(missing_docs, reason = "each page is the one of its name")]
impl PageId {
    pub const WELCOME: Self = Self(1);
    pub const LICENSE: Self = Self(2);
    pub const PASSWORD: Self = Self(3);
    pub const INFO_BEFORE: Self = Self(4);
    pub const USER_INFO: Self = Self(5);
    pub const SELECT_DIR: Self = Self(6);
    pub const SELECT_COMPONENTS: Self = Self(7);
    pub const SELECT_PROGRAM_GROUP: Self = Self(8);
    pub const SELECT_TASKS: Self = Self(9);
    pub const READY: Self = Self(10);
    pub const PREPARING: Self = Self(11);
    pub const INSTALLING: Self = Self(12);
    pub const INFO_AFTER: Self = Self(13);
    pub const FINISHED: Self = Self(14);
}

/// A page.
#[derive(Clone, Debug, Default)]
pub struct Page {
    /// Its number.
    pub id: PageId,
    /// The title.
    pub caption: String,
    /// The text below the title.
    pub description: String,
    /// Whether it is only shown by the script, as a progress page is.
    pub always_skip: bool,
    /// Whether it has no buttons.
    pub no_buttons: bool,
    /// The control of a page that the script added.
    pub control: Option<setup_forms::Id>,
    /// The object that the script knows it as.
    pub object: ObjectRef,
}

/// How far the installation is, as scripts know it.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum Step {
    /// Before anything is changed.
    #[default]
    PreInstall,
    /// While files are installed.
    Install,
    /// After that.
    PostInstall,
    /// At the end.
    Done,
}

/// A button at the bottom.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Button {
    /// The text.
    pub caption: String,
    /// Whether it is there.
    pub is_visible: bool,
    /// Whether it can be pressed.
    pub is_enabled: bool,
}

/// What the page before the installation says.
#[derive(Clone, Debug, Default)]
pub struct Preparing {
    /// Why the installation cannot start, or an empty text.
    pub failure: String,
    /// Whether that goes away with a restart of Windows.
    pub needs_restart: bool,
    /// The text of the page.
    pub label: String,
    /// The programs that use files of the app, a line each.
    pub programs: String,
    /// Whether the first of the two radio buttons is checked: to restart Windows, or to close the programs.
    pub accepts: bool,
}

/// What an earlier installation left.
#[derive(Clone, Debug, Default)]
pub struct Previous {
    dir: String,
    group: String,
    no_icons: bool,
    setup_type: String,
    components: Vec<String>,
    deselected_components: Vec<String>,
    tasks: Vec<String>,
    deselected_tasks: Vec<String>,
    user_name: String,
    user_organization: String,
    user_serial: String,
}

impl Wizard {
    /// Where an earlier installation is, or an empty text.
    pub(crate) fn previous_dir(&self) -> &str {
        &self.previous.dir
    }
}

/// The state of the wizard.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs, reason = "most fields are the control of their name")]
pub struct Wizard {
    /// All pages in their order.
    pub pages: Vec<Page>,
    /// The page that shows the download of archives.
    pub archives_page: Option<pascal_script::vm::ObjectRef>,
    /// The page that is shown.
    pub current: PageId,
    /// The title of the window.
    pub caption: String,
    /// The item of the menu of the window that opens the About box.
    pub(crate) about_item: String,
    /// Whether the window is there.
    pub is_visible: bool,
    pub step: Step,
    pub back_button: Button,
    pub next_button: Button,
    pub cancel_button: Button,
    pub is_license_accepted: bool,
    pub password: String,
    /// Whether a page asks for the password.
    pub needs_password: bool,
    /// Whether a page asks for a serial number.
    pub needs_serial: bool,
    pub user_name: String,
    pub user_organization: String,
    pub user_serial: String,
    pub dir: String,
    /// `DefaultDirName` without constants.
    pub default_dir: String,
    pub group: String,
    /// `DefaultGroupName` without constants.
    pub default_group: String,
    pub no_icons: bool,
    /// The descriptions of the setup types.
    pub types: Vec<String>,
    /// The selected setup type.
    pub type_index: Option<usize>,
    pub components: CheckList,
    pub shows_components: bool,
    pub tasks: CheckList,
    pub ready_label: String,
    pub ready_memo: String,
    pub preparing: Preparing,
    pub finished_label: String,
    /// The programs of `[Run]` that the last page offers.
    pub run_list: CheckList,
    /// Whether the last page asks to restart Windows.
    pub asks_for_restart: bool,
    /// Whether the user wants that.
    pub restarts: bool,
    /// Whether the last button was pressed.
    pub is_done: bool,
    is_dir_page_disabled: bool,
    is_group_page_disabled: bool,
    has_large_components: bool,
    initial_type: Option<usize>,
    initial_components: Vec<String>,
    previous: Previous,
}

/// How much space things take.
#[derive(Clone, Debug, Default)]
pub struct Sizes {
    /// What the smallest installation takes.
    pub minimum: i64,
    /// What each component takes, without the components below it.
    pub components: Vec<i64>,
    /// What the selected components take.
    pub selected: i64,
}

const BAD_DIR_CHARS: &str = "/:*?\"<>|";
const NEW_LINE: &str = "\r\n";

/// Whether a list has a name, whatever its case.
pub(crate) fn contains(list: &[String], name: &str) -> bool {
    list.iter().any(|item| item.eq_ignore_ascii_case(name))
}

/// Splits a list of names.
pub(crate) fn names(list: &str) -> Vec<String> {
    iss::text::split_comma_text(list)
}

fn spaced(characters: &str) -> String {
    let characters: Vec<String> = characters.chars().map(String::from).collect();
    characters.join(" ")
}

/// Cleans the name of a directory that somebody typed.
pub fn tidy_dir(text: &str) -> String {
    let mut text = text.to_owned();
    loop {
        let trimmed = path::normalize_slashes(iss::text::trim(&text));
        text = path::remove_backslash_unless_root(&trimmed).to_owned();
        if text.len() == iss::text::trim(&text).len() {
            return text;
        }
    }
}

/// Cleans the name of a folder in the Start menu that somebody typed.
pub fn tidy_group(text: &str) -> String {
    let mut text = text.to_owned();
    loop {
        let trimmed = iss::text::trim(&text).trim_start_matches(['\\', '/']);
        text = path::remove_backslash(&path::normalize_slashes(trimmed)).to_owned();
        if text.len() == iss::text::trim(&text).len() {
            return text;
        }
    }
}

/// Writes a size with some digits after the point, rounded up.
fn size_text(bytes: i64, unit: i64, digits: u32) -> String {
    let (thousands, point) = setup_win::system::number_separators();
    let scale = 10_i128.pow(digits);
    let scaled = (i128::from(bytes) * scale + i128::from(unit) - 1) / i128::from(unit);
    let (whole, fraction) = (scaled / scale, scaled % scale);
    let whole = whole.to_string();
    let mut out = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            out.push_str(&thousands);
        }
        out.push(digit);
    }
    if digits > 0 {
        out.push_str(&format!(
            "{point}{fraction:0width$}",
            width = digits as usize
        ));
    }
    out
}

/// A size in KB.
pub fn kilobytes(bytes: i64) -> String {
    size_text(bytes, 1 << 10, 0)
}

/// A size in MB.
pub fn megabytes(bytes: i64) -> String {
    size_text(bytes, 1 << 20, 1)
}

/// A size in GB.
pub fn gigabytes(bytes: i64) -> String {
    size_text(bytes, 1 << 30, 2)
}

/// Decides which entries of a tree are shown, one after the other. Children of an entry that is not shown are not shown.
#[derive(Default)]
pub(crate) struct Tree<'a> {
    allowed: u8,
    last: Option<(u8, &'a str)>,
}

impl<'a> Tree<'a> {
    pub(crate) fn shows(
        &mut self,
        level: u8,
        name: &'a str,
        fits: impl FnOnce() -> Result<bool>,
    ) -> Result<bool> {
        if level <= self.allowed && fits()? {
            self.allowed = level + 1;
            self.last = Some((level, name));
            return Ok(true);
        }
        // The children of an entry with the same name as the last one belong to that one.
        let is_duplicate = self
            .last
            .is_some_and(|(last, other)| last == level && other.eq_ignore_ascii_case(name));
        if !is_duplicate {
            self.allowed = self.allowed.min(level);
            self.last = None;
        }
        Ok(false)
    }
}

impl Wizard {
    /// The place of a page in the order.
    pub fn index(&self, id: PageId) -> Option<usize> {
        self.pages.iter().position(|page| page.id == id)
    }

    fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }
}

impl Cx<'_> {
    /// Puts names and sizes into a message.
    pub fn expand_message(&self, name: &str, space: i64) -> String {
        self.expand_message_text(self.messages.get(name), space)
    }

    /// Puts names and sizes into a text.
    pub fn expand_message_text(&self, text: &str, space: i64) -> String {
        let mut text = text
            .replace("[name]", &self.app_name)
            .replace("[name/ver]", &self.app_ver_name);
        for (mark, format) in [
            ("[kb]", kilobytes as fn(i64) -> String),
            ("[mb]", megabytes),
            ("[gb]", gigabytes),
        ] {
            if text.contains(mark) {
                text = text.replace(mark, &format(space));
            }
        }
        text
    }

    /// Like [`expand_message`](Self::expand_message) with the smallest size of the app.
    pub fn message(&self, name: &str) -> String {
        self.expand_message(name, self.sizes.minimum)
    }

    /// Chooses between a text for MB and one for GB, so that no size has four digits.
    pub fn space_message(&self, mb: &str, gb: &str, space: i64) -> String {
        const LARGEST_IN_MB: i64 = 1_048_471_142;
        self.expand_message(if space > LARGEST_IN_MB { gb } else { mb }, space)
    }

    fn error_box(&mut self, text: &str) {
        self.message_box(text, "", BoxKind::Error, Buttons::OK, Some(Answer::OK));
    }

    fn message_error(&mut self, name: &str, arguments: &[&str]) {
        let text = self.messages.format(name, arguments);
        self.error_box(&text);
    }

    fn confirms(&mut self, text: &str, title: &str, buttons: Buttons) -> bool {
        let title = self.messages.get(title).to_owned();
        self.message_box(
            text,
            &title,
            BoxKind::Confirmation,
            buttons,
            Some(Answer::YES),
        ) == Answer::YES
    }

    fn find_previous(&mut self) -> Result<Previous> {
        let mut previous = Previous::default();
        let setup = self.setup.clone();
        let header = &setup.header;
        let app_id = self.expand(&header.app_id)?;
        if app_id.is_empty() {
            return Ok(previous);
        }
        let (view, root) = (self.default_view(), self.install_root());
        let Ok(key) = Key::open(view, root, &key_name(&app_id), Access::Read) else {
            return Ok(previous);
        };
        let text = |name: &str| {
            key.string(&format!("Inno Setup: {name}"))
                .unwrap_or_default()
        };
        if self.evaluate_directive(&header.use_previous_app_dir)? {
            previous.dir = text("App Path");
        }
        if self.evaluate_directive(&header.use_previous_group)? {
            previous.group = text("Icon Group");
            previous.no_icons = key.has("Inno Setup: No Icons");
        }
        if self.evaluate_directive(&header.use_previous_setup_type)? {
            previous.setup_type = text("Setup Type");
            previous.components = names(&text("Selected Components"));
            previous.deselected_components = names(&text("Deselected Components"));
        }
        if self.evaluate_directive(&header.use_previous_tasks)? {
            previous.tasks = names(&text("Selected Tasks"));
            previous.deselected_tasks = names(&text("Deselected Tasks"));
        }
        if self.evaluate_directive(&header.use_previous_user_info)? {
            previous.user_name = text("User Info: Name");
            previous.user_organization = text("User Info: Organization");
            previous.user_serial = text("User Info: Serial");
        }
        Ok(previous)
    }

    /// Fills the pages, and opens the first one.
    pub fn create_wizard(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let header = &setup.header;
        let options = header.options;
        let app = match options.contains(HeaderOptions::DISABLE_WELCOME_PAGE) {
            true => self.app_ver_name.clone(),
            false => self.app_name.clone(),
        };
        self.wizard.about_item = self.messages.get("AboutSetupMenuItem").to_owned();
        self.wizard.caption = self.messages.format("SetupWindowTitle", &[&app]);
        self.wizard.pages = [
            (PageId::WELCOME, "", ""),
            (PageId::LICENSE, "WizardLicense", "LicenseLabel"),
            (PageId::PASSWORD, "WizardPassword", "PasswordLabel1"),
            (PageId::INFO_BEFORE, "WizardInfoBefore", "InfoBeforeLabel"),
            (PageId::USER_INFO, "WizardUserInfo", "UserInfoDesc"),
            (PageId::SELECT_DIR, "WizardSelectDir", "SelectDirDesc"),
            (
                PageId::SELECT_COMPONENTS,
                "WizardSelectComponents",
                "SelectComponentsDesc",
            ),
            (
                PageId::SELECT_PROGRAM_GROUP,
                "WizardSelectProgramGroup",
                "SelectStartMenuFolderDesc",
            ),
            (PageId::SELECT_TASKS, "WizardSelectTasks", "SelectTasksDesc"),
            (PageId::READY, "WizardReady", "ReadyLabel1"),
            (PageId::PREPARING, "WizardPreparing", "PreparingDesc"),
            (PageId::INSTALLING, "WizardInstalling", "InstallingLabel"),
            (PageId::INFO_AFTER, "WizardInfoAfter", "InfoAfterLabel"),
            (PageId::FINISHED, "", ""),
        ]
        .map(|(id, caption, description)| Page {
            id,
            caption: match caption {
                "" => String::new(),
                name => self.messages.get(name).to_owned(),
            },
            description: match description {
                "" => String::new(),
                name => self.message(name),
            },
            ..Page::default()
        })
        .to_vec();
        self.wizard.restarts = true;
        self.wizard.preparing.accepts = true;

        let previous = self.find_previous()?;
        let is_disabled = |setting: DisablePage, previous: &str| match setting {
            DisablePage::Yes => true,
            DisablePage::Auto => !previous.is_empty(),
            DisablePage::No => false,
        };
        self.wizard.is_dir_page_disabled = is_disabled(header.disable_dir_page, &previous.dir);
        self.wizard.is_group_page_disabled =
            is_disabled(header.disable_program_group_page, &previous.group);
        self.wizard.previous = previous.clone();

        if options.contains(HeaderOptions::USER_INFO_PAGE) {
            let (name, organization, serial) = match previous.user_name.is_empty() {
                true => (
                    self.expand(&header.default_user_info_name)?,
                    self.expand(&header.default_user_info_org)?,
                    self.expand(&header.default_user_info_serial)?,
                ),
                false => (
                    previous.user_name.clone(),
                    previous.user_organization.clone(),
                    previous.user_serial.clone(),
                ),
            };
            self.wizard.user_name = name;
            self.wizard.user_organization = organization;
            self.wizard.user_serial = serial;
        }

        self.wizard.dir = match options.contains(HeaderOptions::CREATE_APP_DIR) {
            true => {
                self.wizard.default_dir = self.expand(&header.default_dir_name)?;
                let parameter = self.parameters.dir.clone();
                let dir = match (parameter.as_str(), previous.dir.as_str()) {
                    ("", "") => self.wizard.default_dir.clone(),
                    ("", dir) => dir.to_owned(),
                    (dir, _) => self.expand_if_prefixed(dir)?,
                };
                path::remove_backslash_unless_root(&path::expand_or_empty(&dir)).to_owned()
            }
            false => self.system.windows.clone(),
        };

        self.create_types_and_components()?;

        self.wizard.default_group = self.expand(&header.default_group_name)?;
        let parameter = self.parameters.group.clone();
        // A folder is only valid when its page can check it.
        self.wizard.group = if !parameter.is_empty() && !self.wizard.is_group_page_disabled {
            self.expand_if_prefixed(&parameter)?
        } else if matches!(previous.group.as_str(), "" | "(Default)") {
            self.wizard.default_group.clone()
        } else {
            previous.group.clone()
        };
        self.wizard.no_icons = options.contains(HeaderOptions::ALLOW_NO_ICONS)
            && (self.parameters.no_icons || previous.no_icons);
        let wizard = &mut self.wizard;
        for button in [
            &mut wizard.back_button,
            &mut wizard.next_button,
            &mut wizard.cancel_button,
        ] {
            *button = Button {
                caption: "*".to_owned(),
                is_visible: true,
                is_enabled: true,
            };
        }
        self.create_wizard_form();
        self.create_wizard_objects()?;
        Ok(())
    }

    /// The first type that the user can change.
    fn custom_type(&self) -> Option<usize> {
        self.setup.types.iter().position(|entry| entry.is_custom)
    }

    fn create_types_and_components(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let find = |name: &str| {
            setup
                .types
                .iter()
                .position(|entry| !name.is_empty() && entry.name.eq_ignore_ascii_case(name))
        };
        let named = find(&self.parameters.setup_type);
        // Only a type that can be changed respects `/COMPONENTS`.
        let ignores_parameter = named.is_some_and(|index| !setup.types[index].is_custom);
        let default = named.or_else(|| find(&self.wizard.previous.setup_type));
        for entry in &setup.types {
            let description = self.expand(&entry.description)?;
            self.wizard.types.push(description);
        }
        self.wizard.type_index = match setup.types.is_empty() {
            true => None,
            false => Some(default.unwrap_or(0)),
        };

        self.wizard.components.requires_radio_selection = true;
        self.wizard.tasks.requires_radio_selection = true;
        for (index, entry) in setup.components.iter().enumerate() {
            let is_exclusive = entry.options.contains(ComponentOptions::EXCLUSIVE);
            let caption = self.expand(&entry.description)?;
            self.wizard.components.add(Item {
                kind: match is_exclusive {
                    true => ItemKind::Radio,
                    false => ItemKind::Check,
                },
                caption,
                level: entry.level,
                is_enabled: !entry.options.contains(ComponentOptions::FIXED),
                has_internal_children: !is_exclusive && entry.used,
                follows_parent: is_exclusive
                    || !entry.options.contains(ComponentOptions::DONT_INHERIT_CHECK),
                entry: Some(index),
                ..Item::default()
            });
            self.wizard.has_large_components |= self.sizes.components[index] >= 1 << 20;
        }

        let previous = self.wizard.previous.clone();
        let parameter = self.parameters.components.clone();
        match (parameter, self.custom_type(), default) {
            (Some(components), Some(custom), _) if !ignores_parameter => {
                self.wizard.type_index = Some(custom);
                self.select_type(custom, true);
                self.select_components(&components, &[], true);
            }
            (_, _, Some(index)) if setup.types[index].is_custom => {
                // Components that are new since the last installation get the default of the first type.
                self.select_type(0, false);
                self.select_type(index, true);
                self.select_components(&previous.components, &previous.deselected_components, true);
            }
            (_, _, Some(index)) => self.select_type(index, false),
            _ if !setup.types.is_empty() => self.select_type(0, false),
            _ => {}
        }
        self.update_component_sizes()?;
        self.update_components_visibility();
        self.remember_components();
        Ok(())
    }

    fn update_components_visibility(&mut self) {
        let selected = self.wizard.type_index;
        let shows_always = self
            .setup
            .header
            .options
            .contains(HeaderOptions::ALWAYS_SHOW_COMPONENTS_LIST);
        self.wizard.shows_components = self.custom_type().is_some()
            && (shows_always || selected.is_some_and(|index| self.setup.types[index].is_custom));
    }

    fn remember_components(&mut self) {
        if self.custom_type().is_some() {
            self.wizard.initial_type = self.wizard.type_index;
            self.wizard.initial_components = self.selected_components().0;
        }
    }

    /// Checks the components of a type.
    fn select_type(&mut self, index: usize, only_fixed: bool) {
        let setup = self.setup.clone();
        let name = &setup.types[index].name;
        for (component, entry) in setup.components.iter().enumerate() {
            if !only_fixed || entry.options.contains(ComponentOptions::FIXED) {
                let checks = contains(&names(&entry.types), name);
                self.wizard.components.set_checked(component, checks);
            }
        }
    }

    /// Checks and unchecks components by their names. `*` includes the children, and `!` unchecks.
    fn select_components(&mut self, checked: &[String], unchecked: &[String], keeps_fixed: bool) {
        let setup = self.setup.clone();
        let list = &mut self.wizard.components;
        for (index, entry) in setup.components.iter().enumerate() {
            if keeps_fixed && entry.options.contains(ComponentOptions::FIXED) {
                continue;
            }
            select(list, index, &entry.name, checked, unchecked, true);
        }
    }

    /// Checks components by their names, for the script.
    pub fn select_components_by_name(&mut self, names: &[String]) -> Result<()> {
        self.select_components(names, &[], false);
        self.update_component_sizes()
    }

    /// Checks tasks by their names, for the script.
    pub fn select_tasks_by_name(&mut self, names: &[String]) {
        self.select_tasks(names, &[]);
    }

    /// The names of the checked components, and of the others.
    pub fn selected_components(&self) -> (Vec<String>, Vec<String>) {
        let entries = &self.setup.components;
        split(&self.wizard.components, |index| entries[index].name.clone())
    }

    /// The names of the checked tasks, and of the others.
    pub fn selected_tasks(&self) -> (Vec<String>, Vec<String>) {
        let entries = &self.setup.tasks;
        split(&self.wizard.tasks, |index| entries[index].name.clone())
    }

    /// Whether the size of an entry can be known before the installation.
    fn counts(&self, components: &str, tasks: &str, check: &str) -> bool {
        !components.is_empty() && tasks.is_empty() && check.is_empty()
    }

    /// Finds out how much the app and its components take.
    pub fn measure(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let header = &setup.header;
        let size = |file: &setup_format::model::File| match file.location {
            Some(index) => setup.locations[index as usize].original_size as i64,
            None => file.external_size,
        };
        let mut minimum = header.extra_disk_space_required;
        for file in &setup.files {
            let conditions = &file.conditions;
            if conditions.components.is_empty()
                && conditions.tasks.is_empty()
                && conditions.check.is_empty()
            {
                minimum += size(file);
            }
        }
        let mut components = Vec::new();
        for entry in &setup.components {
            let mut total = entry.extra_disk_space_required;
            let selected = [entry.name.clone()];
            for file in &setup.files {
                let conditions = &file.conditions;
                if self.counts(&conditions.components, &conditions.tasks, &conditions.check)
                    && self.names_match(&conditions.components, &selected)?
                    && (conditions.languages.is_empty()
                        || self.language_matches(&conditions.languages)?)
                {
                    total += size(file);
                }
            }
            components.push(total);
        }
        let smallest = setup
            .types
            .iter()
            .map(|entry| {
                setup
                    .components
                    .iter()
                    .zip(&components)
                    .filter(|(component, _)| {
                        (!entry.is_custom || component.options.contains(ComponentOptions::FIXED))
                            && contains(&names(&component.types), &entry.name)
                    })
                    .map(|(_, size)| size)
                    .sum::<i64>()
            })
            .min();
        self.sizes = Sizes {
            minimum: minimum + smallest.unwrap_or_default(),
            components,
            selected: 0,
        };
        Ok(())
    }

    /// Adds up the sizes of the checked components.
    fn update_component_sizes(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        if setup
            .header
            .options
            .contains(HeaderOptions::SHOW_COMPONENT_SIZES)
        {
            for index in (0..setup.components.len()).rev() {
                self.update_component_size(index);
            }
        }
        // Components can share files, so their sizes cannot be added.
        let selected = self.selected_components().0;
        let mut total = setup.header.extra_disk_space_required;
        for file in &setup.files {
            let conditions = &file.conditions;
            if conditions.tasks.is_empty()
                && conditions.check.is_empty()
                && !file
                    .options
                    .contains(setup_format::model::FileOptions::DONT_COPY)
                && (conditions.components.is_empty()
                    || self.names_match(&conditions.components, &selected)?)
                && (conditions.languages.is_empty()
                    || self.language_matches(&conditions.languages)?)
            {
                total += match file.location {
                    Some(index) => setup.locations[index as usize].original_size as i64,
                    None => file.external_size,
                };
            }
        }
        for entry in &setup.components {
            if contains(&selected, &entry.name) {
                total += entry.extra_disk_space_required;
            }
        }
        self.sizes.selected = total;
        Ok(())
    }

    /// The size of a component with those of its checked children.
    fn update_component_size(&mut self, index: usize) -> i64 {
        let mut size = self.sizes.components[index];
        for child in self.wizard.components.children(Some(index)) {
            let child_size = self.update_component_size(child);
            if self.wizard.components.is_checked(child) {
                size += child_size;
            }
        }
        self.wizard.components.items[index].sub_item =
            match (size, self.wizard.has_large_components) {
                (0, _) => String::new(),
                (size, false) => self.messages.format("ComponentSize1", &[&kilobytes(size)]),
                (size, true) => self.messages.format("ComponentSize2", &[&megabytes(size)]),
            };
        size
    }

    /// Creates the tasks for the selected components.
    fn create_tasks(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let (saved, saved_unchecked) = self.selected_tasks();
        let selected = self.selected_components().0;
        let deselects = self.parameters.deselect_all_tasks;
        let windows = self.system.version;
        let mut list = CheckList::default();
        let mut tree = Tree::default();
        let mut last_group = String::new();
        for (index, entry) in setup.tasks.iter().enumerate() {
            let shows = tree.shows(entry.level, &entry.name, || {
                Ok(fits(windows, &entry.versions) == Fit::Yes
                    && (entry.components.is_empty()
                        || self.names_match(&entry.components, &selected)?)
                    && (entry.languages.is_empty() || self.language_matches(&entry.languages)?)
                    && self.check(&entry.check))
            })?;
            if !shows {
                continue;
            }
            let caption = self.expand(&entry.description)?;
            let group = self.expand(&entry.group_description)?;
            if entry.level == 0 && group != last_group {
                list.add(Item {
                    kind: ItemKind::Group,
                    caption: group.clone(),
                    is_enabled: true,
                    follows_parent: true,
                    ..Item::default()
                });
                last_group = group;
            }
            let is_exclusive = entry.options.contains(TaskOptions::EXCLUSIVE);
            let checks = !deselects && !entry.options.contains(TaskOptions::UNCHECKED);
            list.add(Item {
                kind: match is_exclusive {
                    true => ItemKind::Radio,
                    false => ItemKind::Check,
                },
                caption,
                level: entry.level,
                state: match checks {
                    true => State::Checked,
                    false => State::Unchecked,
                },
                is_enabled: true,
                has_internal_children: !is_exclusive && entry.used,
                follows_parent: is_exclusive
                    || !entry.options.contains(TaskOptions::DONT_INHERIT_CHECK),
                entry: Some(index),
                ..Item::default()
            });
        }
        let previous = &self.wizard.previous;
        let entries: Vec<(usize, usize)> = list
            .items
            .iter()
            .enumerate()
            .filter_map(|(item, state)| Some((item, state.entry?)))
            .collect();
        for &(item, index) in &entries {
            let entry = &setup.tasks[index];
            if deselects {
                break;
            }
            if contains(&previous.tasks, &entry.name) {
                let checks = !entry.options.contains(TaskOptions::CHECKED_ONCE);
                list.set_checked(item, checks);
            } else if contains(&previous.deselected_tasks, &entry.name) {
                list.set_checked(item, false);
            }
        }
        for &(item, index) in &entries {
            let name = &setup.tasks[index].name;
            select(&mut list, item, name, &self.parameters.tasks, &[], true);
        }
        self.wizard.tasks = list;
        self.select_tasks(&saved, &saved_unchecked);
        Ok(())
    }

    fn select_tasks(&mut self, checked: &[String], unchecked: &[String]) {
        let setup = self.setup.clone();
        let list = &mut self.wizard.tasks;
        for item in 0..list.items.len() {
            if let Some(index) = list.items[item].entry {
                select(
                    list,
                    item,
                    &setup.tasks[index].name,
                    checked,
                    unchecked,
                    false,
                );
            }
        }
    }

    /// Selects another setup type.
    pub fn change_type(&mut self, index: usize) -> Result<()> {
        if index >= self.setup.types.len() {
            return Ok(());
        }
        self.wizard.type_index = Some(index);
        let is_custom = self.setup.types[index].is_custom;
        self.select_type(index, is_custom);
        self.remember_components();
        self.update_components_visibility();
        self.update_component_sizes()
    }

    /// Selects the setup type that belongs to the checked components, after one of them was clicked.
    pub fn update_type(&mut self) -> Result<()> {
        if self.selected_components().0 == self.wizard.initial_components {
            self.wizard.type_index = self.wizard.initial_type;
        } else if let Some(custom) = self.custom_type() {
            self.wizard.type_index = Some(custom);
            self.select_type(custom, true);
        }
        self.update_component_sizes()
    }

    fn update_ready_page(&mut self) -> Result<()> {
        const SPACE: &str = "      ";
        let setup = self.setup.clone();
        let options = setup.header.options;
        let line = |title: &str, lines: &[String]| {
            let mut text = title.to_owned();
            for line in lines {
                text.push_str(&format!("{NEW_LINE}{SPACE}{line}"));
            }
            text
        };
        if !options.contains(HeaderOptions::DISABLE_READY_MEMO) {
            let messages = self.messages.clone();
            let wizard = self.wizard.clone();
            let mut texts: [String; 6] = Default::default();
            if options.contains(HeaderOptions::USER_INFO_PAGE) {
                let mut lines = vec![wizard.user_name.clone()];
                if !wizard.user_organization.is_empty() {
                    lines.push(wizard.user_organization.clone());
                }
                texts[0] = line(messages.get("ReadyMemoUserInfo"), &lines);
            }
            if options.contains(HeaderOptions::ALWAYS_SHOW_DIR_ON_READY_PAGE)
                || !wizard.is_dir_page_disabled && options.contains(HeaderOptions::CREATE_APP_DIR)
            {
                texts[1] = line(messages.get("ReadyMemoDir"), &[wizard.dir.clone()]);
            }
            if !setup.components.is_empty() {
                if let Some(index) = wizard.type_index {
                    let description = self.expand(&setup.types[index].description)?;
                    texts[2] = line(messages.get("ReadyMemoType"), &[description]);
                }
                let mut lines = Vec::new();
                for item in &wizard.components.items {
                    if item.state != State::Unchecked {
                        let indent = "   ".repeat(item.level.into());
                        lines.push(format!("{indent}{}", item.caption));
                    }
                }
                if !lines.is_empty() {
                    texts[3] = line(messages.get("ReadyMemoComponents"), &lines);
                }
            }
            if !setup.icons.is_empty()
                && !wizard.no_icons
                && (options.contains(HeaderOptions::ALWAYS_SHOW_GROUP_ON_READY_PAGE)
                    || !wizard.is_group_page_disabled)
            {
                texts[4] = line(messages.get("ReadyMemoGroup"), &[wizard.group.clone()]);
            }
            let lines = self.task_lines()?;
            if !lines.is_empty() {
                texts[5] = line(messages.get("ReadyMemoTasks"), &lines);
            }
            if self.has_event("UpdateReadyMemo") {
                let mut arguments = vec![SPACE.into(), NEW_LINE.into()];
                arguments.extend(texts.iter().map(|text| text.as_str().into()));
                match self.run_string_event("UpdateReadyMemo", &mut arguments, "") {
                    Ok(text) => self.wizard.ready_memo = text,
                    Err(error) => self.show_error(&error),
                }
            } else {
                let texts: Vec<String> =
                    texts.into_iter().filter(|text| !text.is_empty()).collect();
                self.wizard.ready_memo = texts.join("\r\n\r\n");
                if !texts.is_empty() {
                    self.wizard.ready_memo.push_str("\r\n");
                }
            }
        }
        let label = match self.wizard.ready_memo.is_empty() {
            true => "ReadyLabel2b",
            false => "ReadyLabel2a",
        };
        self.wizard.ready_label = self.messages.get(label).to_owned();
        let mut forms = self.ui.change();
        forms.shown.ready_label = None;
        forms.shown.shows_ready_memo = None;
        Ok(())
    }

    /// The selected tasks below their groups, as the last page before the installation lists them.
    fn task_lines(&mut self) -> Result<Vec<String>> {
        let setup = self.setup.clone();
        let mut lines = Vec::new();
        let mut last_group = String::new();
        for item in self.wizard.tasks.items.clone() {
            let (Some(index), true) = (item.entry, item.state != State::Unchecked) else {
                continue;
            };
            let entry = &setup.tasks[index];
            let group = self.expand(&entry.group_description)?;
            if entry.level == 0 && group != last_group {
                if !group.is_empty() {
                    lines.push(without_accelerator(&group));
                }
                last_group = group;
            }
            let level = usize::from(entry.level) + usize::from(!last_group.is_empty());
            let caption = without_accelerator(&item.caption);
            lines.push(format!("{}{caption}", "   ".repeat(level)));
        }
        Ok(lines)
    }

    /// Whether a page is not shown.
    pub fn skips(&mut self, id: PageId) -> bool {
        let wizard = &self.wizard;
        if id == PageId::READY && !wizard.is_visible {
            return false;
        }
        let setup = &self.setup;
        let options = setup.header.options;
        let has = |option| options.contains(option);
        let skips = wizard.page(id).is_none_or(|page| page.always_skip)
            || match id {
                PageId::WELCOME => has(HeaderOptions::DISABLE_WELCOME_PAGE),
                PageId::LICENSE => self.license_text().is_empty() || self.mode != Mode::Normal,
                PageId::PASSWORD => !wizard.needs_password,
                PageId::INFO_BEFORE => self.info_before_text().is_empty(),
                PageId::USER_INFO => !has(HeaderOptions::USER_INFO_PAGE),
                PageId::SELECT_DIR => {
                    wizard.is_dir_page_disabled || !has(HeaderOptions::CREATE_APP_DIR)
                }
                PageId::SELECT_COMPONENTS => setup.components.is_empty(),
                PageId::SELECT_PROGRAM_GROUP => {
                    wizard.is_group_page_disabled || setup.icons.is_empty()
                }
                PageId::SELECT_TASKS => wizard.tasks.items.is_empty(),
                PageId::READY => has(HeaderOptions::DISABLE_READY_PAGE),
                PageId::PREPARING => true,
                PageId::INFO_AFTER => self.info_after_text().is_empty(),
                PageId::FINISHED => {
                    has(HeaderOptions::DISABLE_FINISHED_PAGE)
                        && !(self.needs_restart && !self.parameters.no_restart)
                }
                _ => false,
            };
        if skips {
            return true;
        }
        self.asks_to_skip(id).unwrap_or_else(|error| {
            self.show_error(&error);
            false
        })
    }

    fn asks_to_skip(&mut self, id: PageId) -> Result<bool> {
        Ok(self.ask_page(id, "onshouldskippage")?.unwrap_or_default()
            || self.run_boolean_event("ShouldSkipPage", &[id.0.into()], true, false)?)
    }

    fn previous_page(&mut self) -> Option<PageId> {
        let current = self.wizard.index(self.wizard.current)?;
        for index in (0..current).rev() {
            let id = self.wizard.pages[index].id;
            if id == PageId::INSTALLING {
                return None;
            }
            if !self.skips(id) {
                return Some(id);
            }
        }
        None
    }

    /// Decides which buttons the current page has.
    pub fn update_buttons(&mut self) {
        let id = self.wizard.current;
        self.ui.change().shown.buttons = Default::default();
        if self.wizard.page(id).is_some_and(|page| page.no_buttons) {
            self.wizard.back_button.is_visible = false;
            self.wizard.next_button.is_visible = false;
            self.wizard.cancel_button.is_visible = false;
            return;
        }
        let is_installing = id == PageId::INSTALLING;
        let has_previous = !is_installing && self.previous_page().is_some();
        let can_cancel = self.can_cancel_installation();
        // Asking the script about the pages may have brought both sides together.
        self.ui.change().shown.buttons = Default::default();
        let wizard = &mut self.wizard;
        let preparing = &wizard.preparing;
        let waits_for_restart = id == PageId::PREPARING && preparing.needs_restart;
        let is_next_enabled = match id {
            PageId::LICENSE => wizard.is_license_accepted,
            PageId::PREPARING => preparing.failure.is_empty() || preparing.needs_restart,
            _ => true,
        };
        let is_before_end = wizard.index(id) <= wizard.index(PageId::INSTALLING);
        wizard.back_button.is_visible = has_previous;
        wizard.back_button.is_enabled = true;
        wizard.next_button.is_visible = !is_installing;
        wizard.next_button.is_enabled = is_next_enabled;
        wizard.cancel_button.is_visible = is_before_end && !waits_for_restart;
        wizard.cancel_button.is_enabled = !is_installing || can_cancel;
    }

    /// Whether the user may cancel while files are installed.
    pub fn can_cancel_installation(&self) -> bool {
        self.setup
            .header
            .options
            .contains(HeaderOptions::ALLOW_CANCEL_DURING_INSTALL)
            && !self.parameters.no_cancel
    }

    /// Shows a page.
    pub fn show_page(&mut self, id: PageId) {
        self.wizard.current = id;
        self.ui.change().shown.page = None;
        self.update_buttons();
        let next = match id {
            PageId::READY => "ButtonInstall",
            PageId::FINISHED => "ButtonFinish",
            PageId::PREPARING if self.wizard.preparing.needs_restart => "ButtonFinish",
            _ => "ButtonNext",
        };
        self.wizard.back_button.caption = self.messages.get("ButtonBack").to_owned();
        self.wizard.next_button.caption = self.messages.get(next).to_owned();
        self.wizard.cancel_button.caption = self.messages.get("ButtonCancel").to_owned();
        if id == PageId::USER_INFO {
            self.check_serial();
        }
        self.sync_wizard_form();
        if let Some((sender, proc)) = self.page_handler(id, "onactivate")
            && let Err(error) = self.call_handler(proc, &mut [Value::Object(sender)])
        {
            self.show_error(&error);
        }
        if let Err(error) = self.run_event("CurPageChanged", &[id.0.into()]) {
            self.show_error(&error);
        }
        self.publish();
    }

    /// Gives the state to the window.
    pub fn publish(&mut self) {
        self.sync_wizard_form();
        self.ui.show();
    }

    fn remember_user(&mut self) {
        let wizard = &self.app.wizard;
        self.app.choice.user_name = wizard.user_name.clone();
        self.app.choice.user_organization = wizard.user_organization.clone();
        self.app.choice.user_serial = wizard.user_serial.clone();
    }

    /// Asks the script about the serial number, and only then allows to go on.
    pub fn check_serial(&mut self) {
        let is_ok = if self.wizard.needs_serial && self.vm.is_some() {
            self.remember_user();
            let serial = self.wizard.user_serial.as_str().into();
            self.run_boolean_event("CheckSerial", &[serial], true, false)
                .unwrap_or_else(|error| {
                    self.show_error(&error);
                    false
                })
        } else {
            true
        };
        self.wizard.next_button.is_enabled = is_ok;
        self.ui.change().shown.buttons[1].is_enabled = None;
    }

    /// Checks a password, and keeps the key that belongs to it.
    pub fn check_password(&mut self, password: &str) -> Result<bool> {
        let key = self.encryption.unlock(password);
        let has_password = self.setup.header.options.contains(HeaderOptions::PASSWORD);
        let is_ok = has_password && key.is_some()
            || self.run_boolean_event("CheckPassword", &[password.into()], true, false)?;
        if is_ok {
            self.wizard.needs_password = false;
            if self.encryption.usage == EncryptionUse::Files {
                self.key = Some(self.encryption.derive_key(password));
            }
        }
        Ok(is_ok)
    }

    fn leave_password_page(&mut self) -> Result<bool> {
        let start = std::time::Instant::now();
        let password = self.wizard.password.clone();
        let is_ok = self.check_password(&password)?;
        if is_ok || self.wizard.is_visible {
            self.wizard.password.clear();
        }
        if !is_ok {
            // Trying many passwords must take a while.
            let rest = 750_u64.saturating_sub(start.elapsed().as_millis() as u64);
            if self.wizard.is_visible {
                setup_win::messages::sleep(rest as u32);
            }
            self.message_error("IncorrectPassword", &[]);
        }
        Ok(is_ok)
    }

    fn leave_user_info_page(&mut self) -> bool {
        let trim = |text: &str| iss::text::trim(text).to_owned();
        self.wizard.user_name = trim(&self.wizard.user_name);
        self.wizard.user_organization = trim(&self.wizard.user_organization);
        if self.wizard.user_name.is_empty() && self.mode == Mode::Normal {
            self.message_error("UserInfoNameRequired", &[]);
            return false;
        }
        self.remember_user();
        true
    }

    /// Asks whether to go on without enough space.
    fn has_space(&mut self, dir: &str, needed: i64) -> bool {
        let Some((free, _)) = nearest_disk_space(dir) else {
            return true;
        };
        if free as i64 >= needed {
            return true;
        }
        let text = self.messages.format(
            "DiskSpaceWarning",
            &[&kilobytes(needed), &kilobytes(free as i64)],
        );
        self.confirms(
            &text,
            "DiskSpaceWarningTitle",
            Buttons::YES_NO.with_default(2),
        )
    }

    fn leave_dir_page(&mut self) -> bool {
        if !self.validate_dir() {
            return false;
        }
        let dir = self.wizard.dir.clone();
        if self.mode == Mode::Normal {
            if !self.has_space(&dir, self.sizes.minimum) {
                return false;
            }
            let header = &self.setup.header;
            let options = header.options;
            let warns = match header.dir_exists_warning {
                DirExistsWarning::Yes => true,
                DirExistsWarning::Auto => dir != self.wizard.previous.dir,
                DirExistsWarning::No => false,
            };
            let exists = files::dir_exists(&dir);
            if warns && exists {
                let text = self.messages.format("DirExists", &[&dir]);
                if !self.confirms(&text, "DirExistsTitle", Buttons::YES_NO) {
                    return false;
                }
            }
            if options.contains(HeaderOptions::ENABLE_DIR_DOESNT_EXIST_WARNING) && !exists {
                let text = self.messages.format("DirDoesntExist", &[&dir]);
                if !self.confirms(&text, "DirDoesntExistTitle", Buttons::YES_NO) {
                    return false;
                }
            }
        }
        self.choice.dir = dir;
        true
    }

    fn leave_components_page(&mut self) -> Result<bool> {
        if self.mode != Mode::Normal {
            return Ok(true);
        }
        let dir = self.wizard.dir.clone();
        if !self.has_space(&dir, self.sizes.selected) {
            return Ok(false);
        }
        let setup = self.setup.clone();
        let mut staying = Vec::new();
        for (index, entry) in setup.components.iter().enumerate() {
            let is_silent = ComponentOptions::DISABLE_NO_UNINSTALL_WARNING;
            if !self.wizard.components.is_checked(index)
                && !entry.options.contains(is_silent)
                && contains(&self.wizard.previous.components, &entry.name)
            {
                staying.push(self.expand(&entry.description)?);
            }
        }
        if staying.is_empty() {
            return Ok(true);
        }
        let text = self
            .messages
            .format("NoUninstallWarning", &[&staying.join("\r")]);
        Ok(self.confirms(&text, "NoUninstallWarningTitle", Buttons::YES_NO))
    }

    fn leave_group_page(&mut self) -> bool {
        let is_ok = self.validate_group();
        if is_ok {
            self.choice.group = self.wizard.group.clone();
        }
        is_ok
    }

    /// Checks the directory, after cleaning its name.
    pub fn validate_dir(&mut self) -> bool {
        self.wizard.dir = tidy_dir(&self.wizard.dir);
        let dir = self.wizard.dir.clone();
        let options = self.setup.header.options;
        self.validate_directory(
            &dir,
            options.contains(HeaderOptions::ALLOW_UNC_PATH),
            options.contains(HeaderOptions::ALLOW_ROOT_DIRECTORY),
            options.contains(HeaderOptions::ALLOW_NETWORK_DRIVE),
        )
    }

    /// Checks the name of a directory, and says what is wrong with it.
    pub fn validate_directory(
        &mut self,
        dir: &str,
        allows_unc: bool,
        allows_root: bool,
        allows_network_drive: bool,
    ) -> bool {
        const MAX_PARTS: usize = 40;
        let units: Vec<char> = dir.chars().collect();
        let is_unc = dir.starts_with(r"\\");
        let is_invalid = if is_unc {
            // There is a share behind the name of the computer.
            dir[2..].find('\\').is_none_or(|at| at == 0)
        } else {
            units.len() < if allows_root { 3 } else { 4 }
                || !units[0].is_ascii_alphabetic()
                || units[1..3] != [':', '\\']
        };
        let mut show = |name: &str, arguments: &[&str]| {
            self.message_error(name, arguments);
            false
        };
        if dir.encode_utf16().count() > 240 {
            return show("DirNameTooLong", &[]);
        }
        if is_unc && !allows_unc {
            return show("CannotInstallToUNCPath", &[]);
        }
        if is_invalid {
            return show("InvalidPath", &[]);
        }
        if dir[2..].contains(|c| BAD_DIR_CHARS.contains(c)) {
            return show("BadDirName32", &[&spaced(BAD_DIR_CHARS)]);
        }
        if path::has_invalid_characters(dir, true) {
            return show("InvalidDirName", &[]);
        }
        let parts = dir[path::drive(dir).len()..].matches('\\').count();
        if parts > MAX_PARTS {
            self.log(format!(
                "Folder path has too many components after the drive part ({parts}). Limit is {MAX_PARTS}."
            ));
            self.message_error("DirNameTooLong", &[]);
            return false;
        }
        let root = path::add_backslash(path::drive(dir));
        let root = path::remove_backslash_unless_root(&root).to_owned();
        // The drives of a user are not connected yet in a process with more rights.
        files::reconnect(&root);
        if !files::dir_exists(&root) {
            self.message_error("InvalidDrive", &[]);
            return false;
        }
        if !is_unc && !allows_network_drive && files::is_network_drive(&root) {
            self.message_error("CannotInstallToNetworkDrive", &[]);
            return false;
        }
        true
    }

    /// Checks the folder in the Start menu, after cleaning its name.
    pub fn validate_group(&mut self) -> bool {
        if self.wizard.no_icons {
            return true;
        }
        let group = tidy_group(&self.wizard.group);
        self.wizard.group = group.clone();
        if group.encode_utf16().count() > 120 {
            self.message_error("GroupNameTooLong", &[]);
        } else if group.is_empty() {
            self.message_error("MustEnterGroupName", &[]);
        } else if group.contains(|c| BAD_DIR_CHARS.contains(c)) {
            self.message_error("BadGroupName", &[&spaced(BAD_DIR_CHARS)]);
        } else if path::has_invalid_characters(&group, false) {
            self.message_error("InvalidGroupName", &[]);
        } else {
            return true;
        }
        false
    }

    /// Finds out whether the installation can start. Returns why not.
    fn prepare(&mut self) -> Result<()> {
        self.wizard.preparing = Preparing {
            accepts: self.wizard.preparing.accepts,
            ..Preparing::default()
        };
        let (components, tasks) = (self.selected_components().0, self.selected_tasks().0);
        self.choice.components = components;
        self.choice.tasks = tasks;
        let mut failure = String::new();
        let mut needs_restart = false;
        if let Err(error) = self.download_archives() {
            failure = error.sentence();
        } else if !self.is_previous_install_completed()? {
            failure = self.message("PreviousInstallNotCompleted");
            needs_restart = true;
        } else if self.has_event("PrepareToInstall") {
            self.show_page(PageId::PREPARING);
            self.wizard.back_button.is_visible = false;
            self.wizard.next_button.is_visible = false;
            self.wizard.cancel_button.is_enabled = false;
            self.show_silent_window();
            let mut arguments = [false.into()];
            self.processes_messages = true;
            let result = self.run_string_event("PrepareToInstall", &mut arguments, "");
            self.processes_messages = false;
            self.update_buttons();
            failure = result?;
            needs_restart = !failure.is_empty() && arguments[0].as_bool().unwrap_or_default();
        }
        if !failure.is_empty() {
            let end = match needs_restart {
                true => self.message("PrepareToInstallNeedsRestart"),
                false => self.messages.get("CannotContinue").to_owned(),
            };
            self.wizard.preparing.label = format!("{failure}\r\n\r\n\r\n{end}");
        }
        self.wizard.preparing.failure = failure;
        self.wizard.preparing.needs_restart = needs_restart;
        Ok(())
    }

    /// Shows the window of a silent installation, which only has the progress.
    fn show_silent_window(&mut self) {
        self.show_wizard(self.wizard.is_visible || self.mode == Mode::Silent);
    }

    /// Goes through the page that prepares the installation. Returns whether to stop on it.
    fn stops_at_preparing(&mut self) -> Result<bool> {
        self.prepare()?;
        let preparing = self.wizard.preparing.clone();
        if !preparing.failure.is_empty() {
            self.log(format!("PrepareToInstall failed: {}", preparing.failure));
            self.log(format!(
                "Need to restart Windows? {}",
                yes_no(preparing.needs_restart)
            ));
            return Ok(true);
        }
        if !self.has_session() {
            return Ok(false);
        }
        self.show_page(PageId::PREPARING);
        self.wizard.back_button.is_visible = false;
        self.wizard.next_button.is_visible = false;
        self.show_silent_window();
        self.find_applications();
        let found = self.applications.found.join(NEW_LINE);
        if !found.is_empty() {
            let label = match self.applications.restarts {
                true => "ApplicationsFound2",
                false => "ApplicationsFound",
            };
            self.wizard.preparing.label = self.messages.get(label).to_owned();
        }
        let stops = !found.is_empty();
        self.wizard.preparing.programs = found;
        self.update_buttons();
        Ok(stops)
    }

    /// Does what the Next button does.
    pub fn next(&mut self) -> Result<()> {
        let current = self.wizard.current;
        let may_leave = match current {
            PageId::INSTALLING => false,
            PageId::LICENSE => self.wizard.is_license_accepted,
            PageId::PASSWORD => self.leave_password_page()?,
            PageId::USER_INFO => self.leave_user_info_page(),
            PageId::SELECT_DIR => self.leave_dir_page(),
            PageId::SELECT_COMPONENTS => self.leave_components_page()?,
            PageId::SELECT_PROGRAM_GROUP => self.leave_group_page(),
            _ => true,
        };
        if !may_leave
            || !self.leave_custom_page(current)?
            || !self.ask_page(current, "onnextbuttonclick")?.unwrap_or(true)
            || !self.run_boolean_event("NextButtonClick", &[current.0.into()], false, true)?
        {
            self.publish();
            return Ok(());
        }
        // The script may have shown another page.
        let mut id = self.wizard.current;
        let mut index = self.wizard.index(id).unwrap_or_default();
        loop {
            let root = |text: &str| path::remove_backslash_unless_root(text).to_owned();
            match id {
                // The script may skip these pages, and still asks for what is on them.
                PageId::USER_INFO => self.remember_user(),
                PageId::SELECT_DIR => self.choice.dir = root(&self.wizard.dir),
                PageId::SELECT_PROGRAM_GROUP => self.choice.group = root(&self.wizard.group),
                PageId::PREPARING if !self.wizard.preparing.failure.is_empty() => {
                    self.wizard.is_done = true;
                    self.finish(true);
                    return Ok(());
                }
                PageId::FINISHED => {
                    self.wizard.is_done = true;
                    self.finish(false);
                    return Ok(());
                }
                _ => {}
            }
            index += 1;
            let pages = &self.wizard.pages;
            id = match pages.get(index) {
                Some(page) => page.id,
                None => {
                    return Err(crate::string_list::index_error(
                        "TList",
                        index as i64,
                        pages.len(),
                    )
                    .into());
                }
            };
            match id {
                PageId::SELECT_TASKS => self.create_tasks()?,
                PageId::READY => self.update_ready_page()?,
                PageId::PREPARING if self.stops_at_preparing()? => break,
                PageId::INSTALLING => {
                    self.show_page(id);
                    if !self.start_install() {
                        self.wizard.is_done = true;
                        return Ok(());
                    }
                    continue;
                }
                _ => {}
            }
            if !self.skips(id) {
                break;
            }
        }
        self.show_page(id);
        Ok(())
    }

    /// Does what the Back button does.
    pub fn back(&mut self) -> Result<()> {
        let current = self.wizard.current;
        if current != PageId::INSTALLING
            && self.ask_page(current, "onbackbuttonclick")?.unwrap_or(true)
            && self.run_boolean_event("BackButtonClick", &[current.0.into()], false, true)?
            && let Some(previous) = self.previous_page()
        {
            self.show_page(previous);
        }
        Ok(())
    }

    /// Asks the script and the user whether to stop. `confirms` is whether the user is asked at all.
    pub fn confirm_cancel(&mut self, confirms: bool) -> Result<bool> {
        let id = self.wizard.current;
        let mut arguments = [Value::None, true.into(), confirms.into()];
        if let Some((sender, proc)) = self.page_handler(id, "oncancelbuttonclick") {
            arguments[0] = Value::Object(sender);
            self.call_handler(proc, &mut arguments)?;
            if !arguments[1].as_bool().unwrap_or(true) {
                return Ok(false);
            }
        }
        arguments[0] = id.0.into();
        self.run_event_mut("CancelButtonClick", &mut arguments)?;
        let [_, cancels, confirms] = &arguments;
        if !cancels.as_bool().unwrap_or(true) {
            return Ok(false);
        }
        if !confirms.as_bool().unwrap_or(true) {
            return Ok(true);
        }
        let messages = self.messages.clone();
        let answer = self.message_box(
            messages.get("ExitSetupMessage"),
            messages.get("ExitSetupTitle"),
            BoxKind::Confirmation,
            Buttons::YES_NO.with_default(2),
            None,
        );
        Ok(answer == Answer::YES)
    }

    /// Tells what this program is, and what it comes from.
    pub(crate) fn show_about(&mut self) {
        let messages = self.messages.clone();
        let mut text = [
            concat!("NSH Setup version ", env!("CARGO_PKG_VERSION")),
            "",
            "Based on Inno Setup",
            "Copyright \u{a9} 1997-2026 Jordan Russell",
            "Portions Copyright \u{a9} 2000-2026 Martijn Laan",
            "All rights reserved.",
            "",
            "Inno Setup home page:",
            "https://www.innosetup.com/",
        ]
        .join("\r\n");
        for note in ["AboutSetupNote", "TranslatorNote"].map(|name| messages.get(name)) {
            if !note.is_empty() {
                text += &format!("\r\n\r\n{note}");
            }
        }
        let title = messages.get("AboutSetupTitle");
        self.message_box(&text, title, BoxKind::Information, Buttons::OK, None);
    }

    /// Whether a user could click the Cancel button. Nobody can in a very silent installation, which has no window, and
    /// while a form of the script is modal.
    fn can_click_cancel(&self) -> bool {
        let forms = self.ui.get();
        forms.modals.is_empty()
            && forms.wizard.as_ref().is_some_and(|form| {
                forms.tree[form.form].is_visible && forms.tree.can_focus(form.cancel_button)
            })
    }

    /// Does what the Cancel button does. While files are installed, `process_events` stops the installation then.
    pub fn cancel(&mut self) -> Result<()> {
        if self.wizard.step == Step::Install {
            if self.can_click_cancel()
                && self.can_cancel_installation()
                && self.confirm_cancel(true)?
            {
                self.cancelled = true;
            }
            return Ok(());
        }
        if self.wizard.step != Step::PreInstall || !self.wizard.cancel_button.is_enabled {
            return Ok(());
        }
        let is_preparing = self.wizard.current == PageId::PREPARING;
        let has_failed = !self.wizard.preparing.failure.is_empty();
        if self.confirm_cancel(!is_preparing || !has_failed)? {
            self.exit_code = if is_preparing { 7 } else { 2 };
            self.wizard.is_done = true;
        }
        Ok(())
    }

    /// Presses the Next button, whose handler a script may have changed.
    fn click_next(&mut self) -> Result<()> {
        let button = self.ui.get().wizard.as_ref().map(|form| form.next_button);
        match button {
            Some(button) => self.fire(button, "onclick"),
            None => self.next(),
        }
    }

    /// Goes to the first page that is shown.
    pub fn open_first_page(&mut self) -> Result<()> {
        self.show_page(PageId::WELCOME);
        while self.skips(self.wizard.current)
            && self.wizard.next_button.is_visible
            && self.wizard.next_button.is_enabled
            && !self.wizard.is_done
        {
            let before = self.wizard.current;
            // The page before the installation is always shown.
            if before == PageId::READY {
                break;
            }
            self.click_next()?;
            if self.wizard.current == before {
                break;
            }
        }
        Ok(())
    }

    /// Goes through all pages of a silent installation.
    pub fn go_through_pages(&mut self) -> Result<()> {
        self.show_page(PageId::WELCOME);
        while !self.wizard.is_done {
            let current = self.wizard.current;
            let preparing = self.wizard.preparing.clone();
            if current == PageId::PREPARING
                && !preparing.failure.is_empty()
                && (!preparing.needs_restart || self.parameters.no_restart)
            {
                self.message_box(
                    &preparing.failure,
                    "",
                    BoxKind::CriticalError,
                    Buttons::OK,
                    Some(Answer::OK),
                );
                self.exit_code = if preparing.needs_restart { 8 } else { 7 };
                return Err(Error::Abort);
            }
            let next = &self.wizard.next_button;
            if next.is_visible && next.is_enabled {
                match self.click_next() {
                    // What happens after the installation must not end the program.
                    Err(error) if self.wizard.step > Step::Install => self.show_error(&error),
                    result => result?,
                }
            }
            if self.wizard.is_done || self.wizard.current != current {
                continue;
            }
            if self.wizard.step <= Step::Install {
                self.log("Failed to proceed to next wizard page; aborting.");
                return Err(Error::Abort);
            }
            self.log("Failed to proceed to next wizard page; showing wizard.");
            self.show_wizard(true);
            break;
        }
        Ok(())
    }

    /// Fills the list of programs on the last page.
    pub(crate) fn create_run_list(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let mut list = CheckList::default();
        for (index, entry) in setup.run.iter().enumerate() {
            if !entry.options.contains(RunOptions::POST_INSTALL)
                || !self.should_process_run(entry)?
            {
                continue;
            }
            let caption = if entry.description.is_empty() {
                let message = match entry.options.contains(RunOptions::SHELL_EXEC) {
                    true => "RunEntryShellExec",
                    false => "RunEntryExec",
                };
                self.expand(&entry.filename)
                    .map(|file| self.messages.format(message, &[path::name(&file)]))
            } else {
                self.expand(&entry.description)
            };
            let caption = caption.unwrap_or_else(|error| {
                self.show_error(&error);
                "[Error]".to_owned()
            });
            list.add(Item {
                caption,
                state: match entry.options.contains(RunOptions::UNCHECKED) {
                    true => State::Unchecked,
                    false => State::Checked,
                },
                is_enabled: true,
                has_internal_children: true,
                follows_parent: true,
                entry: Some(index),
                ..Item::default()
            });
        }
        self.wizard.run_list = list;
        Ok(())
    }

    /// The license that the user must accept, as RTF or plain text.
    pub fn license_text(&self) -> &[u8] {
        self.language_text(
            |language| &language.license_text,
            |header| &header.license_text,
        )
    }

    /// The text before the first question.
    pub fn info_before_text(&self) -> &[u8] {
        self.language_text(
            |language| &language.info_before_text,
            |header| &header.info_before_text,
        )
    }

    /// The text after the installation.
    pub fn info_after_text(&self) -> &[u8] {
        self.language_text(
            |language| &language.info_after_text,
            |header| &header.info_after_text,
        )
    }

    fn language_text(
        &self,
        own: impl Fn(&setup_format::model::Language) -> &Vec<u8>,
        common: impl Fn(&setup_format::model::Header) -> &Vec<u8>,
    ) -> &[u8] {
        self.setup
            .languages
            .get(self.language)
            .map(own)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| common(&self.setup.header))
    }
}

/// Checks or unchecks an item whose name is in one of the lists.
fn select(
    list: &mut CheckList,
    item: usize,
    name: &str,
    checked: &[String],
    unchecked: &[String],
    allows_children: bool,
) {
    if allows_children && contains(checked, &format!("*{name}")) {
        list.change(item, Operation::CheckWithChildren);
    } else if contains(checked, name) {
        list.set_checked(item, true);
    } else if contains(checked, &format!("!{name}")) || contains(unchecked, name) {
        list.set_checked(item, false);
    }
}

/// The names of the checked entries, and of the others.
fn split(list: &CheckList, name: impl Fn(usize) -> String) -> (Vec<String>, Vec<String>) {
    let (mut checked, mut unchecked) = (Vec::new(), Vec::new());
    for item in &list.items {
        if let Some(entry) = item.entry {
            match item.state {
                State::Unchecked => unchecked.push(name(entry)),
                _ => checked.push(name(entry)),
            }
        }
    }
    (checked, unchecked)
}

/// Removes the marks of keyboard shortcuts.
pub(crate) fn without_accelerator(text: &str) -> String {
    let mut out = String::new();
    let mut characters = text.chars().peekable();
    while let Some(c) = characters.next() {
        // Two marks are one character.
        if c == '&' && characters.next_if_eq(&'&').is_none() {
            continue;
        }
        out.push(c);
    }
    out
}

/// The free and total bytes at a directory, or at the first one above it that exists.
fn nearest_disk_space(dir: &str) -> Option<(u64, u64)> {
    let mut dir = path::remove_backslash_unless_root(dir).to_owned();
    loop {
        if files::dir_exists(&dir)
            && let Some(space) = files::disk_space(&path::add_backslash(&dir))
        {
            return Some(space);
        }
        let parent = path::dir(&dir).to_owned();
        if parent == dir || parent.is_empty() {
            return None;
        }
        dir = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_names() {
        assert_eq!(
            tidy_dir(r" C:\Program Files\My App\ \"),
            r"C:\Program Files\My App"
        );
        assert_eq!(tidy_dir(r"C:\"), r"C:\");
        assert_eq!(tidy_group(r"\ \My App\ \"), "My App");
        assert_eq!(without_accelerator("&Save && close"), "Save & close");
    }

    #[test]
    fn hides_children_of_hidden_entries() {
        let mut tree = Tree::default();
        let mut shows = |level, name, fits| tree.shows(level, name, || Ok(fits)).unwrap();
        assert!(shows(0, "foo", true));
        assert!(!shows(1, r"foo\a", false));
        assert!(!shows(0, "foo", false));
        assert!(!shows(1, r"foo\b", true));
        assert!(shows(0, "bar", true));
        assert!(!shows(0, "bar", false));
        assert!(shows(1, r"bar\a", true));
    }
}
