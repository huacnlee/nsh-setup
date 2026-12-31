// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What the engine asks of a user interface.

use setup_win::dialogs::{self, Answer, Buttons, Kind, TaskDialog};

/// A box with a question or a statement.
#[derive(Clone, Debug)]
pub struct Question<'a> {
    /// The large text at the top, or an empty one for a plain message box.
    pub instruction: &'a str,
    /// The text.
    pub text: &'a str,
    /// The title.
    pub caption: &'a str,
    /// Which icon it has.
    pub kind: Kind,
    /// The buttons that can be answered with.
    pub buttons: Buttons,
    /// The texts of the buttons, instead of those of Windows.
    pub labels: &'a [&'a str],
    /// The text of a check box, or an empty one.
    pub verification: &'a str,
    /// Whether the text is written from right to left.
    pub right_to_left: bool,
}

/// How far the work is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// What is done.
    pub position: u32,
    /// What there is to do.
    pub maximum: u32,
}

/// What the user does with the window of an installer.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[allow(missing_docs, reason = "most events are the control of their name")]
pub enum Event {
    Next,
    Back,
    /// The Cancel button, or closing the window.
    Cancel,
    LicenseAccepted(bool),
    Password(String),
    UserName(String),
    UserOrganization(String),
    UserSerial(String),
    Dir(String),
    /// The button that opens the choice of a directory.
    BrowseDir,
    Group(String),
    /// The button that opens the choice of a folder in the Start menu.
    BrowseGroup,
    NoIcons(bool),
    /// Another setup type, by its number.
    Type(usize),
    /// A click on a component, by its place in the list.
    Component(usize),
    /// A click on a task, by its place in the list.
    Task(usize),
    /// Which radio button is checked on the page before the installation. The first one is true.
    Preparing(bool),
    /// A click on a program on the last page, by its place in the list.
    Run(usize),
    /// Whether to restart Windows, as the last page asks.
    Restart(bool),
}

/// Shows a question in a box of Windows.
pub fn ask_with_box(question: &Question<'_>, owner: setup_win::messages::Window) -> (Answer, bool) {
    if question.instruction.is_empty() && question.labels.is_empty() {
        let answer = dialogs::message(
            owner,
            question.text,
            question.caption,
            question.kind,
            question.buttons,
            question.right_to_left,
        );
        return (answer, false);
    }
    TaskDialog {
        instruction: question.instruction,
        text: question.text,
        caption: question.caption,
        kind: question.kind,
        buttons: question.buttons,
        labels: question.labels,
        verification: question.verification,
        right_to_left: question.right_to_left,
    }
    .show(owner)
}
