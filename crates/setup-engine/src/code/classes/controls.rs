// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The controls as a script sees them.

use pascal_script::vm::{self, ObjectRef, ProcRef, Value};
use setup_forms::{
    Align, Alignment, Anchors, Control, Data, Hears, Id, ImageBox, Kind, LetterCase, Metrics,
    ProgressState, Rect, Shape, Tree,
    check_list::{Item, ItemKind, Operation, State},
    rich_text,
};
use setup_win::system;

use super::{Body, folders, forms, graphics, object_at};
use crate::{
    Error, Result,
    app::{App, Cx},
    browse::Source,
    code::call::Call,
    forms::{NO_COLOR, WindowsMetrics},
    string_list::index_error,
};

type Found = std::result::Result<Option<Value>, vm::Error>;
type Done = std::result::Result<bool, vm::Error>;

/// `clWindow`
const WINDOW: i32 = i32::MIN | 5;
/// `clBtnFace`
const BUTTON_FACE: i32 = i32::MIN | 15;

/// The classes that a script can create, and the size that a new control has.
const CLASSES: &[(&str, Kind, i32, i32)] = &[
    ("TLabel", Kind::StaticText, 65, 17),
    ("TNewStaticText", Kind::StaticText, 65, 17),
    ("TCustomLinkLabel", Kind::LinkLabel, 53, 17),
    ("TLinkLabel", Kind::LinkLabel, 53, 17),
    ("TNewLinkLabel", Kind::LinkLabel, 53, 17),
    ("TEdit", Kind::Edit, 121, 21),
    ("TNewEdit", Kind::Edit, 121, 21),
    ("TNewPathEdit", Kind::Edit, 121, 21),
    ("TPasswordEdit", Kind::Edit, 121, 21),
    ("TMemo", Kind::Memo, 185, 89),
    ("TNewMemo", Kind::Memo, 185, 89),
    ("TRichEditViewer", Kind::RichText, 185, 89),
    ("TButton", Kind::Button, 75, 25),
    ("TNewButton", Kind::Button, 75, 25),
    ("TBitmapButton", Kind::BitmapButton, 79, 29),
    ("TCheckBox", Kind::CheckBox, 97, 17),
    ("TNewCheckBox", Kind::CheckBox, 97, 17),
    ("TRadioButton", Kind::RadioButton, 113, 17),
    ("TNewRadioButton", Kind::RadioButton, 113, 17),
    ("TComboBox", Kind::ComboBox, 145, 21),
    ("TNewComboBox", Kind::ComboBox, 145, 21),
    ("TListBox", Kind::ListBox, 121, 97),
    ("TNewListBox", Kind::ListBox, 121, 97),
    ("TNewCheckListBox", Kind::CheckListBox, 121, 97),
    ("TNewProgressBar", Kind::ProgressBar, 150, 0),
    ("TBitmapImage", Kind::Image, 105, 105),
    ("TBevel", Kind::Bevel, 50, 50),
    ("TPanel", Kind::Panel, 185, 41),
    ("TNewNotebook", Kind::Notebook, 150, 150),
    ("TNewNotebookPage", Kind::Page, 0, 0),
    ("TFolderTreeView", Kind::FolderTree, 121, 97),
    ("TStartMenuFolderTreeView", Kind::FolderTree, 121, 97),
];

/// Properties that change nothing here, with the value that they have at first.
const QUIET: &[(&str, i64)] = &[
    ("allowgrayed", 0),
    ("autocompletefiles", 0),
    ("autoselect", 1),
    ("bevelkind", 0),
    ("dropdowncount", 8),
    ("flat", 0),
    ("forceltrreading", 0),
    ("hideselection", 1),
    ("offset", 4),
    ("parentbackground", 0),
    ("parentshowhint", 1),
    ("transparent", 0),
    ("userichedit", 1),
    ("usevisualstyle", 0),
];

/// Properties that can only have the value that they have at first.
const FIXED: &[(&str, i64)] = &[("droppeddown", 0), ("elevationrequired", 0), ("layout", 0)];

/// Properties of the controls of the wizard that are not as usual, and that change nothing here.
const DESIGNED: &[(&str, i64, &[&str])] = &[
    (
        "wantreturns",
        0,
        &[
            "LicenseMemo",
            "InfoBeforeMemo",
            "InfoAfterMemo",
            "ReadyMemo",
            "PreparingMemo",
        ],
    ),
    (
        "bevelkind",
        3,
        &["LicenseMemo", "InfoBeforeMemo", "InfoAfterMemo"],
    ),
    (
        "borderstyle",
        0,
        &["LicenseMemo", "InfoBeforeMemo", "InfoAfterMemo"],
    ),
    (
        "userichedit",
        0,
        &["LicenseMemo", "InfoBeforeMemo", "InfoAfterMemo"],
    ),
    ("parentbackground", 0, &["MainPanel"]),
    ("offset", 2, &["ComponentsList"]),
    ("parentcolor", 1, &["TasksList", "RunList"]),
    ("forceltrreading", 1, &["FilenameLabel"]),
    (
        "tabstop",
        1,
        &["LicenseNotAcceptedRadio", "PreparingYesRadio", "YesRadio"],
    ),
    (
        "color",
        WINDOW as i64,
        &["WelcomePage", "FinishedPage", "MainPanel"],
    ),
    (
        "color",
        BUTTON_FACE as i64,
        &["ReadyMemo", "PreparingMemo", "TasksList"],
    ),
];

/// What the layout of the wizard says about a property, for a script that reads it.
fn designed(tree: &Tree, id: Id, key: &str) -> Option<i64> {
    let form = tree.form_of(id)?;
    if tree[form].class != "TWizardForm" || (key == "color" && tree[form].color.is_some()) {
        return None;
    }
    let name = tree[id].name.as_str();
    let mut rows = DESIGNED.iter();
    let row = rows.find(|(own, _, names)| *own == key && names.contains(&name))?;
    Some(row.1)
}

/// Creates a control for a script, or nothing when the class is not one that can be created.
pub(super) fn create(call: &mut Call<'_>, class: &'static str) -> Result<Option<Id>> {
    if class == "TForm" || class == "TUIStateForm" || class == "TSetupForm" {
        if call.name.eq_ignore_ascii_case("CreateNew") {
            return Ok(Some(forms::create(call, class)));
        }
        return Err(format!("Resource {class} not found").into());
    }
    Ok(add(call, class))
}

/// Adds a new control, or returns nothing when the class is not one that can be created.
pub(super) fn add(app: &mut App, class: &str) -> Option<Id> {
    let Some(&(class, kind, width, height)) = CLASSES.iter().find(|own| own.0 == class) else {
        return None;
    };
    let mut control = Control::new(kind, class, "");
    let height = match kind {
        Kind::ProgressBar => system::scroll_bar_size(),
        _ => height,
    };
    control.bounds = Rect::new(0, 0, width, height);
    match kind {
        Kind::Page => {
            control.align = Align::Client;
            control.is_visible = false;
        }
        Kind::Panel => control.look.has_edge = true,
        Kind::Memo | Kind::RichText => {
            if let Data::Edit { wraps, .. } = &mut control.data {
                *wraps = true;
            }
        }
        _ => {}
    }
    if let Data::Image(image) = &mut control.data {
        (image.back_color, image.is_centered) = match kind {
            Kind::BitmapButton => (None, true),
            _ => (Some(BUTTON_FACE), false),
        };
    }
    // A label is painted on its parent, and one with links has to be told that the Tab key stops there.
    let keeps_size = class == "TLabel" || kind == Kind::LinkLabel;
    if keeps_size {
        control.is_tab_stop = false;
    }
    let id = app.change_tree(|tree| {
        let id = tree.add(control);
        if !keeps_size {
            tree.adjust_label(id, &WindowsMetrics);
        }
        id
    });
    if class == "TFolderTreeView" {
        app.set_folder_source(id, Source::Drives);
    }
    Some(id)
}

/// Checks the place of an item in what a class has.
pub(super) fn place(class: &str, index: i64, count: usize) -> Result<usize> {
    let place = usize::try_from(index).ok().filter(|place| *place < count);
    place.ok_or_else(|| index_error(class, index, count).into())
}

/// A color as the tree has it.
pub(super) fn tree_color(color: i64) -> i32 {
    let color = color as i32;
    match color as u32 >> 24 {
        0xFF => color & i32::from_ne_bytes(0x80FF_FFFF_u32.to_ne_bytes()),
        _ => color,
    }
}

/// Whether a control has the color of a window unless it is told otherwise.
fn has_own_color(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Edit
            | Kind::Memo
            | Kind::RichText
            | Kind::ComboBox
            | Kind::ListBox
            | Kind::CheckListBox
            | Kind::FolderTree
    )
}

/// The color below a control.
pub(super) fn color(tree: &Tree, id: Id) -> i32 {
    let mut current = Some(id);
    while let Some(own) = current {
        let control = &tree[own];
        if let Some(color) = control.color {
            return color;
        }
        if let Some(color) = designed(tree, own, "color") {
            return color as i32;
        }
        if has_own_color(control.kind) {
            return WINDOW;
        }
        if matches!(control.kind, Kind::Panel | Kind::Form) {
            return BUTTON_FACE;
        }
        current = control.parent;
    }
    // What lies nowhere yet.
    match tree[id].kind {
        Kind::StaticText | Kind::LinkLabel | Kind::CheckBox | Kind::RadioButton | Kind::Page => {
            WINDOW
        }
        _ => BUTTON_FACE,
    }
}

/// Whether a control is painted on its parent, and is no window of its own.
fn is_graphic(control: &Control) -> bool {
    control.kind.is_graphic() || control.class == "TLabel"
}

/// The controls beside one, in the order of the Tab key.
fn siblings(tree: &Tree, id: Id) -> Vec<Id> {
    let Some(parent) = tree[id].parent else {
        return Vec::new();
    };
    let children = tree[parent].children.iter().copied();
    let mut out: Vec<Id> = children
        .filter(|child| !is_graphic(&tree[*child]))
        .collect();
    out.sort_by_key(|child| tree[*child].tab_order);
    out
}

fn move_in_tab_order(tree: &mut Tree, id: Id, place: i64) {
    let mut order = siblings(tree, id);
    let count = order.len();
    let Ok(place) = usize::try_from(place) else {
        return;
    };
    order.retain(|other| *other != id);
    if order.len() < count {
        order.insert(place.min(order.len()), id);
    }
    for (place, id) in order.into_iter().enumerate() {
        tree[id].tab_order = place as i32;
    }
}

/// The controls in a control as Delphi counts them: those painted on it come first.
fn children(tree: &Tree, id: Id) -> Vec<Id> {
    let mut out = tree[id].children.clone();
    out.sort_by_key(|child| !is_graphic(&tree[*child]));
    out
}

/// How much of each side the border of a control takes.
fn border(control: &Control) -> i32 {
    let has_border = match control.kind {
        Kind::Edit | Kind::Memo | Kind::RichText | Kind::ListBox => !control.look.is_borderless,
        Kind::CheckListBox => matches!(
            control.data,
            Data::CheckList {
                has_border: true,
                ..
            }
        ),
        Kind::FolderTree => true,
        _ => false,
    };
    2 * i32::from(has_border)
}

impl App {
    /// Changes the tree, and shows that soon.
    pub(super) fn change_tree<T>(&self, act: impl FnOnce(&mut Tree) -> T) -> T {
        let mut forms = self.ui.change();
        forms.touch();
        act(&mut forms.tree)
    }

    pub(super) fn read_tree<T>(&self, act: impl FnOnce(&Tree) -> T) -> T {
        act(&self.ui.get().tree)
    }

    pub(super) fn object_or_nil(&mut self, id: Option<Id>) -> ObjectRef {
        id.map(|id| self.object_of(id)).unwrap_or_default()
    }

    /// The control behind an argument, or nothing for `nil`.
    fn control_at(&self, object: ObjectRef) -> Option<Id> {
        self.control_of(object)
    }
}

/// Moves a control, or changes its size.
pub(super) fn set_bounds(call: &mut Call<'_>, id: Id, bounds: Rect) -> Result<()> {
    let kind = call.read_tree(|tree| tree[id].kind);
    if kind == Kind::Form {
        return forms::set_bounds(call, id, bounds);
    }
    call.change_tree(|tree| {
        let before = tree[id].bounds;
        let bounds = match kind {
            // Windows gives it the height of its font.
            Kind::ComboBox => Rect {
                height: before.height,
                ..bounds
            },
            _ => bounds,
        };
        tree.set_bounds(id, bounds);
        if let Some(parent) = tree[id].parent
            && tree[id].align != Align::None
        {
            tree.align_children(parent);
        }
    });
    Ok(())
}

/// Puts a control into another one.
pub(super) fn set_parent(call: &App, id: Id, parent: Option<Id>) -> Result<()> {
    if parent == Some(id) {
        return Err("A control cannot have itself as its parent".into());
    }
    let inside = |tree: &Tree| {
        let mut current = parent;
        while let Some(own) = current {
            if own == id {
                return true;
            }
            current = tree[own].parent;
        }
        false
    };
    if call.read_tree(inside) {
        return Err("A control cannot lie in one of its own children".into());
    }
    let ui = call.ui.clone();
    let mut forms = ui.change();
    forms.tree.set_parent(id, parent);
    if parent.is_some() {
        call.font_changed(&mut forms, id);
    }
    forms.touch();
    Ok(())
}

/// Tells the tree which controls listen for clicks.
pub(super) fn update_events(call: &mut Call<'_>, object: ObjectRef, id: Id) {
    let has = |events: &[&str]| {
        events.iter().any(|event| {
            let proc = call.code.object_handler(object, event);
            proc.unwrap_or_default() != ProcRef::Nil
        })
    };
    let is_clickable = has(&["onclick", "ondblclick"]);
    let hears = Hears {
        keys: has(&["onkeydown", "onkeyup"]),
        letters: has(&["onkeypress"]),
        mouse: has(&["onmousedown", "onmousemove", "onmouseup"]),
        opening: has(&["ondropdown"]),
    };
    call.change_tree(|tree| {
        tree[id].look.is_clickable = is_clickable;
        tree[id].look.hears = hears;
        tree[id].look.hears.mouse |= tree[id].look.drags;
    });
}

/// After a control got another name. Its text is its name until it gets another one.
pub(super) fn renamed(
    call: &mut Call<'_>,
    _: ObjectRef,
    id: Id,
    before: &str,
    name: &str,
) -> Result<()> {
    let follows = call.change_tree(|tree| {
        name.clone_into(&mut tree[id].name);
        !matches!(tree[id].kind, Kind::Page | Kind::Notebook) && tree[id].text == before
    });
    if follows {
        set_text(call, id, name)?;
    }
    Ok(())
}

/// Changes the text of a control as its property does.
pub(super) fn set_text(call: &mut Cx<'_>, id: Id, text: &str) -> Result<()> {
    let ui = call.ui.clone();
    let changed = {
        let mut forms = ui.change();
        forms.touch();
        let tree = &mut forms.tree;
        match tree[id].kind {
            Kind::StaticText | Kind::LinkLabel => {
                tree.set_label(id, text, &WindowsMetrics);
                false
            }
            Kind::Edit | Kind::Memo | Kind::RichText => {
                let text = match tree[id].look.letter_case {
                    LetterCase::Any => text.to_owned(),
                    LetterCase::Upper => text.to_uppercase(),
                    LetterCase::Lower => text.to_lowercase(),
                };
                let differs = tree[id].text != text;
                tree.set_edit(id, &text);
                if differs {
                    tree[id].look.is_modified = false;
                }
                differs
            }
            Kind::ComboBox => {
                let Data::List(list) = &tree[id].data else {
                    return Ok(());
                };
                // Only its list changes what a box shows that nothing can be typed in.
                if list.is_editable {
                    tree.set_edit(id, text);
                }
                false
            }
            _ => {
                text.clone_into(&mut tree[id].text);
                false
            }
        }
    };
    match changed {
        true => call.fire(id, "onchange"),
        false => Ok(()),
    }
}

/// Checks a box or a radio button, or unchecks it. This counts as a click.
fn set_checked(call: &mut Call<'_>, id: Id, checked: Option<bool>) -> Result<()> {
    let clicks = call.change_tree(|tree| {
        if tree[id].data == Data::Check(checked) {
            return false;
        }
        let is_radio = tree[id].kind == Kind::RadioButton;
        match (is_radio, checked) {
            (true, Some(true)) => tree.check_radio(id),
            _ => tree[id].data = Data::Check(checked),
        }
        !is_radio || checked == Some(true)
    });
    match clicks {
        true => call.fire(id, "onclick"),
        false => Ok(()),
    }
}

/// The units of the text of a control, and the selected part of it.
fn selected(tree: &Tree, id: Id) -> (Vec<u16>, usize, usize) {
    let units: Vec<u16> = tree[id].text.encode_utf16().collect();
    let selection = tree[id].look.selection;
    let start = selection.start.min(units.len());
    let end = (start + selection.length).min(units.len());
    (units, start, end)
}

pub(super) fn select(tree: &mut Tree, id: Id, start: usize, length: usize) {
    let count = tree[id].text.encode_utf16().count();
    let selection = &mut tree[id].look.selection;
    selection.start = start.min(count);
    selection.length = length.min(count - selection.start);
    selection.revision = selection.revision.wrapping_add(1);
}

/// Puts a text into the place of the selected one.
fn replace_selected(call: &mut Call<'_>, id: Id, text: &str) -> Result<()> {
    let is_empty = call.change_tree(|tree| {
        let (mut units, start, end) = selected(tree, id);
        if start == end && text.is_empty() {
            return true;
        }
        let new: Vec<u16> = text.encode_utf16().collect();
        let place = start + new.len();
        units.splice(start..end, new);
        tree.set_edit(id, &String::from_utf16_lossy(&units));
        tree[id].look.is_modified = true;
        select(tree, id, place, 0);
        false
    });
    match is_empty {
        true => Ok(()),
        false => call.fire(id, "onchange"),
    }
}

pub(super) fn method(call: &mut Call<'_>, object: ObjectRef, id: Id, key: &str) -> Found {
    let kind = call.read_tree(|tree| tree[id].kind);
    if kind == Kind::LinkLabel {
        call.change_tree(|tree| tree.show_link_labels(&WindowsMetrics));
    }
    if kind == Kind::Form
        && let Some(value) = forms::method(call, object, id, key)?
    {
        return Ok(Some(value));
    }
    if kind == Kind::FolderTree
        && let Some(value) = folders::method(call, id, key)?
    {
        return Ok(Some(value));
    }
    match key {
        "bringtofront" | "sendtoback" => call.change_tree(|tree| {
            let Some(parent) = tree[id].parent.filter(|_| kind != Kind::Page) else {
                return;
            };
            let children = &mut tree[parent].children;
            children.retain(|child| *child != id);
            let place = match key {
                "sendtoback" => 0,
                _ => children.len(),
            };
            children.insert(place, id);
        }),
        "hide" | "show" => set_visible(call, id, key == "show")?,
        "invalidate" => call.ui.change().touch(),
        "refresh" | "repaint" | "update" => call.ui.show(),
        "setbounds" => {
            let bounds = Rect::new(call.int(0), call.int(1), call.int(2), call.int(3));
            set_bounds(call, id, bounds)?;
        }
        "canfocus" => return Ok(Some(call.read_tree(|tree| can_focus(tree, id)).into())),
        "focused" => {
            let forms = call.ui.get();
            let form = forms.tree.form_of(id);
            let is_focused = form.is_some_and(|form| {
                forms.tree[form].is_visible
                    && matches!(&forms.tree[form].data, Data::Form { active, .. } if *active == Some(id))
            });
            return Ok(Some(is_focused.into()));
        }
        "clear" if kind == Kind::Edit => set_text(call, id, "")?,
        // Windows tells nobody when a text of many lines is replaced.
        "clear" => call.change_tree(|tree| tree.set_edit(id, "")),
        "clearselection" => replace_selected(call, id, "")?,
        "selectall" => call.change_tree(|tree| select(tree, id, 0, usize::MAX)),
        "adjustheight" => {
            let change = call.change_tree(|tree| match kind {
                Kind::LinkLabel => adjust_link_label(tree, id),
                _ => tree.adjust_label_height(id, &WindowsMetrics),
            });
            return Ok(Some(change.into()));
        }
        "adjustheightifcommandlink" => {
            let change = call.change_tree(|tree| adjust_command_link(tree, id));
            return Ok(Some(change.into()));
        }
        "findnextpage" => {
            let current = call.control_at(object_at(call, 0));
            let goes_forward = call.flag(1);
            let next = call.read_tree(|tree| {
                let pages = &tree[id].children;
                let count = pages.len();
                let place = pages.iter().position(|page| Some(*page) == current);
                let place = match (place, goes_forward) {
                    (Some(place), true) => (place + 1) % count,
                    (Some(place), false) => (place + count - 1) % count,
                    (None, true) => 0,
                    (None, false) => count.checked_sub(1)?,
                };
                pages.get(place).copied()
            });
            return Ok(Some(call.object_or_nil(next).into()));
        }
        "addcheckbox" | "addradiobutton" | "addgroup" => {
            let is_group = key == "addgroup";
            let item = Item {
                kind: match key {
                    "addgroup" => ItemKind::Group,
                    "addcheckbox" => ItemKind::Check,
                    _ => ItemKind::Radio,
                },
                caption: call.text(0),
                sub_item: call.text(1),
                level: call.long(2) as u8,
                state: match !is_group && call.flag(3) {
                    true => State::Checked,
                    false => State::Unchecked,
                },
                is_enabled: is_group || call.flag(4),
                has_internal_children: key == "addcheckbox" && call.flag(5),
                follows_parent: key != "addcheckbox" || call.flag(6),
                object: object_at(call, call.args.len() - 1).0,
                ..Item::default()
            };
            let index = call.change_tree(|tree| match &mut tree[id].data {
                Data::CheckList { list, .. } => list.add(item) as i64,
                _ => -1,
            });
            return Ok(Some(index.into()));
        }
        "checkitem" => {
            let (index, operation) = (call.long(0), call.long(1));
            let result = call.change_tree(|tree| {
                let Data::CheckList { list, .. } = &mut tree[id].data else {
                    return Ok(false);
                };
                let index = place("TList", index, list.items.len())?;
                Ok::<_, Error>(list.change(
                    index,
                    match operation {
                        0 => Operation::Uncheck,
                        1 => Operation::Check,
                        _ => Operation::CheckWithChildren,
                    },
                ))
            })?;
            return Ok(Some(result.into()));
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::None))
}

/// Whether a control and all around it, up to its window, can be used.
pub(super) fn can_focus(tree: &Tree, id: Id) -> bool {
    let mut current = id;
    while let Some(parent) = tree[current].parent {
        if !tree[current].is_enabled {
            return false;
        }
        current = parent;
    }
    tree[current].kind == Kind::Form && tree.is_shown(id)
}

pub(super) fn set_visible(call: &mut Call<'_>, id: Id, is_visible: bool) -> Result<()> {
    match call.read_tree(|tree| tree[id].kind) {
        Kind::Form => call.set_form_visible(id, is_visible)?,
        Kind::Page => call.change_tree(|tree| {
            let Some(parent) = tree[id].parent else {
                return;
            };
            if let Data::Notebook(active) = &mut tree[parent].data {
                match is_visible {
                    true => *active = Some(id),
                    false if *active == Some(id) => *active = None,
                    false => {}
                }
            }
        }),
        _ => call.change_tree(|tree| {
            tree[id].is_visible = is_visible;
            if let Some(parent) = tree[id].parent {
                tree.align_children(parent);
            }
        }),
    }
    Ok(())
}

/// Makes a label with links as high as its text. Returns by how much it grew.
pub(super) fn adjust_link_label(tree: &mut Tree, id: Id) -> i32 {
    let text = setup_forms::without_links(&tree[id].text);
    let mut bounds = tree[id].bounds;
    let before = bounds.height;
    bounds.height = WindowsMetrics.height(&text, &tree.font(id), bounds.width.max(1));
    tree.set_bounds(id, bounds);
    bounds.height - before
}

/// Makes a button that is as large as a command as high as its texts need. Returns by how much it grew.
fn adjust_command_link(tree: &mut Tree, id: Id) -> i32 {
    let Data::Button {
        is_command_link: true,
        note,
        ..
    } = &tree[id].data
    else {
        return 0;
    };
    /// The space for the arrow and around the texts, in pixels of a screen with 96 dots per inch.
    const SPACE: (i32, i32) = (41, 20);
    let scale = |size: i32| crate::delphi::mul_div(size, WindowsMetrics.dpi(), 96);
    let own = tree.font(id);
    let title = setup_forms::Font {
        height: crate::delphi::mul_div(own.height, 4, 3),
        ..own.clone()
    };
    let mut bounds = tree[id].bounds;
    let width = (bounds.width - scale(SPACE.0)).max(1);
    let mut height = WindowsMetrics.height(&tree[id].text, &title, width) + scale(SPACE.1);
    if !note.is_empty() {
        height += WindowsMetrics.height(note, &own, width);
    }
    let change = height - bounds.height;
    bounds.height = height;
    tree.set_bounds(id, bounds);
    change
}

pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, id: Id, key: &str) -> Found {
    let kind = call.read_tree(|tree| tree[id].kind);
    if kind == Kind::LinkLabel {
        call.change_tree(|tree| tree.show_link_labels(&WindowsMetrics));
    }
    if kind == Kind::Form
        && let Some(value) = forms::get(call, object, id, key)?
    {
        return Ok(Some(value));
    }
    if kind == Kind::FolderTree
        && let Some(value) = folders::get(call, id, key)?
    {
        return Ok(Some(value));
    }
    // Objects first, which may have to be created.
    match key {
        "font" => {
            let font = call.part(object, "font", "TFont", || Body::ControlFont(id))?;
            return Ok(Some(font.into()));
        }
        "lines" | "items" => {
            let name = if key == "lines" { "lines" } else { "items" };
            let part = call.part(object, name, "TStrings", || Body::Items(id))?;
            return Ok(Some(part.into()));
        }
        "bitmap" | "pngimage" => {
            return Ok(Some(
                call.control_picture(object, id, key == "pngimage")?.into(),
            ));
        }
        "parent" => {
            let parent = call.read_tree(|tree| tree[id].parent);
            return Ok(Some(call.object_or_nil(parent).into()));
        }
        "notebook" => {
            let parent = call.read_tree(|tree| {
                let parent = tree[id].parent?;
                (tree[parent].kind == Kind::Notebook).then_some(parent)
            });
            return Ok(Some(call.object_or_nil(parent).into()));
        }
        "controls" | "pages" => {
            let list = call.read_tree(|tree| match key {
                "pages" => tree[id].children.clone(),
                _ => children(tree, id),
            });
            let child = list[place("TList", call.long(0), list.len())?];
            return Ok(Some(call.object_of(child).into()));
        }
        "activepage" => {
            let active = call.read_tree(|tree| match tree[id].data {
                Data::Notebook(active) => active,
                _ => None,
            });
            return Ok(Some(call.object_or_nil(active).into()));
        }
        "focuscontrol" => {
            let control = call.read_tree(|tree| match tree[id].data {
                Data::Text { focus_control, .. } => focus_control,
                _ => None,
            });
            return Ok(Some(call.object_or_nil(control).into()));
        }
        "handle" => {
            if kind != Kind::Form {
                return Ok(Some((super::handles::handle(call, id)? as i64).into()));
            }
            let handle = call.ui.change().window_of(id);
            return Ok(Some((handle as i64).into()));
        }
        _ => {}
    }
    if let Some(value) = call.object(object)?.values.get(key) {
        return Ok(Some(value.clone()));
    }
    if let Some(value) = call.read_tree(|tree| designed(tree, id, key))
        && key != "color"
    {
        return Ok(Some(value.into()));
    }
    let own = call.object(object)?;
    let set = |sets: &[u8]| Value::Set(sets.to_vec().into());
    let forms = call.ui.get();
    let tree = &forms.tree;
    let control = &tree[id];
    let value: Value = match key {
        "left" => control.bounds.left.into(),
        "top" => control.bounds.top.into(),
        "width" => control.bounds.width.into(),
        "height" => control.bounds.height.into(),
        "clientwidth" => (control.bounds.width - 2 * border(control)).max(0).into(),
        "clientheight" => (control.bounds.height - 2 * border(control)).max(0).into(),
        "hint" => control.hint.as_str().into(),
        "showhint" => control.shows_hint.into(),
        "align" if kind == Kind::Page => (Align::Client as i64).into(),
        "align" => (control.align as i64).into(),
        "visible" => is_visible(tree, id).into(),
        "enabled" => control.is_enabled.into(),
        "showing" => {
            (tree.is_shown(id) && tree.form_of(id).is_some_and(|form| tree[form].is_visible)).into()
        }
        "cursor" => control.look.cursor.into(),
        "styleelements" => set(&[7]),
        "stylename" => "".into(),
        "anchors" => set(&[control.anchors.bits()]),
        "taborder" => {
            let order = siblings(tree, id);
            let place = order.iter().position(|other| *other == id);
            place.map_or(-1, |place| place as i64).into()
        }
        // The Tab key goes to the button of a group that is chosen.
        "tabstop" if kind == Kind::RadioButton => (control.data == Data::Check(Some(true))).into(),
        "tabstop" => control.is_tab_stop.into(),
        "controlcount" => (control.children.len() as i64).into(),
        "pagecount" => (control.children.len() as i64).into(),
        "pageindex" => {
            let pages = control.parent.map(|parent| &tree[parent]);
            let pages = pages.filter(|parent| parent.kind == Kind::Notebook);
            let place = pages.and_then(|own| own.children.iter().position(|page| *page == id));
            place.map_or(-1, |place| place as i64).into()
        }
        "caption" | "text" => match &control.data {
            Data::List(list) if kind == Kind::ComboBox && !list.is_editable => {
                let item = list.index.and_then(|index| list.items.get(index));
                item.map_or("", String::as_str).into()
            }
            Data::Edit { rtf: Some(rtf), .. } => document_text(rtf).into(),
            _ => control.text.as_str().into(),
        },
        "color" => graphics::script_color(color(tree, id)).into(),
        "parentcolor" => {
            let has_own = has_own_color(kind) || kind == Kind::Panel;
            (control.color.is_none() && !has_own && designed(tree, id, "color").is_none()).into()
        }
        "parentfont" => control.font.is_none().into(),
        "alignment" => match (kind, control.look.alignment) {
            // The box is at the left of its text.
            (Kind::CheckBox | Kind::RadioButton, _) => 1.into(),
            (Kind::Panel, _) if !own.values.contains_key("alignment") => 2.into(),
            (_, alignment) => (alignment as i64).into(),
        },
        "charcase" => (control.look.letter_case as i64).into(),
        "modified" => control.look.is_modified.into(),
        "sellength" => {
            let (_, start, end) = selected(tree, id);
            ((end - start) as i64).into()
        }
        "selstart" => (selected(tree, id).1 as i64).into(),
        "seltext" => {
            let (units, start, end) = selected(tree, id);
            Value::Wide(units[start..end].to_vec().into())
        }
        "shape" => (control.look.shape as i64).into(),
        "bevelouter" => match control.look.has_edge {
            true => 2.into(),
            false => 0.into(),
        },
        "parentbackground" => matches!(kind, Kind::Panel | Kind::BitmapButton).into(),
        "bevelinner" | "borderwidth" => 0.into(),
        "bevelwidth" => 1.into(),
        "modalresult" if kind == Kind::BitmapButton => control.look.button.modal_result.into(),
        "default" if kind == Kind::BitmapButton => control.look.button.is_default.into(),
        "cancel" if kind == Kind::BitmapButton => control.look.button.is_cancel.into(),
        "dragmode" => i64::from(control.look.drags).into(),
        "dragcursor" => control.look.drag_cursor.into(),
        "wantreturns" => (!control.look.leaves_returns).into(),
        "wanttabs" => match control.data {
            Data::CheckList { wants_tabs, .. } => wants_tabs.into(),
            _ => control.look.wants_tabs.into(),
        },
        "borderstyle" => {
            let is_borderless = match control.data {
                Data::CheckList { has_border, .. } => !has_border,
                _ => control.look.is_borderless || kind == Kind::Panel,
            };
            i64::from(!is_borderless).into()
        }
        _ => match get_data(call, control, key)? {
            Some(value) => value,
            None => {
                let mut defaults = QUIET.iter().chain(FIXED);
                let Some((_, value)) = defaults.find(|(name, _)| *name == key) else {
                    return Ok(None);
                };
                (*value).into()
            }
        },
    };
    Ok(Some(value))
}

fn is_visible(tree: &Tree, id: Id) -> bool {
    let control = &tree[id];
    match control.parent.map(|parent| &tree[parent].data) {
        Some(Data::Notebook(active)) if control.kind == Kind::Page => *active == Some(id),
        _ => control.is_visible,
    }
}

/// Reads what only some kinds of controls have.
fn get_data(call: &Call<'_>, control: &Control, key: &str) -> Result<Option<Value>> {
    Ok(Some(match &control.data {
        Data::Check(checked) => match key {
            "checked" => (*checked == Some(true)).into(),
            "state" => match checked {
                Some(checked) => i64::from(*checked).into(),
                None => 2.into(),
            },
            _ => return Ok(None),
        },
        Data::Button {
            is_default,
            is_cancel,
            modal_result,
            is_command_link,
            note,
        } => match key {
            "default" => (*is_default).into(),
            "cancel" => (*is_cancel).into(),
            "modalresult" => (*modal_result).into(),
            "style" => i64::from(*is_command_link).into(),
            "commandlinkhint" => note.as_str().into(),
            _ => return Ok(None),
        },
        Data::Edit {
            is_read_only,
            is_password,
            wraps,
            max_length,
            has_horizontal_scroll_bar,
            has_vertical_scroll_bar,
            ..
        } => match key {
            "readonly" => (*is_read_only).into(),
            "password" => (*is_password).into(),
            "passwordchar" => match is_password {
                true => u32::from('*').into(),
                false => 0.into(),
            },
            "wordwrap" => (*wraps).into(),
            "maxlength" => (*max_length).into(),
            "scrollbars" => (i64::from(*has_horizontal_scroll_bar)
                | i64::from(*has_vertical_scroll_bar) << 1)
                .into(),
            "autosize" => true.into(),
            _ => return Ok(None),
        },
        Data::Text {
            is_auto_size,
            wraps,
            has_mnemonic,
            ..
        } => match key {
            "autosize" => (*is_auto_size).into(),
            "wordwrap" => (*wraps).into(),
            "showaccelchar" => (*has_mnemonic).into(),
            _ => return Ok(None),
        },
        Data::List(list) => match key {
            "itemindex" => list.index.map_or(-1, |index| index as i64).into(),
            "sorted" => list.is_sorted.into(),
            "multiselect" => list.selects_many.into(),
            "maxlength" => list.max_length.into(),
            "selcount" => match list.selects_many {
                true => (list.selected.len() as i64).into(),
                false => (-1).into(),
            },
            "selected" => {
                let index = place(control.class, call.long(0), list.items.len())?;
                match list.selects_many {
                    true => list.selected.contains(&index).into(),
                    false => (list.index == Some(index)).into(),
                }
            }
            // Lists have the first of their styles, and boxes that of the ones that cannot be typed in.
            "style" => match control.kind == Kind::ComboBox && !list.is_editable {
                true => 2.into(),
                false => 0.into(),
            },
            _ => return Ok(None),
        },
        Data::CheckList {
            list,
            selected,
            shows_lines,
            min_item_height,
            ..
        } => match key {
            "itemindex" => selected.map_or(-1, |index| index as i64).into(),
            "selcount" => (-1).into(),
            "showlines" => (*shows_lines).into(),
            "minitemheight" => (*min_item_height).into(),
            "requireradioselection" => list.requires_radio_selection.into(),
            "selected" | "checked" | "state" | "itemcaption" | "itemenabled" | "itemlevel"
            | "itemobject" | "itemsubitem" | "itemfontstyle" | "subitemfontstyle" => {
                let class = match key {
                    "itemcaption" => "TListBoxStrings",
                    _ => "TList",
                };
                let index = place(class, call.long(0), list.items.len())?;
                let item = &list.items[index];
                match key {
                    "selected" => (*selected == Some(index)).into(),
                    "checked" => (item.state != State::Unchecked).into(),
                    "state" => (item.state as i64).into(),
                    "itemcaption" => item.caption.as_str().into(),
                    "itemenabled" => item.is_enabled.into(),
                    "itemlevel" => i64::from(item.level).into(),
                    "itemobject" => ObjectRef(item.object).into(),
                    "itemsubitem" => item.sub_item.as_str().into(),
                    "itemfontstyle" => graphics::style_set(item.style),
                    _ => graphics::style_set(item.sub_style),
                }
            }
            _ => return Ok(None),
        },
        Data::Image(image) => match key {
            "autosize" => false.into(),
            "backcolor" => image
                .back_color
                .map_or(NO_COLOR, graphics::script_color)
                .into(),
            "center" => image.is_centered.into(),
            "stretch" => image.stretches.into(),
            "replacecolor" | "replacewithcolor" => NO_COLOR.into(),
            _ => return Ok(None),
        },
        Data::Progress {
            minimum,
            maximum,
            position,
            state,
            is_marquee,
        } => match key {
            "min" => (*minimum).into(),
            "max" => (*maximum).into(),
            "position" => (*position).into(),
            "state" => (*state as i64).into(),
            "style" => i64::from(*is_marquee).into(),
            _ => return Ok(None),
        },
        Data::None if key == "style" => 0.into(),
        _ => return Ok(None),
    }))
}

fn anchors_of(value: &Value) -> Anchors {
    let bits = match value {
        Value::Set(bytes) => bytes.first().copied().unwrap_or_default(),
        _ => 0,
    };
    Anchors::from_bits_truncate(bits)
}

pub(super) fn set(call: &mut Call<'_>, object: ObjectRef, id: Id, key: &str) -> Done {
    let kind = call.read_tree(|tree| tree[id].kind);
    if kind == Kind::LinkLabel {
        call.change_tree(|tree| tree.show_link_labels(&WindowsMetrics));
    }
    if kind == Kind::Form && forms::set(call, object, id, key)? {
        return Ok(true);
    }
    if kind == Kind::FolderTree && folders::set(call, id, key)? {
        return Ok(true);
    }
    let last = call.args.len().saturating_sub(1);
    let value = call.args.last().cloned().unwrap_or_default();
    let (number, flag) = (call.long(last), call.flag(last));
    let small = number as i32;
    if let Some((_, fixed)) = FIXED.iter().find(|(name, _)| *name == key) {
        return Ok(number == *fixed || (*fixed == 0 && !flag && number == 0));
    }
    let is_designed = call.read_tree(|tree| designed(tree, id, key).is_some());
    let is_radio_stop = key == "tabstop" && kind == Kind::RadioButton;
    if key != "color" && is_designed || is_radio_stop {
        let own = call.object_mut(object)?;
        own.values.insert(key.to_owned(), value.clone());
    }
    match key {
        "left" | "top" | "width" | "height" | "clientwidth" | "clientheight" => {
            let (mut bounds, border) = call.read_tree(|tree| (tree[id].bounds, border(&tree[id])));
            match key {
                "left" => bounds.left = small,
                "top" => bounds.top = small,
                "width" => bounds.width = small,
                "height" => bounds.height = small,
                "clientwidth" => bounds.width = small + 2 * border,
                _ => bounds.height = small + 2 * border,
            }
            set_bounds(call, id, bounds)?;
        }
        "hint" => {
            let text = call.text(last);
            call.change_tree(|tree| tree[id].hint = text);
        }
        "showhint" => call.change_tree(|tree| tree[id].shows_hint = flag),
        "align" => call.change_tree(|tree| {
            let align = match number {
                1 => Align::Top,
                2 => Align::Bottom,
                3 => Align::Left,
                4 => Align::Right,
                5 => Align::Client,
                _ => Align::None,
            };
            tree.set_align(id, align);
        }),
        "anchors" => call.change_tree(|tree| tree[id].anchors = anchors_of(&value)),
        "visible" => set_visible(call, id, flag)?,
        "enabled" => call.change_tree(|tree| tree[id].is_enabled = flag),
        "cursor" => call.change_tree(|tree| tree[id].look.cursor = small),
        "parent" => {
            let parent = call.control_at(object_at(call, last));
            set_parent(call, id, parent)?;
        }
        "notebook" => {
            let parent = call.control_at(object_at(call, last));
            set_parent(call, id, parent)?;
        }
        "pageindex" => call.change_tree(|tree| {
            let Some(parent) = tree[id].parent else {
                return;
            };
            let pages = &mut tree[parent].children;
            pages.retain(|page| *page != id);
            let place = usize::try_from(number).unwrap_or_default().min(pages.len());
            pages.insert(place, id);
        }),
        "activepage" => {
            let page = call.control_at(object_at(call, last));
            call.change_tree(|tree| {
                if page.is_some_and(|page| tree[page].parent != Some(id)) {
                    return;
                }
                if let Data::Notebook(active) = &mut tree[id].data {
                    *active = page;
                }
            });
        }
        "taborder" => call.change_tree(|tree| move_in_tab_order(tree, id, number)),
        "tabstop" => call.change_tree(|tree| tree[id].is_tab_stop = flag),
        "caption" | "text" => {
            let text = call.text(last);
            set_text(call, id, &text)?;
            // The window gets its title later, and a script that has its handle may ask it at once.
            let has_handle = call.read_tree(|tree| {
                matches!(
                    tree[id].data,
                    Data::Form {
                        keeps_window: true,
                        ..
                    }
                )
            });
            if has_handle {
                let window = call.ui.change().window_of(id);
                setup_win::control_windows::set_title(window, &text);
            }
        }
        "color" => call.change_tree(|tree| tree[id].color = Some(tree_color(number))),
        "parentcolor" => call.change_tree(|tree| {
            tree[id].color = match (flag, has_own_color(kind), tree[id].parent) {
                (true, true, Some(parent)) => Some(color(tree, parent)),
                (true, ..) => None,
                (false, ..) => Some(color(tree, id)),
            };
        }),
        "font" => {
            let source = object_at(call, last);
            let font = call.part(object, "font", "TFont", || Body::ControlFont(id))?;
            graphics::assign(call, font, source)?;
        }
        "parentfont" => {
            let font = call.read_tree(|tree| (!flag).then(|| tree.font(id)));
            call.set_control_font(id, font);
        }
        "lines" | "items" => {
            let name = if key == "lines" { "lines" } else { "items" };
            let source = object_at(call, last);
            let part = call.part(object, name, "TStrings", || Body::Items(id))?;
            super::strings::assign(call, part, source)?;
        }
        "bitmap" | "pngimage" => {
            let source = object_at(call, last);
            let part = call.control_picture(object, id, key == "pngimage")?;
            if !graphics::assign(call, part, source)? {
                return Err(Error::from("The object is not a picture").into());
            }
        }
        "alignment" => {
            // The box of a check box stays before its text.
            if matches!(kind, Kind::CheckBox | Kind::RadioButton) {
                return Ok(number == 1);
            }
            call.change_tree(|tree| {
                tree[id].look.alignment = match number {
                    1 => Alignment::Right,
                    2 => Alignment::Center,
                    _ => Alignment::Left,
                }
            });
            if kind == Kind::Panel {
                call.object_mut(object)?
                    .values
                    .insert(key.to_owned(), value);
            }
        }
        "charcase" => {
            let text = call.change_tree(|tree| {
                tree[id].look.letter_case = match number {
                    1 => LetterCase::Upper,
                    2 => LetterCase::Lower,
                    _ => LetterCase::Any,
                };
                tree[id].text.clone()
            });
            set_text(call, id, &text)?;
        }
        "modified" => call.change_tree(|tree| tree[id].look.is_modified = flag),
        "selstart" => call.change_tree(|tree| select(tree, id, small.max(0) as usize, 0)),
        "sellength" => call.change_tree(|tree| {
            let start = tree[id].look.selection.start;
            select(tree, id, start, small.max(0) as usize);
        }),
        "seltext" => {
            let text = call.text(last);
            replace_selected(call, id, &text)?;
        }
        "shape" => call.change_tree(|tree| {
            tree[id].look.shape = match number {
                0 => Shape::Box,
                1 => Shape::Frame,
                2 => Shape::TopLine,
                3 => Shape::BottomLine,
                4 => Shape::LeftLine,
                5 => Shape::RightLine,
                _ => Shape::Spacer,
            }
        }),
        "bevelouter" | "bevelinner" => {
            let own = call.object_mut(object)?;
            own.values.insert(key.to_owned(), value);
            let number = |name: &str, default| {
                let value = own.values.get(name).and_then(Value::as_int);
                value.unwrap_or(default)
            };
            let has_edge = number("bevelouter", 2) != 0 || number("bevelinner", 0) != 0;
            call.change_tree(|tree| tree[id].look.has_edge = has_edge);
        }
        "borderstyle" => call.change_tree(|tree| {
            tree[id].look.is_borderless = number == 0;
            if let Data::CheckList { has_border, .. } = &mut tree[id].data {
                *has_border = number != 0;
            }
        }),
        "dragmode" => {
            call.change_tree(|tree| tree[id].look.drags = number == 1);
            update_events(call, object, id);
        }
        "dragcursor" => call.change_tree(|tree| tree[id].look.drag_cursor = small),
        "wantreturns" => call.change_tree(|tree| tree[id].look.leaves_returns = !flag),
        "usevisualstyle" if kind == Kind::LinkLabel => {
            let is_new = call
                .object(object)?
                .values
                .get(key)
                .and_then(Value::as_bool)
                != Some(flag);
            call.set_quiet(object, key, value, 0)?;
            // The label gets another window, which is there only once it is shown again.
            call.change_tree(|tree| {
                if let Data::Text { has_window, .. } = &mut tree[id].data
                    && is_new
                {
                    *has_window = false;
                }
                tree.show_link_labels(&WindowsMetrics);
            });
        }
        "wanttabs" => call.change_tree(|tree| match &mut tree[id].data {
            Data::CheckList { wants_tabs, .. } => *wants_tabs = flag,
            _ => tree[id].look.wants_tabs = flag,
        }),
        "borderwidth" | "stylename" | "styleelements" => {
            call.set_quiet(object, key, value, 0)?;
        }
        "bevelwidth" => call.set_quiet(object, key, value, 1)?,
        "modalresult" if kind == Kind::BitmapButton => {
            call.change_tree(|tree| tree[id].look.button.modal_result = small);
        }
        "default" if kind == Kind::BitmapButton => {
            call.change_tree(|tree| tree[id].look.button.is_default = flag);
        }
        "cancel" if kind == Kind::BitmapButton => {
            call.change_tree(|tree| tree[id].look.button.is_cancel = flag);
        }
        "checked" if kind != Kind::CheckListBox => set_checked(call, id, Some(flag))?,
        "state" if kind == Kind::CheckBox => set_checked(
            call,
            id,
            match number {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
        )?,
        "allowgrayed" => {
            call.change_tree(|tree| tree[id].look.allows_neither = flag);
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), value);
        }
        "replacecolor" | "replacewithcolor" => {
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), value);
            call.show_picture(id)?;
        }
        "autosize" if matches!(kind, Kind::Image | Kind::BitmapButton) => {
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), i64::from(flag).into());
            call.show_picture(id)?;
        }
        "autosize" if kind == Kind::Edit => {
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), value);
        }
        "rtftext" => {
            let bytes = call.bytes(last);
            call.change_tree(|tree| set_document(tree, id, bytes));
        }
        _ => {
            let is_done = set_data(call, id, key, last)?;
            if !is_done {
                let Some((_, default)) = QUIET.iter().find(|(name, _)| *name == key) else {
                    return Ok(false);
                };
                call.set_quiet(object, key, value, *default)?;
            }
        }
    }
    Ok(true)
}

/// Writes what only some kinds of controls have.
fn set_data(call: &mut Call<'_>, id: Id, key: &str, last: usize) -> Result<bool> {
    let (number, flag, text) = (call.long(last), call.flag(last), call.text(last));
    let small = number as i32;
    let first = call.long(0);
    let style = graphics::style_of(&call.args[last]);
    let object = object_at(call, last);
    let mut adjusts = false;
    let is_done = call.change_tree(|tree| -> Result<bool> {
        let (kind, class) = (tree[id].kind, tree[id].class);
        match &mut tree[id].data {
            Data::Button {
                is_default,
                is_cancel,
                modal_result,
                is_command_link,
                note,
            } => match key {
                "default" => *is_default = flag,
                "cancel" => *is_cancel = flag,
                "modalresult" => *modal_result = small,
                // A button with a list is not there.
                "style" if number < 2 => *is_command_link = number == 1,
                "commandlinkhint" => *note = text,
                _ => return Ok(false),
            },
            Data::Edit {
                is_read_only,
                is_password,
                wraps,
                max_length,
                has_horizontal_scroll_bar,
                has_vertical_scroll_bar,
                ..
            } => match key {
                "readonly" => *is_read_only = flag,
                "password" => *is_password = flag,
                "passwordchar" => *is_password = number != 0,
                "wordwrap" => *wraps = flag,
                "maxlength" => *max_length = small.max(0) as u32,
                "scrollbars" => {
                    *has_horizontal_scroll_bar = number & 1 != 0;
                    *has_vertical_scroll_bar = number & 2 != 0;
                }
                _ => return Ok(false),
            },
            Data::Text {
                is_auto_size,
                wraps,
                has_mnemonic,
                focus_control,
                ..
            } => {
                match key {
                    "autosize" => *is_auto_size = flag,
                    "wordwrap" => *wraps = flag,
                    "showaccelchar" => *has_mnemonic = flag,
                    "focuscontrol" => {
                        *focus_control = None;
                        return Ok(true);
                    }
                    _ => return Ok(false),
                }
                adjusts = true;
            }
            Data::List(list) => match key {
                "itemindex" => {
                    let index = usize::try_from(number).ok();
                    let index = index.filter(|index| *index < list.items.len());
                    if index.is_none() && number > 0 && kind == Kind::ListBox {
                        return Ok(true);
                    }
                    list.index = index;
                    let item = list.index.map(|index| list.items[index].clone());
                    if kind == Kind::ComboBox {
                        let index = list.index;
                        tree.set_edit(id, &item.unwrap_or_default());
                        if let Data::List(list) = &mut tree[id].data {
                            list.index = index;
                        }
                    }
                }
                "sorted" => {
                    list.is_sorted = flag;
                    if flag {
                        sort(list);
                    }
                }
                "multiselect" => {
                    list.selects_many = flag;
                    list.selected = list.index.filter(|_| flag).into_iter().collect();
                }
                "maxlength" => list.max_length = small.max(0) as u32,
                "selected" => {
                    let index = place(class, first, list.items.len())?;
                    if list.selects_many {
                        list.index = Some(index);
                        list.selected.retain(|own| *own != index);
                        if flag {
                            list.selected.push(index);
                            list.selected.sort_unstable();
                        }
                    } else {
                        list.index = flag.then_some(index);
                    }
                }
                "style" if kind == Kind::ComboBox && matches!(number, 0 | 2) => {
                    list.is_editable = number == 0;
                }
                "style" if kind == Kind::ListBox => return Ok(number == 0),
                _ => return Ok(false),
            },
            Data::CheckList {
                list,
                selected,
                shows_lines,
                min_item_height,
                ..
            } => match key {
                "itemindex" => {
                    let index = usize::try_from(number).ok();
                    *selected = index.filter(|index| *index < list.items.len());
                }
                "showlines" => *shows_lines = flag,
                "minitemheight" => *min_item_height = small,
                "requireradioselection" => list.requires_radio_selection = flag,
                "selected" | "checked" | "itemcaption" | "itemenabled" | "itemobject"
                | "itemsubitem" | "itemfontstyle" | "subitemfontstyle" => {
                    let index = place("TList", first, list.items.len())?;
                    let item = &mut list.items[index];
                    match key {
                        "selected" => *selected = flag.then_some(index),
                        "checked" => list.set_checked(index, flag),
                        "itemcaption" => item.caption = text,
                        "itemenabled" => item.is_enabled = flag,
                        "itemobject" => item.object = object.0,
                        "itemsubitem" => item.sub_item = text,
                        "itemfontstyle" => item.style = style,
                        _ => item.sub_style = style,
                    }
                }
                _ => return Ok(false),
            },
            Data::Image(ImageBox {
                back_color,
                stretches,
                is_centered,
                ..
            }) => match key {
                "backcolor" => {
                    *back_color = (small != NO_COLOR).then(|| tree_color(number));
                }
                "center" => *is_centered = flag,
                "stretch" => *stretches = flag,
                _ => return Ok(false),
            },
            Data::Progress {
                minimum,
                maximum,
                position,
                state,
                is_marquee,
            } => {
                match key {
                    "min" => *minimum = small,
                    "max" => *maximum = small,
                    "position" => *position = small,
                    "state" => {
                        *state = match number {
                            1 => ProgressState::Error,
                            2 => ProgressState::Paused,
                            _ => ProgressState::Normal,
                        }
                    }
                    "style" => *is_marquee = number == 1,
                    _ => return Ok(false),
                }
                *position = (*position).min(*maximum).max(*minimum);
            }
            // How deep a bevel looks.
            Data::None if key == "style" => {}
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    if is_done && key == "focuscontrol" {
        let control = call.control_at(object);
        call.change_tree(|tree| {
            if let Data::Text { focus_control, .. } = &mut tree[id].data {
                *focus_control = control;
            }
        });
    }
    if adjusts {
        call.change_tree(|tree| tree.adjust_label(id, &WindowsMetrics));
    }
    Ok(is_done)
}

fn sort(list: &mut setup_forms::ListBox) {
    let selected = list.index.and_then(|index| list.items.get(index).cloned());
    list.objects.resize(list.items.len(), 0);
    let items = std::mem::take(&mut list.items);
    let mut pairs: Vec<(String, i64)> = items.into_iter().zip(list.objects.drain(..)).collect();
    pairs.sort_by(|(a, _), (b, _)| setup_win::text::compare(a, b, false));
    (list.items, list.objects) = pairs.into_iter().unzip();
    list.index = selected.and_then(|text| list.items.iter().position(|item| *item == text));
}

/// The text of a document without its styles.
pub(super) fn document_text(document: &[u8]) -> String {
    let decode =
        |code_page: u32, text: &[u8]| String::from_utf16_lossy(&system::decode(code_page, text));
    match rich_text::is_rtf(document) {
        true => rich_text::plain_text(&rich_text::read_rtf(document, &decode)),
        false => rich_text::decode_text(document, &decode),
    }
}

/// Shows a document with styles.
pub(super) fn set_document(tree: &mut Tree, id: Id, document: Vec<u8>) {
    tree.set_edit(id, "");
    if let Data::Edit { rtf, revision, .. } = &mut tree[id].data {
        *rtf = Some(document);
        *revision = revision.wrapping_add(1);
    }
}
