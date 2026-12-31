// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions that show boxes, and the texts of the installer.

use pascal_script::vm::{self, Value};
use setup_win::{
    browse,
    dialogs::{self, Answer as Button, Buttons, Kind},
};

use super::call::{Answer, Call, DONE, Function, answer};
use crate::{delphi, path, ui::Question};

fn kind(number: i32) -> Kind {
    match number {
        0 => Kind::Information,
        1 => Kind::Confirmation,
        2 => Kind::Error,
        _ => Kind::CriticalError,
    }
}

fn message_box(call: &mut Call<'_>, default: Option<Button>) -> Answer {
    let text = call.text(0);
    let (kind, buttons) = (kind(call.int(1)), Buttons(call.number(2)));
    let button = call.message_box(&text, "", kind, buttons, default);
    answer(button.0)
}

/// Whether there is a label for each button that needs one.
fn labels_fit(buttons: Buttons, labels: usize) -> Result<(), &'static str> {
    let (least, most) = match buttons {
        Buttons::OK => (1, 1),
        Buttons::OK_CANCEL | Buttons::RETRY_CANCEL => (1, 2),
        Buttons::YES_NO => (2, 2),
        Buttons::YES_NO_CANCEL => (2, 3),
        Buttons::ABORT_RETRY_IGNORE => (3, 3),
        _ => return Err("TaskDialogMsgBox: Invalid Buttons"),
    };
    let needs_none = labels == 0 && buttons != Buttons::ABORT_RETRY_IGNORE;
    match needs_none || (least..=most).contains(&labels) {
        true => Ok(()),
        false => Err("TaskDialogMsgBox: Invalid ButtonLabels"),
    }
}

fn task_dialog(call: &mut Call<'_>, default: Option<Button>) -> Answer {
    let labels = call.texts(4);
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let buttons = Buttons(call.number(3));
    let is_suppressed = call.suppresses_message_boxes && default.is_some();
    if !is_suppressed && let Err(text) = labels_fit(buttons, labels.len()) {
        let shown = call.text(1);
        call.log_message_box(buttons, &shown);
        return Err(call.internal_error(text).into());
    }
    let question = Question {
        instruction: &call.text(0),
        text: &call.text(1),
        caption: "",
        kind: kind(call.int(2)),
        buttons,
        labels: &labels,
        verification: "",
        right_to_left: false,
        shield: Button(call.int(5)),
    };
    answer(call.cx.ask(&question, default).0.0)
}

fn exception_message(call: &Call<'_>) -> String {
    let vm = call.vm.as_deref();
    vm.and_then(|vm| vm.last_error().map(|_| vm.exception_message()))
        .unwrap_or_else(|| "(There is no current exception)".to_owned())
}

/// The window that a dialog belongs to.
fn owner() -> setup_win::messages::Window {
    match dialogs::active_window() {
        setup_win::messages::Window(0) => dialogs::front_window(),
        window => window,
    }
}

fn browse_for_folder(call: &mut Call<'_>) -> Answer {
    let folder = path::remove_backslash_unless_root(&call.text(1)).to_owned();
    let found = browse::folder(&call.text(0), &folder, owner());
    let is_found = found.is_some();
    if let Some(folder) = found {
        call.set(1, Value::string(&folder));
    }
    answer(is_found)
}

fn ask_for_file(call: &mut Call<'_>) -> Answer {
    let saves = call.name.eq_ignore_ascii_case("GetSaveFileName");
    let question = browse::FileQuestion {
        prompt: &call.text(0),
        file: &call.text(1),
        folder: &call.text(2),
        filter: &call.text(3),
        extension: &call.text(4),
        saves,
    };
    let found = question.ask(owner()).map_err(|code| {
        let function = if saves {
            "GetSaveFileName"
        } else {
            "GetOpenFileName"
        };
        vm::Error::exception(format!("{function} failed with error code 0x{code:X}"))
    })?;
    let is_found = found.is_some();
    if let Some(file) = found {
        call.set(1, Value::string(&file));
    }
    answer(is_found)
}

pub(super) const TABLE: &[(&str, Function)] =
    &[
        ("browseforfolder", browse_for_folder),
        ("getopenfilename", ask_for_file),
        ("getsavefilename", ask_for_file),
        ("msgbox", |c| message_box(c, None)),
        ("suppressiblemsgbox", |c| {
            let default = Button(c.int(3));
            message_box(c, Some(default))
        }),
        ("taskdialogmsgbox", |c| task_dialog(c, None)),
        ("suppressibletaskdialogmsgbox", |c| {
            let default = Button(c.int(6));
            task_dialog(c, Some(default))
        }),
        ("exitsetupmsgbox", |c| {
            let text = c.messages.get("ExitSetupMessage").to_owned();
            let title = c.messages.get("ExitSetupTitle").to_owned();
            let buttons = Buttons::YES_NO.with_default(2);
            let button = c.message_box(&text, &title, Kind::Confirmation, buttons, None);
            answer(button == Button::YES)
        }),
        ("setupmessage", |c| {
            let index = c.long(0) as usize;
            answer(c.messages.all().get(index).cloned().unwrap_or_default())
        }),
        ("custommessage", |c| {
            let name = c.text(0);
            let text = c.custom_message(&name);
            answer(text.ok_or_else(|| {
                c.internal_error(format!("Unknown custom message name \"{name}\""))
            })?)
        }),
        ("abort", |_| Err(crate::Error::Abort.into())),
        ("raiseexception", |c| Err(vm::Error::exception(c.text(0)))),
        ("getexceptionmessage", |c| answer(exception_message(c))),
        ("showexceptionmessage", |c| {
            let text = delphi::add_period(&exception_message(c));
            c.show_error_text(&text);
            Ok(Value::None)
        }),
        ("beep", |_| {
            setup_win::system::beep();
            DONE
        }),
    ];
