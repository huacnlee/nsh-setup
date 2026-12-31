// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for the wizard.

use pascal_script::vm::Value;

use super::call::{Answer, Call, DONE, Function, answer};
use crate::{command_line::Mode, path, wizard::names};

fn is_selected(call: &mut Call<'_>, components: bool) -> Answer {
    call.check_wizard()?;
    let selected = match components {
        true => call.selected_components().0,
        false => call.selected_tasks().0,
    };
    let names = call.text(0).replace('/', "\\");
    answer(names.is_empty() || call.names_match(&names, &selected)?)
}

fn select(call: &mut Call<'_>, components: bool) -> Answer {
    let selected = names(&call.text(0).replace('/', "\\"));
    call.check_wizard()?;
    match components {
        true => call.select_components_by_name(&selected)?,
        false => call.select_tasks_by_name(&selected),
    }
    call.sync_wizard_form();
    DONE
}

fn selected(call: &mut Call<'_>, components: bool) -> Answer {
    call.check_wizard()?;
    let by_description = call.flag(0);
    let list = match components {
        true => &call.wizard.components,
        false => &call.wizard.tasks,
    };
    let names: Vec<String> = match (by_description, components) {
        (true, _) => (0..list.items.len())
            .filter(|&index| list.items[index].entry.is_some() && list.is_checked(index))
            .map(|index| list.items[index].caption.clone())
            .collect(),
        (false, true) => call.selected_components().0,
        (false, false) => call.selected_tasks().0,
    };
    answer(iss::text::join_comma_text(&names))
}

fn setup_type(call: &mut Call<'_>) -> Answer {
    call.check_wizard()?;
    let by_description = call.flag(0);
    let index = call.wizard.type_index;
    let Some(entry) = index.and_then(|index| call.setup.types.get(index).cloned()) else {
        return answer("");
    };
    answer(match by_description {
        true => call.expand(&entry.description)?,
        false => entry.name,
    })
}

/// The text of `CurrentFilename` and its like, which only exists while an entry of `[Files]` runs functions.
fn current(call: &Call<'_>, text: &str, flag: &str) -> Answer {
    if !text.is_empty() {
        return answer(text);
    }
    Err(call
        .internal_error(format!(
            "An attempt was made to call the \"{}\" function from outside a \"Check\", \"BeforeInstall\" or \
             \"AfterInstall\" event function belonging to a \"[Files]\" entry{flag}",
            call.name
        ))
        .into())
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("wizardiscomponentselected", |c| is_selected(c, true)),
    ("iscomponentselected", |c| is_selected(c, true)),
    ("wizardistaskselected", |c| is_selected(c, false)),
    ("istaskselected", |c| is_selected(c, false)),
    ("wizardselectcomponents", |c| select(c, true)),
    ("wizardselecttasks", |c| select(c, false)),
    ("wizardselectedcomponents", |c| selected(c, true)),
    ("wizardselectedtasks", |c| selected(c, false)),
    ("wizardsetuptype", setup_type),
    ("wizarddirvalue", |c| {
        c.check_wizard()?;
        answer(path::remove_backslash_unless_root(&c.wizard.dir))
    }),
    ("wizardgroupvalue", |c| {
        c.check_wizard()?;
        answer(path::remove_backslash_unless_root(&c.wizard.group))
    }),
    ("wizardnoicons", |c| {
        c.check_wizard()?;
        answer(c.wizard.no_icons)
    }),
    ("wizardsilent", |c| answer(c.mode != Mode::Normal)),
    ("uninstallsilent", |c| answer(c.mode != Mode::Normal)),
    ("currentfilename", |c| current(c, &c.current_file.0, "")),
    ("currentsourcefilename", |c| {
        current(c, &c.current_file.1, " with flag \"external\"")
    }),
    ("selectdisk", |c| {
        let wanted = (c.number(0), c.text(1), c.text(2));
        let wanted = (wanted.0, wanted.1.as_str(), wanted.2.as_str());
        let path = crate::browse::select_disk(&c.ui, &c.messages, wanted);
        if let Some(path) = &path {
            c.set(2, path.as_str());
        }
        answer(path.is_some())
    }),
    ("bringtofrontandrestore", |_| {
        setup_win::messages::bring_to_front(setup_win::dialogs::front_window());
        Ok(Value::None)
    }),
];
