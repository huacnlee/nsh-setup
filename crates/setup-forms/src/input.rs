// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What the user does, and what controls do by themselves then.

use crate::{
    control::{Data, Kind, LetterCase, Rect},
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
    /// Editing a folder name was started or canceled.
    EditFolder(Id, usize, bool),
    /// A folder got a name.
    Rename(Id, usize, String),
    /// A link in a label was pressed.
    Link(Id, String),
    /// Letters were selected: the place of the first one, and how many, in units of UTF-16.
    Selection(Id, usize, usize),
    /// A window was moved: its place on the screen.
    Move(Id, i32, i32),
    /// A window got another size inside.
    Resize(Id, i32, i32),
    /// A window came to the front, or something else did.
    Activate(Id, bool),
    /// A control got the keyboard.
    Focus(Id),
    /// A key went down.
    KeyDown(Id, Key),
    /// A key came up.
    KeyUp(Id, Key),
    /// Letters were typed, and the text is about to change: `\u{8}` for the Backspace key, and `\r` for Enter.
    Type(Id, String),
    /// A button of the mouse went down.
    MouseDown(Id, Mouse),
    /// A button of the mouse came up.
    MouseUp(Id, Mouse),
    /// The mouse was moved above a control.
    MouseMove(Id, Mouse),
    /// The list of a box is about to open.
    Open(Id),
    /// The item at the end of the menu of a window was chosen.
    Menu(Id),
    /// The close button of a window was pressed.
    Close(Id),
}

/// A key.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Key {
    /// The number that Windows has for it, such as 13 for Enter.
    pub code: u16,
    /// What was held.
    pub held: Held,
    /// Whether the control gets it only once the installer says so.
    pub waits: bool,
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Mouse {
    /// The button: 0 for the left one, 1 for the right one, 2 for the middle one. It says nothing for a move.
    pub button: u8,
    /// What was held, with the button that went down and without the one that came up.
    pub held: Held,
    /// Where it was in the control, from the left.
    pub x: i32,
    /// Where it was in the control, from the top.
    pub y: i32,
}

/// What was held while a key or a button was pressed: bits in the order of `TShiftState`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Held(pub u8);

impl Held {
    /// The Shift key.
    pub const SHIFT: u8 = 1;
    /// The Alt key.
    pub const ALT: u8 = 2;
    /// The Control key.
    pub const CONTROL: u8 = 4;
    /// The left button of the mouse. The next bits are the right and the middle one.
    pub const LEFT: u8 = 8;
    /// The second press of a double click.
    pub const DOUBLE: u8 = 64;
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
            | Self::EditFolder(id, ..)
            | Self::Rename(id, ..)
            | Self::Link(id, _)
            | Self::Selection(id, ..)
            | Self::Move(id, ..)
            | Self::Resize(id, ..)
            | Self::Activate(id, _)
            | Self::Focus(id)
            | Self::KeyDown(id, _)
            | Self::KeyUp(id, _)
            | Self::Type(id, _)
            | Self::MouseDown(id, _)
            | Self::MouseUp(id, _)
            | Self::MouseMove(id, _)
            | Self::Open(id)
            | Self::Menu(id)
            | Self::Close(id) => *id,
        }
    }
}

/// The text and the place behind its new letters, when a script has turned the letters `typed` into `wanted`: nothing
/// where the text can stay as the user made it. No wanted letters mean that the user typed nothing.
pub fn retyped(before: &str, after: &str, typed: &str, wanted: &str) -> Option<(String, usize)> {
    if typed == wanted {
        return None;
    }
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let (before, after) = (units(before), units(after));
    let start = std::iter::zip(&before, &after)
        .take_while(|(a, b)| a == b)
        .count();
    let rest = std::iter::zip(before[start..].iter().rev(), after[start..].iter().rev());
    let end = rest.take_while(|(a, b)| a == b).count();
    let (removed, new) = (
        &before[start..before.len() - end],
        &after[start..after.len() - end],
    );
    // The Backspace and the Delete key.
    let is_erased = matches!(typed, "\u{8}" | "\u{7f}");
    // Another change, such as a text from the clipboard, has nothing to do with the letters.
    if new != units(typed) && !(is_erased && new.is_empty()) {
        return None;
    }
    let mut text = before[..start].to_vec();
    if wanted.is_empty() || is_erased {
        text.extend(removed);
    }
    text.extend(units(wanted));
    // The Delete key takes what is behind the caret.
    let place = match typed {
        "\u{7f}" => start,
        _ => text.len(),
    };
    text.extend(&before[before.len() - end..]);
    Some((String::from_utf16_lossy(&text), place))
}

impl Tree {
    /// Puts back what the program knows of a text that the user changed, with the caret at a place.
    pub fn restore_edit(&mut self, id: Id, place: usize) {
        match &mut self[id].data {
            Data::Edit { revision, .. } => *revision = revision.wrapping_add(1),
            Data::List(list) => list.revision = list.revision.wrapping_add(1),
            _ => {}
        }
        let selection = &mut self[id].look.selection;
        (selection.start, selection.length) = (place, 0);
        selection.revision = selection.revision.wrapping_add(1);
    }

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
                    self[id].data = Data::Check(match checked {
                        Some(false) if self[id].look.allows_neither => None,
                        Some(is_checked) => Some(!is_checked),
                        None => Some(true),
                    });
                }
                Data::Check(Some(true)) => return false,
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
                // What draws the memo may end lines as it likes.
                let text = &match self[id].kind {
                    Kind::Memo => text.replace("\r\n", "\n").replace('\n', "\r\n"),
                    _ => text.clone(),
                };
                let cased = match self[id].look.letter_case {
                    LetterCase::Any => text.clone(),
                    LetterCase::Upper => text.to_uppercase(),
                    LetterCase::Lower => text.to_lowercase(),
                };
                match cased == *text {
                    true => self[id].text = cased,
                    false => self.set_edit(id, &cased),
                }
                self[id].look.is_modified = true;
                if let Data::List(list) = &mut self[id].data {
                    list.index = None;
                }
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
            Input::EditFolder(_, index, true) => match &mut self[id].data {
                Data::Folders(folders)
                    if folders.selected == Some(*index)
                        && folders
                            .items
                            .get(*index)
                            .is_some_and(|folder| folder.is_new) =>
                {
                    folders.renamed = Some(*index);
                }
                _ => return false,
            },
            Input::EditFolder(_, index, false) | Input::Rename(_, index, _) => {
                match &mut self[id].data {
                    Data::Folders(folders) if folders.renamed == Some(*index) => {
                        folders.renamed = None;
                    }
                    _ => return false,
                }
            }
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
            Input::Selection(_, start, length) => {
                let selection = &mut self[id].look.selection;
                (selection.start, selection.length) = (*start, *length);
            }
            Input::Move(_, left, top) => {
                if let Data::Form { place, .. } = &mut self[id].data {
                    *place = Some((*left, *top));
                }
            }
            Input::Resize(_, width, height) => {
                let bounds = Rect {
                    width: *width,
                    height: *height,
                    ..self[id].bounds
                };
                if bounds == self[id].bounds {
                    return false;
                }
                self.set_bounds(id, bounds);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_typed_letters() {
        let text = |before, after, typed, wanted| retyped(before, after, typed, wanted);
        let found = |text: &str, place| Some((text.to_owned(), place));
        assert_eq!(text("ab", "axb", "x", "x"), None);
        assert_eq!(text("ab", "axb", "x", ""), found("ab", 1));
        assert_eq!(text("ab", "axb", "x", "X"), found("aXb", 2));
        // A letter in the place of the selected ones.
        assert_eq!(text("abcd", "axd", "x", ""), found("abcd", 3));
        assert_eq!(text("abcd", "axd", "x", "X"), found("aXd", 2));
        assert_eq!(text("ab", "a", "\u{8}", ""), found("ab", 2));
        assert_eq!(text("ab", "a", "\u{7f}", ""), found("ab", 1));
        // Something else than what was typed.
        assert_eq!(text("ab", "apasteb", "v", ""), None);
    }
}
