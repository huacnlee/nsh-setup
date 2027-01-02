// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The choice of a folder, on a drive or in the Start menu.

use setup_forms::{
    Data, DiskForm, Folder, FolderForm, Folders, Id, Input, LanguageForm, SharedFileForm,
    modal_result,
};
use setup_win::{
    dialogs::{self, Answer, Buttons, Kind as BoxKind},
    files, shell,
};

use crate::{
    app::App,
    forms::{Forms, Named, SharedForms, WindowsMetrics},
    messages::Messages,
    path,
    ui::Question,
};

/// Which folders there are.
#[derive(Debug)]
pub(crate) enum Source {
    /// Those on all drives.
    Drives,
    /// Those in the Start menu.
    StartMenu {
        /// The folders of the user, and of all users.
        roots: Vec<String>,
        /// Those that start programs with Windows, which are not shown.
        startups: Vec<String>,
    },
}

/// Whether a folder is shown.
fn is_listed(found: &files::Found) -> bool {
    found.attributes.is_directory()
        && !found.attributes.is_hidden()
        && !matches!(found.name.as_str(), "." | "..")
}

fn has_folders(directory: &str) -> bool {
    files::find(&path::combine(directory, "*")).any(|found| is_listed(&found))
}

impl Source {
    /// The folders of the Start menu, without those that start programs with Windows.
    pub(crate) fn start_menu() -> Self {
        const PROGRAMS: [i32; 2] = [0x02, 0x17];
        const STARTUP: [i32; 2] = [0x07, 0x18];
        Self::StartMenu {
            roots: PROGRAMS.into_iter().filter_map(shell::folder).collect(),
            startups: STARTUP.into_iter().filter_map(shell::folder).collect(),
        }
    }

    fn roots(&self) -> Vec<Folder> {
        match self {
            Self::Drives => files::drives()
                .into_iter()
                .map(|root| Folder {
                    name: shell::display_name(&root)
                        .unwrap_or_else(|| path::remove_backslash(&root).to_owned()),
                    path: root,
                    // A drive without a disk would take long to look at.
                    has_children: true,
                    ..Folder::default()
                })
                .collect(),
            Self::StartMenu { roots, .. } => {
                let Some(first) = roots.first() else {
                    return Vec::new();
                };
                let name = shell::display_name(first);
                vec![Folder {
                    name: name.unwrap_or_else(|| path::name(first).to_owned()),
                    has_children: true,
                    ..Folder::default()
                }]
            }
        }
    }

    /// The directories that a folder stands for.
    fn directories(&self, folder: &str) -> Vec<String> {
        match self {
            Self::Drives => vec![folder.to_owned()],
            Self::StartMenu { roots, .. } if folder.is_empty() => roots.clone(),
            Self::StartMenu { roots, .. } => roots
                .iter()
                .map(|root| path::combine(root, folder))
                .collect(),
        }
    }

    /// The folders in one, in the order of their names. Returns nothing when its drive cannot be read.
    fn children(&self, folder: &str) -> Option<Vec<Folder>> {
        if matches!(self, Self::Drives) && folder.len() == 3 {
            files::reconnect(folder);
            if !files::dir_exists(folder) {
                return None;
            }
        }
        let hidden: &[String] = match self {
            Self::Drives => &[],
            Self::StartMenu { startups, .. } => startups,
        };
        let mut found: Vec<Folder> = Vec::new();
        for directory in self.directories(folder) {
            for entry in files::find(&path::combine(&directory, "*")) {
                let full = path::combine(&directory, &entry.name);
                let is_known = found
                    .iter()
                    .any(|other| path::same(path::name(&other.path), &entry.name));
                if !is_listed(&entry) || is_known || hidden.iter().any(|dir| path::same(dir, &full))
                {
                    continue;
                }
                let own = path::combine(folder, &entry.name);
                found.push(Folder {
                    name: shell::display_name(&full).unwrap_or(entry.name),
                    has_children: self.directories(&own).iter().any(|dir| has_folders(dir)),
                    path: own,
                    ..Folder::default()
                });
            }
        }
        found.sort_by_key(|folder| folder.name.to_lowercase());
        Some(found)
    }
}

/// The tree of folders in a window.
#[derive(Debug)]
pub(crate) struct Browser {
    pub source: Source,
    pub tree: Id,
}

impl Browser {
    pub(crate) fn folders<'a>(&self, forms: &'a mut Forms) -> &'a mut Folders {
        match &mut forms.tree[self.tree].data {
            Data::Folders(folders) => folders,
            _ => unreachable!("the control is a tree of folders"),
        }
    }

    /// Fills the tree for the first time.
    pub(crate) fn fill(&self, folders: &mut Folders) {
        folders.items = self.source.roots();
        folders.selected = None;
        folders.renamed = None;
        if matches!(self.source, Source::StartMenu { .. }) && !folders.items.is_empty() {
            self.open(folders, 0);
        }
    }

    /// Shows the folders in one. Returns false when they cannot be read.
    pub(crate) fn open(&self, folders: &mut Folders, index: usize) -> bool {
        let is_known = folders.items.iter().any(|item| item.parent == Some(index));
        if !is_known {
            let Some(children) = self.source.children(&folders.items[index].path) else {
                folders.items[index].has_children = false;
                return false;
            };
            folders.items[index].has_children = !children.is_empty();
            folders
                .items
                .extend(children.into_iter().map(|child| Folder {
                    parent: Some(index),
                    ..child
                }));
        }
        folders.items[index].is_expanded = folders.items[index].has_children;
        true
    }

    fn find(folders: &Folders, parent: Option<usize>, name: &str) -> Option<usize> {
        folders
            .items
            .iter()
            .position(|item| item.parent == parent && path::same(path::name(&item.path), name))
    }

    fn add_new(folders: &mut Folders, parent: usize, name: &str) -> usize {
        folders.items[parent].has_children = true;
        folders.items[parent].is_expanded = true;
        folders.items.push(Folder {
            parent: Some(parent),
            name: name.to_owned(),
            path: path::combine(&folders.items[parent].path, name),
            is_new: true,
            ..Folder::default()
        });
        folders.items.len() - 1
    }

    /// Selects a directory. `creates` is whether there are folders for the parts that do not exist, too.
    pub(crate) fn go_to(&self, folders: &mut Folders, directory: &str, creates: bool) {
        folders.selected = None;
        folders.renamed = None;
        let (mut current, rest) = match self.source {
            Source::Drives => {
                let Some((root, rest)) = directory.split_at_checked(3) else {
                    return;
                };
                let same = |item: &Folder| item.parent.is_none() && path::same(&item.path, root);
                match folders.items.iter().position(same) {
                    Some(root) => (root, rest),
                    None => return,
                }
            }
            Source::StartMenu { .. } => match folders.items.is_empty() {
                true => return,
                false => (0, directory),
            },
        };
        self.open(folders, current);
        for name in rest.split('\\').filter(|name| !name.is_empty()) {
            if !folders.items[current].is_new && !self.open(folders, current) {
                break;
            }
            current = match Self::find(folders, Some(current), name) {
                Some(found) => found,
                None if creates => Self::add_new(folders, current, name),
                None => break,
            };
        }
        folders.selected = Some(current);
    }

    /// Adds a folder to the selected one, for the user to name.
    pub(crate) fn create(&self, folders: &mut Folders, name: &str) {
        let Some(mut parent) = folders.selected else {
            return;
        };
        // Of the new folders, only those stay that the next one lies in.
        let mut kept = vec![parent];
        while let Some(next) = folders.items[*kept.last().expect("there is one")].parent {
            kept.push(next);
        }
        let removes = |folders: &Folders, kept: &[usize]| {
            // The folders in another one come after it.
            let mut places = (0..folders.items.len()).rev();
            places.find(|index| folders.items[*index].is_new && !kept.contains(index))
        };
        while let Some(index) = removes(folders, &kept) {
            folders.remove(index);
            for kept in &mut kept {
                *kept -= usize::from(*kept > index);
            }
        }
        parent = kept[0];
        if !folders.items[parent].is_new && !self.open(folders, parent) {
            return;
        }
        let mut own = name.to_owned();
        let mut number = 1;
        while Self::find(folders, Some(parent), &own).is_some() {
            number += 1;
            own = format!("{name} ({number})");
        }
        let index = Self::add_new(folders, parent, &own);
        folders.selected = Some(index);
        folders.renamed = Some(index);
    }

    /// A new folder can itself contain new folders. Their parents always come first.
    pub(crate) fn rename(folders: &mut Folders, index: usize, name: String) {
        let Some(folder) = folders.items.get_mut(index).filter(|folder| folder.is_new) else {
            return;
        };
        folder.name = name;
        for i in index..folders.items.len() {
            let folder = &folders.items[i];
            if folder.is_new
                && let Some(parent) = folder.parent
            {
                folders.items[i].path = path::combine(&folders.items[parent].path, &folder.name);
            }
        }
    }
}

/// What to ask for a folder with.
pub(crate) struct Browse<'a> {
    /// Whether the name of the app is added to a folder.
    pub appends: bool,
    /// The name of a new folder.
    pub new_name: &'a str,
    /// The folder that is selected at first.
    pub path: &'a str,
    pub source: Source,
}

fn error_box(forms: &mut Forms, messages: &Messages, text: &str, right_to_left: bool) {
    let question = Question {
        instruction: "",
        text,
        caption: messages.get("SetupAppTitle"),
        kind: BoxKind::Error,
        buttons: Buttons::OK,
        labels: &[],
        verification: "",
        right_to_left,
        shield: Answer::FAILED,
    };
    forms.ask(&question);
}

impl App {
    pub(crate) fn browse(&mut self, browse: Browse<'_>) -> Option<String> {
        const BAD_CHARACTERS: &str = "\\/:*?\"<>|";
        let messages = self.messages.clone();
        let right_to_left = self.right_to_left;
        let is_start_menu = matches!(browse.source, Source::StartMenu { .. });
        let texts = Named {
            messages: &messages,
            expand: &|name| messages.get(name).to_owned(),
        };
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        let style = forms.style.clone();
        let form = FolderForm::new(
            &mut forms.tree,
            &style,
            &WindowsMetrics,
            &texts,
            is_start_menu,
        );
        let browser = Browser {
            source: browse.source,
            tree: form.folder_tree_view,
        };
        forms.tree[form.new_folder_button].is_visible =
            !browse.appends && !browse.new_name.is_empty();
        let first = match browse.appends {
            true if path::dir(browse.path) == browse.path => "",
            true => path::dir(browse.path),
            false => browse.path,
        };
        let folders = browser.folders(forms);
        browser.fill(folders);
        browser.go_to(folders, first, true);
        let has_directory = !folders.directory().is_empty();
        forms.tree.focus(match is_start_menu || has_directory {
            true => form.folder_tree_view,
            false => form.path_edit,
        });
        forms.tree.set_edit(form.path_edit, browse.path);

        let update = |forms: &mut Forms, sets_path: bool| {
            let directory = browser.folders(forms).directory().to_owned();
            if sets_path {
                let path = match browse.appends {
                    true => format!("{}{}", path::add_backslash(&directory), browse.new_name),
                    false => directory.clone(),
                };
                forms.tree.set_edit(form.path_edit, &path);
            }
            let has_path = !iss::text::trim(&forms.tree[form.path_edit].text).is_empty();
            forms.tree[form.ok_button].is_enabled = has_path;
            forms.tree[form.new_folder_button].is_enabled = is_start_menu || !directory.is_empty();
        };
        update(forms, false);
        let result = forms.show_modal(form.form, |forms, input| match input {
            Input::Select(id, _) if *id == browser.tree => update(forms, true),
            Input::Expand(id, index, is_open) if *id == browser.tree => {
                let folders = browser.folders(forms);
                if *index >= folders.items.len() {
                    return;
                }
                match is_open {
                    true => {
                        browser.open(folders, *index);
                    }
                    false => folders.items[*index].is_expanded = false,
                }
            }
            Input::Rename(id, index, name) if *id == browser.tree => {
                let name = iss::text::trim(name);
                let is_bad = name.contains(|letter| BAD_CHARACTERS.contains(letter));
                if is_bad || name.is_empty() || path::has_invalid_characters(name, false) {
                    let shown: Vec<String> = BAD_CHARACTERS.chars().map(String::from).collect();
                    let (bad, invalid) = match is_start_menu {
                        true => ("BadGroupName", "InvalidGroupName"),
                        false => ("BadDirName32", "InvalidDirName"),
                    };
                    let text = match is_bad {
                        true => messages.format(bad, &[&shown.join(" ")]),
                        false => messages.get(invalid).to_owned(),
                    };
                    error_box(forms, &messages, &text, right_to_left);
                    return;
                }
                Browser::rename(browser.folders(forms), *index, name.to_owned());
                update(forms, true);
            }
            Input::Click(id) if *id == form.new_folder_button => {
                browser.create(browser.folders(forms), browse.new_name);
                update(forms, true);
            }
            Input::Change(id, _) if *id == form.path_edit => update(forms, false),
            _ => {}
        });
        let path = iss::text::trim(&forms.tree[form.path_edit].text).to_owned();
        forms.close(form.form);
        (result == modal_result::OK).then_some(path)
    }

    fn name_of_new_folder(&self, default: &str) -> String {
        match iss::text::trim(path::name(path::remove_backslash_unless_root(default))) {
            "" => iss::text::trim(self.messages.get("NewFolderName")).to_owned(),
            name => name.to_owned(),
        }
    }

    /// Asks for the directory of the app.
    pub(crate) fn browse_dir(&mut self, appends: bool) {
        let name = self.name_of_new_folder(&self.wizard.default_dir);
        let path = crate::wizard::tidy_dir(&self.wizard.dir);
        if let Some(path) = self.browse(Browse {
            appends,
            new_name: &name,
            path: &path,
            source: Source::Drives,
        }) {
            self.wizard.dir = path;
        }
    }

    /// Asks for the folder in the Start menu.
    pub(crate) fn browse_group(&mut self, appends: bool) {
        let name = self.name_of_new_folder(&self.wizard.default_group);
        let path = crate::wizard::tidy_group(&self.wizard.group);
        if let Some(path) = self.browse(Browse {
            appends,
            new_name: &name,
            path: &path,
            source: Source::start_menu(),
        }) {
            self.wizard.group = path;
        }
    }
}

/// Asks for the directory with the file of another disk. Returns nothing when the user wants to end the installation.
pub(crate) fn select_disk(
    forms: &SharedForms,
    messages: &Messages,
    (number, filename, directory): (u32, &str, &str),
) -> Option<String> {
    let texts = Named {
        messages,
        expand: &|name| messages.get(name).to_owned(),
    };
    let mut forms = forms.change();
    let forms = &mut *forms;
    let (style, right_to_left) = (forms.style.clone(), forms.style.right_to_left);
    let label = messages.format("SelectDiskLabel2", &[&number.to_string()]);
    let form = DiskForm::new(
        &mut forms.tree,
        &style,
        &WindowsMetrics,
        &texts,
        (&label, directory),
    );
    let chosen = |forms: &Forms| {
        let text = iss::text::trim(&forms.tree[form.path_edit].text);
        let path = path::remove_backslash_unless_root(text);
        match path {
            "" => String::new(),
            path => path::expand_or_empty(path),
        }
    };
    let found = loop {
        let result = forms.show_modal(form.form, |forms, input| {
            if *input == Input::Click(form.browse_button) {
                let text = messages.get("SelectDirectoryLabel");
                let window = dialogs::front_window();
                if let Some(path) = setup_win::browse::folder(text, &chosen(forms), window) {
                    forms.tree.set_edit(form.path_edit, &path);
                }
            }
        });
        if result == modal_result::OK {
            let path = chosen(forms);
            if !path.is_empty() && files::file_exists(&path::combine(&path, filename)) {
                break Some(path);
            }
            let text = messages.format("FileNotInDir2", &[filename, &path]);
            error_box(forms, messages, &text, right_to_left);
            continue;
        }
        let question = Question {
            instruction: "",
            text: messages.get("ExitSetupMessage"),
            caption: messages.get("ExitSetupTitle"),
            kind: BoxKind::Confirmation,
            buttons: Buttons::YES_NO.with_default(2),
            labels: &[],
            verification: "",
            right_to_left,
            shield: Answer::FAILED,
        };
        // Without a window there is nobody to ask again.
        if !forms.has_screen() || forms.ask(&question).0 == Answer::YES {
            break None;
        }
    };
    forms.close(form.form);
    found
}

impl App {
    /// Asks for the language. Returns nothing when the user cancels.
    pub(crate) fn select_language(&mut self, selected: usize) -> Option<usize> {
        self.set_style();
        let messages = self.messages.clone();
        let texts = Named {
            messages: &messages,
            expand: &|name| messages.get(name).to_owned(),
        };
        let languages: Vec<String> = self
            .setup
            .languages
            .iter()
            .map(|language| language.language_name.clone())
            .collect();
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        let form = LanguageForm::new(
            &mut forms.tree,
            &forms.style,
            &WindowsMetrics,
            &texts,
            (&languages, selected),
        );
        let result = forms.show_modal(form.form, |_, _| {});
        let selected = form.selected(&forms.tree);
        forms.close(form.form);
        selected.filter(|_| result == modal_result::OK)
    }

    /// Asks whether to delete a shared file. The second value tells whether that is for all other files as well.
    pub(crate) fn ask_for_shared_file(&mut self, file: &str) -> (bool, bool) {
        let messages = self.messages.clone();
        let texts = Named {
            messages: &messages,
            expand: &|name| messages.get(name).to_owned(),
        };
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        let form = SharedFileForm::new(
            &mut forms.tree,
            &forms.style,
            &WindowsMetrics,
            &texts,
            (path::name(file), path::dir(file)),
        );
        let result = forms.show_modal(form.form, |_, _| {});
        forms.close(form.form);
        (
            matches!(result, modal_result::YES | modal_result::YES_TO_ALL),
            matches!(result, modal_result::YES_TO_ALL | modal_result::NO_TO_ALL),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use setup_forms::Tree;

    use super::*;
    use crate::{forms::Screen, system::System};

    #[test]
    fn renaming_a_new_folder_updates_its_children() {
        let mut folders = Folders::default();
        folders.items.push(Folder {
            path: r"C:\".into(),
            ..Folder::default()
        });
        let parent = Browser::add_new(&mut folders, 0, "Old");
        let child = Browser::add_new(&mut folders, parent, "Child");
        folders.selected = Some(child);
        Browser::rename(&mut folders, parent, "New".into());
        assert_eq!(folders.directory(), r"C:\New\Child");
    }

    #[test]
    fn only_the_new_folder_can_be_renamed_and_an_invalid_name_can_be_corrected() {
        #[derive(Default)]
        struct Dialog {
            tree: Tree,
            step: usize,
            rejected: bool,
        }

        impl Screen for Dialog {
            fn show(&mut self, tree: &Tree, _: i32, _: bool) {
                self.tree.clone_from(tree);
            }

            fn set_image(&mut self, _: u32, _: &[u8]) {}

            fn answer(&mut self, _: &Question<'_>) -> Option<(Answer, bool)> {
                self.rejected = true;
                Some((Answer::OK, false))
            }

            fn wait(&mut self, _: Option<Duration>) -> Option<Input> {
                let find = |name| self.tree.find(self.tree.forms()[0], name).unwrap();
                let id = find("FolderTreeView");
                let Data::Folders(folders) = &self.tree[id].data else {
                    unreachable!()
                };
                let index = folders.selected.unwrap();
                self.step += 1;
                Some(match self.step {
                    1 => Input::EditFolder(id, index, true),
                    2 => {
                        assert_eq!(folders.renamed, None);
                        Input::Click(find("NewFolderButton"))
                    }
                    3 => Input::Rename(id, index + 1, "Stale".into()),
                    4 => Input::Rename(id, index, "bad?".into()),
                    5 => {
                        assert!(self.rejected);
                        assert_eq!(folders.renamed, None);
                        assert_eq!(self.tree[find("PathEdit")].text, "Default");
                        Input::EditFolder(id, index, true)
                    }
                    6 => Input::Rename(id, index, "  Tools  ".into()),
                    7 => Input::Click(find("OKButton")),
                    _ => unreachable!(),
                })
            }
        }

        let ui = SharedForms::new(Some(Box::new(Dialog::default())));
        let mut app = App::new(System::detect().unwrap(), ui);
        let chosen = app.browse(Browse {
            appends: false,
            new_name: "Default",
            path: "",
            source: Source::StartMenu {
                roots: vec![app.self_exe.clone()],
                startups: Vec::new(),
            },
        });
        assert_eq!(chosen.as_deref(), Some("Tools"));
    }
}
