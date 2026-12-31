// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What the user does, and what controls do by themselves then.

use crate::{
    control::{Data, Kind},
    tree::{Id, Tree},
};

/// What the user did.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Input {
    /// A button, a check box, a radio button or a label was pressed.
    Click(Id),
    /// Something was double-clicked.
    DoubleClick(Id),
    /// A text was changed.
    Change(Id, String),
    /// An item was selected.
    Select(Id, usize),
    /// Some items were selected.
    SelectMany(Id, Vec<usize>),
    /// The box of an item was pressed.
    Toggle(Id, usize),
    /// A folder was opened or closed.
    Expand(Id, usize, bool),
    /// A folder got a name.
    Rename(Id, usize, String),
    /// A link in a label was pressed.
    Link(Id, String),
    /// A control got the keyboard.
    Focus(Id),
    /// The close button of a window was pressed.
    Close(Id),
}

impl Input {
    /// The control that it happened to.
    pub fn control(&self) -> Id {
        match self {
            Self::Click(id)
            | Self::DoubleClick(id)
            | Self::Change(id, _)
            | Self::Select(id, _)
            | Self::SelectMany(id, _)
            | Self::Toggle(id, _)
            | Self::Expand(id, ..)
            | Self::Rename(id, ..)
            | Self::Link(id, _)
            | Self::Focus(id)
            | Self::Close(id) => *id,
        }
    }
}

impl Tree {
    /// Checks a radio button, and unchecks the others beside it.
    pub fn check_radio(&mut self, id: Id) {
        let parent = self[id].parent;
        let others = parent.map_or(Vec::new(), |parent| self[parent].children.clone());
        for other in others {
            if self[other].kind == Kind::RadioButton {
                self[other].data = Data::Check(Some(other == id));
            }
        }
        self[id].data = Data::Check(Some(true));
    }

    /// Does what a control does by itself. Returns whether the input still counts: its control may be gone, or may not
    /// be usable any more.
    pub fn apply(&mut self, input: &Input) -> bool {
        let id = input.control();
        if self.get(id).is_none() || !self.is_shown(id) || !self.is_usable(id) {
            return false;
        }
        match input {
            Input::Click(_) => match self[id].data {
                Data::Check(checked) if self[id].kind == Kind::CheckBox => {
                    self[id].data = Data::Check(Some(checked != Some(true)));
                }
                Data::Check(_) => self.check_radio(id),
                _ => {}
            },
            Input::Change(_, text) => {
                if let Data::Edit {
                    is_read_only: true, ..
                } = self[id].data
                {
                    return false;
                }
                self[id].text.clone_from(text);
            }
            Input::Select(_, index) => match &mut self[id].data {
                Data::List(list) if *index < list.items.len() => {
                    list.index = Some(*index);
                    let item = list.items[*index].clone();
                    if self[id].kind == Kind::ComboBox {
                        self[id].text = item;
                    }
                }
                Data::CheckList { selected, .. } => *selected = Some(*index),
                Data::Folders(folders) if *index < folders.items.len() => {
                    folders.selected = Some(*index);
                }
                _ => return false,
            },
            Input::SelectMany(_, indexes) => {
                if let Data::List(list) = &mut self[id].data {
                    list.selected.clone_from(indexes);
                    list.index = indexes.last().copied();
                }
            }
            Input::Toggle(_, index) => match &mut self[id].data {
                Data::CheckList { list, .. }
                    if list.items.get(*index).is_some_and(|item| item.is_enabled) =>
                {
                    list.toggle(*index);
                }
                _ => return false,
            },
            Input::Focus(_) => {
                if let Some(form) = self.form_of(id) {
                    if let Data::Form { active, .. } = &mut self[form].data {
                        *active = Some(id);
                    }
                }
            }
            _ => {}
        }
        true
    }
}
