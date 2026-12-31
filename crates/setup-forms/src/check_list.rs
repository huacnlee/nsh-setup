// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! A tree of check boxes and radio buttons, whose items depend on each other.

/// What an item is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ItemKind {
    /// A heading.
    Group,
    /// A check box.
    #[default]
    Check,
    /// A radio button. Those next to each other on a level are a group.
    Radio,
}

/// Whether an item is checked.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum State {
    /// It is not.
    #[default]
    Unchecked,
    /// It is, with all of its children.
    Checked,
    /// It is, but not all of its children are.
    Partial,
}

/// How to change an item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Uncheck it and its children.
    Uncheck,
    /// Check it alone.
    Check,
    /// Check it and its children.
    CheckWithChildren,
}

/// How letters look.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub struct TextStyle {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck_out: bool,
}

/// An item of a list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Item {
    /// What it is.
    pub kind: ItemKind,
    /// The text.
    pub caption: String,
    /// The text at the right.
    pub sub_item: String,
    /// The depth in the tree.
    pub level: u8,
    /// Whether it is checked.
    pub state: State,
    /// Whether the user can change it.
    pub is_enabled: bool,
    /// Whether it can be checked while none of its children is.
    pub has_internal_children: bool,
    /// Whether it is checked together with its parent.
    pub follows_parent: bool,
    /// The number of the entry it stands for.
    pub entry: Option<usize>,
    /// The number of the object that a script gave it.
    pub object: u64,
    /// How its text looks.
    pub style: TextStyle,
    /// How the text behind it looks.
    pub sub_style: TextStyle,
}

/// The tree, as a list of items in their order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CheckList {
    /// The items.
    pub items: Vec<Item>,
    /// Whether one radio button of the first level is always checked.
    pub requires_radio_selection: bool,
}

impl CheckList {
    /// Adds an item. Its state only says whether it should be checked.
    pub fn add(&mut self, mut item: Item) -> usize {
        let deepest = self.items.last().map_or(0, |last| last.level + 1);
        item.level = item.level.min(deepest);
        let mut checks = item.state != State::Unchecked;
        if item.kind == ItemKind::Radio && !item.is_enabled {
            checks = false;
        }
        item.state = State::Unchecked;
        let index = self.items.len();
        let (kind, is_enabled) = (item.kind, item.is_enabled);
        self.items.push(item);
        // No group of radio buttons is without a checked one.
        if kind == ItemKind::Radio && !checks && is_enabled {
            let parent = self.parent(index);
            let is_shown = parent.is_none_or(|parent| self.is_checked(parent));
            checks = (self.requires_radio_selection || parent.is_some())
                && is_shown
                && self.checked_sibling(index).is_none();
        }
        self.set_checked(index, checks);
        index
    }

    /// Whether an item is checked, at least in part.
    pub fn is_checked(&self, index: usize) -> bool {
        self.items[index].state != State::Unchecked
    }

    /// Checks or unchecks an item.
    pub fn set_checked(&mut self, index: usize, checked: bool) {
        self.change(
            index,
            match checked {
                true => Operation::Check,
                false => Operation::Uncheck,
            },
        );
    }

    /// Does what a click on an item does.
    pub fn toggle(&mut self, index: usize) {
        let item = &self.items[index];
        match (item.kind, item.state) {
            (ItemKind::Group, _) => {}
            (ItemKind::Radio, _) | (_, State::Unchecked) => {
                self.change(index, Operation::CheckWithChildren);
            }
            (_, State::Checked) => {
                self.change(index, Operation::Uncheck);
            }
            // Children that are disabled can keep the rest from being checked.
            (_, State::Partial) => {
                if !self.change(index, Operation::CheckWithChildren) {
                    self.change(index, Operation::Uncheck);
                }
            }
        }
    }

    /// The parent of an item.
    pub fn parent(&self, index: usize) -> Option<usize> {
        let level = self.items[index].level;
        (0..index)
            .rev()
            .find(|&other| self.items[other].level < level)
    }

    /// The children of an item, without those of them.
    pub fn children(&self, index: Option<usize>) -> Vec<usize> {
        let (start, level) = match index {
            Some(index) => (index + 1, self.items[index].level + 1),
            None => (0, 0),
        };
        (start..self.items.len())
            .take_while(|&other| self.items[other].level >= level)
            .filter(|&other| self.items[other].level == level)
            .collect()
    }

    /// The checked radio button in the group of another one.
    fn checked_sibling(&self, index: usize) -> Option<usize> {
        let level = self.items[index].level;
        let find = |range: &mut dyn Iterator<Item = usize>| {
            for other in range {
                let item = &self.items[other];
                if item.level < level || item.level == level && item.kind != ItemKind::Radio {
                    return None;
                }
                if item.level == level && item.state != State::Unchecked {
                    return Some(other);
                }
            }
            None
        };
        find(&mut (0..index).rev()).or_else(|| find(&mut (index + 1..self.items.len())))
    }

    /// The state of an item that should be checked or not, with the children it has.
    fn state_for(&self, index: usize, mut checks: bool) -> State {
        let (mut has_checked, mut has_unchecked) = (false, false);
        for child in self.children(Some(index)) {
            let item = &self.items[child];
            match (item.kind, item.state) {
                (ItemKind::Group, _) => {}
                (_, State::Checked) => has_checked = true,
                (_, State::Partial) => (has_checked, has_unchecked) = (true, true),
                (ItemKind::Radio, State::Unchecked) => {
                    has_unchecked |= self.checked_sibling(child).is_none();
                }
                (ItemKind::Check, State::Unchecked) => has_unchecked = true,
            }
        }
        let item = &self.items[index];
        let is_check = item.kind == ItemKind::Check;
        if has_unchecked && !has_checked && is_check && !item.has_internal_children {
            checks = false;
        }
        match checks || has_checked {
            true if has_unchecked && is_check => State::Partial,
            true => State::Checked,
            false => State::Unchecked,
        }
    }

    fn change_below(&mut self, index: usize, operation: Operation) -> bool {
        let mut changed = false;
        for child in self.children(Some(index)) {
            let item = &self.items[child];
            let is_radio = item.kind == ItemKind::Radio;
            let applies = operation == Operation::Uncheck
                || operation == Operation::CheckWithChildren && item.follows_parent
                || is_radio;
            // Only one radio button of a group is checked.
            if item.is_enabled
                && applies
                && (operation == Operation::Uncheck
                    || !is_radio
                    || self.checked_sibling(child).is_none())
            {
                changed |= self.change_below(child, operation);
            }
        }
        let state = self.state_for(index, operation != Operation::Uncheck);
        if self.items[index].state != state {
            self.items[index].state = state;
            changed = true;
        }
        changed
    }

    fn uncheck_siblings(&mut self, index: usize) {
        while let Some(sibling) = self.checked_sibling(index) {
            if !self.change_below(sibling, Operation::Uncheck) {
                break;
            }
        }
    }

    fn select_child_radios(&mut self, index: usize) {
        for child in self.children(Some(index)) {
            let item = &self.items[child];
            if item.kind == ItemKind::Radio
                && item.is_enabled
                && item.state != State::Checked
                && self.checked_sibling(child).is_none()
            {
                self.change_below(child, Operation::Check);
            }
        }
    }

    /// Changes an item, and those that depend on it. Returns whether anything changed.
    pub fn change(&mut self, index: usize, operation: Operation) -> bool {
        if self.items[index].kind == ItemKind::Radio {
            // Only checking another one unchecks it.
            if operation == Operation::Uncheck {
                return false;
            }
            self.uncheck_siblings(index);
        }
        let changed = self.change_below(index, operation);
        let mut child = index;
        while let Some(parent) = self.parent(child) {
            if self.is_checked(child) {
                self.select_child_radios(parent);
            }
            let state = self.state_for(parent, self.is_checked(parent));
            if state != State::Unchecked && self.items[parent].kind == ItemKind::Radio {
                self.uncheck_siblings(parent);
            }
            self.items[parent].state = state;
            child = parent;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[(ItemKind, u8, bool)]) -> CheckList {
        let mut list = CheckList::default();
        for &(kind, level, checked) in items {
            list.add(Item {
                kind,
                level,
                is_enabled: true,
                follows_parent: true,
                state: match checked {
                    true => State::Checked,
                    false => State::Unchecked,
                },
                ..Item::default()
            });
        }
        list
    }

    fn states(list: &CheckList) -> String {
        list.items
            .iter()
            .map(|item| match item.state {
                State::Unchecked => '.',
                State::Checked => 'x',
                State::Partial => '-',
            })
            .collect()
    }

    use ItemKind::{Check, Radio};

    #[test]
    fn a_child_checks_its_parent() {
        let mut list = list(&[(Check, 0, false), (Check, 1, false), (Check, 1, false)]);
        list.set_checked(2, true);
        assert_eq!(states(&list), "-.x");
        list.set_checked(1, true);
        assert_eq!(states(&list), "xxx");
        list.set_checked(0, false);
        assert_eq!(states(&list), "...");
    }

    #[test]
    fn a_parent_alone_is_only_checked_with_files_of_its_own() {
        let mut list = list(&[(Check, 0, false), (Check, 1, false)]);
        list.set_checked(0, true);
        assert_eq!(states(&list), "..");
        list.items[0].has_internal_children = true;
        list.set_checked(0, true);
        assert_eq!(states(&list), "-.");
        list.toggle(0);
        assert_eq!(states(&list), "xx");
    }

    #[test]
    fn one_radio_button_is_checked() {
        let mut list = list(&[
            (Check, 0, false),
            (Radio, 1, false),
            (Radio, 1, false),
            (Radio, 1, false),
        ]);
        assert_eq!(states(&list), "....");
        list.toggle(0);
        assert_eq!(states(&list), "xx..");
        list.toggle(3);
        assert_eq!(states(&list), "x..x");
        list.set_checked(3, false);
        assert_eq!(states(&list), "x..x");
    }

    #[test]
    fn levels_are_not_skipped() {
        let list = list(&[(Check, 3, false), (Check, 5, true)]);
        assert_eq!(list.items[0].level, 0);
        assert_eq!(list.items[1].level, 1);
        assert_eq!(states(&list), "xx");
    }
}
