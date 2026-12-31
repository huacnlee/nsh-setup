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
    /// The button that shows a shield, or [`Answer::FAILED`] for none.
    pub shield: Answer,
}

/// How far the work is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// What is done.
    pub position: u32,
    /// What there is to do.
    pub maximum: u32,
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
        shield: question.shield,
    }
    .show(owner)
}
