// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Trees of folders in the windows of a script.

use std::rc::Rc;

use pascal_script::vm::{self, ProcRef, Value};
use setup_forms::{Data, Folders, Id};

use crate::{
    Result,
    app::{App, Cx},
    browse::{Browser, Source},
    code::call::Call,
    path,
};

type Found = std::result::Result<Option<Value>, vm::Error>;

impl App {
    /// Decides which folders a tree shows.
    pub(super) fn set_folder_source(&mut self, tree: Id, source: Source) {
        let browser = Rc::new(Browser { source, tree });
        let mut forms = self.ui.change();
        browser.fill(browser.folders(&mut forms));
        forms.touch();
        drop(forms);
        self.code.browsers.insert(tree, browser);
    }

    /// Works on a tree of folders. Returns nothing for one without a source, as a menu that has no paths yet.
    fn with_folders<T>(
        &self,
        tree: Id,
        act: impl FnOnce(&Browser, &mut Folders) -> T,
    ) -> Option<T> {
        let browser = self.code.browsers.get(&tree)?;
        let mut forms = self.ui.change();
        forms.touch();
        Some(act(browser, browser.folders(&mut forms)))
    }

    fn directory(&self, tree: Id) -> String {
        match &self.ui.get().tree[tree].data {
            Data::Folders(folders) => folders.directory().to_owned(),
            _ => String::new(),
        }
    }
}

impl Cx<'_> {
    fn change_directory(&mut self, tree: Id, directory: &str, creates: bool) -> Result<()> {
        let directory = match directory.len() {
            2 => path::add_backslash(directory),
            _ => directory.to_owned(),
        };
        let before = self.with_folders(tree, |_, folders| folders.selected.take());
        if before.flatten().is_some() {
            self.fire(tree, "onchange")?;
        }
        let selected = self.with_folders(tree, |browser, folders| {
            browser.go_to(folders, &directory, creates);
            folders.selected
        });
        match selected.flatten() {
            Some(_) => self.fire(tree, "onchange"),
            None => Ok(()),
        }
    }

    /// Shows or hides the folders in one, after the user asked for that.
    pub(crate) fn expand_folder(&mut self, tree: Id, index: usize, is_open: bool) {
        self.with_folders(tree, |browser, folders| {
            if index >= folders.items.len() {
                return;
            }
            match is_open {
                true => {
                    browser.open(folders, index);
                }
                false => folders.items[index].is_expanded = false,
            }
        });
    }

    /// Gives a new folder the name that the user typed, unless the script refuses it.
    pub(crate) fn rename_folder(&mut self, tree: Id, index: usize, name: &str) -> Result<()> {
        let was_asked = self.with_folders(tree, |_, folders| folders.renamed.take());
        if was_asked.flatten() != Some(index) {
            return Ok(());
        }
        let mut name = name.to_owned();
        let proc = self.handler(tree, "onrename");
        if proc != ProcRef::Nil {
            let sender = Value::Object(self.object_of(tree));
            let mut arguments = [sender, name.as_str().into(), true.into()];
            self.call_handler(proc, &mut arguments)?;
            if !arguments[2].as_bool().unwrap_or(true) {
                return Ok(());
            }
            name = arguments[1].as_string().unwrap_or(name);
        }
        self.with_folders(tree, |_, folders| {
            if let Some(folder) = folders.items.get_mut(index) {
                folder.path = path::combine(path::dir(&folder.path), &name);
                folder.name = name;
            }
        });
        self.fire(tree, "onchange")
    }
}

pub(super) fn method(call: &mut Call<'_>, id: Id, key: &str) -> Found {
    match key {
        "changedirectory" => {
            let (directory, creates) = (call.text(0), call.flag(1));
            call.change_directory(id, &directory, creates)?;
        }
        "createnewdirectory" => {
            let name = call.text(0);
            let change = call.with_folders(id, |browser, folders| {
                let before = folders.selected;
                browser.create(folders, &name);
                before != folders.selected
            });
            if change == Some(true) {
                call.fire(id, "onchange")?;
            }
        }
        "setpaths" => {
            let paths = |call: &mut Call<'_>, first: usize| -> Vec<String> {
                let mut paths = vec![call.text(first), call.text(first + 1)];
                paths.retain(|path| !path.is_empty());
                paths
            };
            let source = Source::StartMenu {
                roots: paths(call, 0),
                startups: paths(call, 2),
            };
            call.set_folder_source(id, source);
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::None))
}

pub(super) fn get(call: &Call<'_>, id: Id, key: &str) -> Result<Option<Value>> {
    Ok((key == "directory").then(|| call.directory(id).into()))
}

pub(super) fn set(call: &mut Call<'_>, id: Id, key: &str) -> Result<bool> {
    if key != "directory" {
        return Ok(false);
    }
    let directory = call.text(0);
    call.change_directory(id, &directory, false)?;
    Ok(true)
}
