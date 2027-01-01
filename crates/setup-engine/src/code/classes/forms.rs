// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Windows as a script sees them, and its own ones.

use pascal_script::vm::{self, ObjectRef, Value};
use setup_forms::{Control, Data, Frame, Id, Kind, Rect, Tree, modal_result};
use setup_win::system;

use super::{Body, controls, object_at};
use crate::{
    Result,
    app::{App, Cx},
    code::call::Call,
    delphi::mul_div,
    events::CloseAction,
    forms::WindowsMetrics,
};

type Found = std::result::Result<Option<Value>, vm::Error>;

/// Properties that change nothing here, with the value that they have at first.
const QUIET: &[(&str, i64)] = &[("popupmode", 0), ("popupparent", 0)];

/// Properties that can only have the value that they have at first.
const FIXED: &[(&str, i64)] = &[("autoscroll", 0), ("formstyle", 0), ("position", 0)];

/// Creates an empty window.
pub(super) fn create(call: &mut Call<'_>, class: &'static str) -> Id {
    let mut control = Control::new(Kind::Form, class, "");
    control.is_visible = false;
    control.bounds = Rect::new(0, 0, 320, 240);
    let mut forms = call.ui.change();
    let reads_right_to_left = forms.style.right_to_left;
    if let Data::Form {
        is_resizable,
        can_minimize,
        is_dialog,
        right_to_left,
        flips,
        centers,
        ..
    } = &mut control.data
    {
        (*is_resizable, *can_minimize, *is_dialog) = (true, true, false);
        *right_to_left = reads_right_to_left;
        *flips = class == "TSetupForm" && reads_right_to_left;
        *centers = class == "TSetupForm";
    }
    forms.tree.add(control)
}

/// Creates a window with the look of the wizard. Its size is that of its inside.
pub(in crate::code) fn create_custom_form(call: &mut Call<'_>) -> Result<ObjectRef> {
    let (width, height) = (call.int(0), call.int(1));
    let (keeps_width, keeps_height) = (call.flag(2), call.flag(3));
    let id = create(call, "TSetupForm");
    let object = call.code.objects.add("TSetupForm", Body::Control(id));
    let ui = call.ui.clone();
    let mut guard = ui.change();
    let forms = &mut *guard;
    let (font, scale) = forms.style.scale(&WindowsMetrics);
    let (percent_x, percent_y) = forms.style.size_percent;
    let size = (scale.x(width), scale.y(height));
    let mut bounds = Rect::new(0, 0, size.0, size.1);
    if !keeps_width && percent_x > 100 {
        bounds.width = mul_div(bounds.width, percent_x, 100);
    }
    if !keeps_height && percent_y > 100 {
        bounds.height = mul_div(bounds.height, percent_y, 100);
    }
    forms.tree[id].font = Some(font);
    if let Data::Form {
        is_resizable,
        can_minimize,
        is_dialog,
        base_size,
        ..
    } = &mut forms.tree[id].data
    {
        (*is_resizable, *can_minimize, *is_dialog) = (false, false, true);
        *base_size = size;
    }
    forms.tree.set_bounds(id, bounds);
    drop(guard);
    let own = call.code.objects.get_mut(object);
    if let Some(own) = own {
        own.values.insert("keepsizex".into(), keeps_width.into());
        own.values.insert("keepsizey".into(), keeps_height.into());
        own.values.insert("popupmode".into(), 1.into());
        own.values.insert("position".into(), 2.into());
    }
    Ok(object)
}

/// How much larger a window is than its inside.
fn frame(tree: &Tree, id: Id) -> (i32, i32) {
    match tree[id].data {
        Data::Form {
            frame: Frame::None, ..
        } => (0, 0),
        Data::Form {
            is_resizable,
            is_dialog,
            ..
        } => system::frame_size(is_resizable, is_dialog),
        _ => (0, 0),
    }
}

/// Where a window is or will be, with its frame.
fn outer_bounds(tree: &Tree, id: Id) -> Rect {
    let (x, y) = frame(tree, id);
    let (width, height) = (tree[id].bounds.width + x, tree[id].bounds.height + y);
    let place = match tree[id].data {
        Data::Form { place, .. } => place,
        _ => None,
    };
    let (left, top) = place.unwrap_or_else(|| {
        let [left, top, all_width, all_height] = system::work_area();
        (
            (left + (all_width - width) / 2).max(left),
            (top + (all_height - height) / 2).max(top),
        )
    });
    Rect::new(left, top, width, height)
}

/// Moves a window, or changes its size with its frame.
pub(super) fn set_bounds(call: &mut Call<'_>, id: Id, bounds: Rect) -> Result<()> {
    let resized = call.change_tree(|tree| {
        let before = outer_bounds(tree, id);
        let (x, y) = frame(tree, id);
        let mut bounds = bounds;
        if let Data::Form { place, limits, .. } = &mut tree[id].data {
            if (bounds.left, bounds.top) != (before.left, before.top) {
                *place = Some((bounds.left, bounds.top));
            }
            let limit = |size: i32, least: i32, most: i32| {
                let size = if most > 0 { size.min(most) } else { size };
                size.max(least)
            };
            bounds.width = limit(bounds.width, limits[0].0, limits[1].0);
            bounds.height = limit(bounds.height, limits[0].1, limits[1].1);
        }
        let inner = Rect::new(0, 0, bounds.width - x, bounds.height - y);
        let changes = (bounds.width, bounds.height) != (before.width, before.height);
        tree.set_bounds(id, inner);
        changes
    });
    match resized {
        true => call.fire(id, "onresize"),
        false => Ok(()),
    }
}

/// The name of a limit, and its place among them.
fn limit_of(key: &str) -> Option<(usize, bool)> {
    Some(match key {
        "minwidth" => (0, false),
        "minheight" => (0, true),
        "maxwidth" => (1, false),
        "maxheight" => (1, true),
        _ => return None,
    })
}

pub(super) fn get_constraint(call: &Call<'_>, id: Id, key: &str) -> Result<Option<Value>> {
    let forms = call.ui.get();
    let (Some((index, is_height)), Data::Form { limits, .. }) =
        (limit_of(key), &forms.tree[id].data)
    else {
        return Ok(None);
    };
    Ok(Some(match is_height {
        true => limits[index].1.into(),
        false => limits[index].0.into(),
    }))
}

pub(super) fn set_constraint(call: &mut Call<'_>, id: Id, key: &str) -> Result<bool> {
    let value = call.int(0).max(0);
    let Some((index, is_height)) = limit_of(key) else {
        return Ok(false);
    };
    let bounds = call.change_tree(|tree| {
        if let Data::Form { limits, .. } = &mut tree[id].data {
            match is_height {
                true => limits[index].1 = value,
                false => limits[index].0 = value,
            }
        }
        outer_bounds(tree, id)
    });
    set_bounds(call, id, bounds)?;
    Ok(true)
}

fn button_width(call: &Call<'_>, id: Id, captions: &[String]) -> i32 {
    let forms = call.ui.get();
    let scale = forms.style.scale(&WindowsMetrics).1;
    let captions: Vec<&str> = captions.iter().map(String::as_str).collect();
    Tree::button_width(&forms.tree.font(id), scale, &captions, &WindowsMetrics)
}

/// Whether a window is made larger by the percentage of the script, in each direction.
fn grows(call: &Call<'_>, object: ObjectRef) -> Result<(bool, bool)> {
    let (percent_x, percent_y) = call.ui.get().style.size_percent;
    let own = call.object(object)?;
    let keeps = |name: &str| {
        let value = own.values.get(name).and_then(Value::as_bool);
        value.unwrap_or_default()
    };
    Ok((
        percent_x > 100 && !keeps("keepsizex"),
        percent_y > 100 && !keeps("keepsizey"),
    ))
}

pub(super) fn method(call: &mut Call<'_>, object: ObjectRef, id: Id, key: &str) -> Found {
    let value = match key {
        "close" => {
            call.close_form(id)?;
            Value::None
        }
        "show" => {
            call.set_form_visible(id, true)?;
            Value::None
        }
        "hide" => {
            call.set_form_visible(id, false)?;
            Value::None
        }
        "release" => {
            call.free_object(object);
            Value::None
        }
        "showmodal" => call.show_modal(id)?.into(),
        "calculatebuttonwidth" => {
            let captions = call.texts(0);
            button_width(call, id, &captions).into()
        }
        "shouldsizex" => grows(call, object)?.0.into(),
        "shouldsizey" => grows(call, object)?.1.into(),
        "flipandcenterifneeded" => {
            let around = match call.flag(0) {
                true => call.control_of(object_at(call, 1)),
                false => None,
            };
            let is_inside = call.flag(2);
            call.change_tree(|tree| flip_and_center(tree, id, around, is_inside));
            Value::None
        }
        "adjustlabelheight" | "adjustlinklabelheight" => {
            let Some(label) = call.control_of(object_at(call, 0)) else {
                return Err(vm::Error::exception("The label is nil"));
            };
            call.change_tree(|tree| match tree[label].kind {
                Kind::LinkLabel => controls::adjust_link_label(tree, label),
                _ => tree.adjust_label_height(label, &WindowsMetrics),
            })
            .into()
        }
        "inctopdecheight" => {
            let Some(control) = call.control_of(object_at(call, 0)) else {
                return Err(vm::Error::exception("The control is nil"));
            };
            let amount = call.int(1);
            let mut bounds = call.read_tree(|tree| tree[control].bounds);
            bounds.top += amount;
            bounds.height -= amount;
            controls::set_bounds(call, control, bounds)?;
            Value::None
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

fn flip_and_center(tree: &mut Tree, id: Id, around: Option<Id>, is_inside: bool) {
    let own = outer_bounds(tree, id);
    let middle = around.and_then(|around| {
        let form = tree.form_of(around)?;
        if !tree[form].is_visible {
            return None;
        }
        let mut area = outer_bounds(tree, form);
        if around != form || is_inside {
            // The frame is as wide at the left as below.
            let (x, y) = frame(tree, form);
            let (mut left, mut top) = (area.left + x / 2, area.top + y - x / 2);
            let mut current = around;
            while current != form {
                left += tree[current].bounds.left;
                top += tree[current].bounds.top;
                current = tree[current].parent?;
            }
            let size = tree[around].bounds;
            area = Rect::new(left, top, size.width, size.height);
        }
        let [left, top, width, height] = system::work_area();
        let x = area.left + (area.width - own.width) / 2;
        let y = area.top + (area.height - own.height) / 2;
        Some((
            x.min(left + width - own.width).max(left),
            y.min(top + height - own.height).max(top),
        ))
    });
    let Data::Form {
        flips,
        is_flipped,
        centers,
        place,
        ..
    } = &mut tree[id].data
    else {
        return;
    };
    if std::mem::take(centers) {
        *place = middle;
    }
    if std::mem::take(flips) {
        *is_flipped = !*is_flipped;
        tree.flip(id);
    }
}

pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, id: Id, key: &str) -> Found {
    let class = call.object(object)?.class;
    if matches!(class, "TWizardForm" | "TUninstallProgressForm") {
        match key {
            "curpageid" => return Ok(Some(call.wizard.current.0.into())),
            "prevappdir" => return Ok(Some(call.wizard.previous_dir().into())),
            _ => {}
        }
        if let Some(control) = call.read_tree(|tree| tree.find(id, key)) {
            return Ok(Some(call.object_of(control).into()));
        }
    }
    if key == "constraints" {
        let part = call.part(object, "constraints", "TSizeConstraints", || {
            Body::Constraints(id)
        })?;
        return Ok(Some(part.into()));
    }
    if key == "activecontrol" {
        let active = call.read_tree(|tree| match tree[id].data {
            Data::Form { active, .. } => active,
            _ => None,
        });
        let active = active.map(|active| call.object_of(active));
        return Ok(Some(active.unwrap_or_default().into()));
    }
    if let Some(value) = call.object(object)?.values.get(key) {
        return Ok(Some(value.clone()));
    }
    let forms = call.ui.get();
    let tree = &forms.tree;
    let Data::Form {
        is_resizable,
        can_minimize,
        is_dialog,
        frame,
        base_size,
        flips,
        is_flipped,
        centers,
        ..
    } = &tree[id].data
    else {
        return Ok(None);
    };
    Ok(Some(match key {
        "left" | "top" => {
            let is_placed = matches!(tree[id].data, Data::Form { place: Some(_), .. });
            let bounds = outer_bounds(tree, id);
            // It gets its place when it is shown.
            match (is_placed || tree[id].is_visible, key) {
                (false, "left") => tree[id].bounds.left.into(),
                (false, _) => tree[id].bounds.top.into(),
                (true, "left") => bounds.left.into(),
                (true, _) => bounds.top.into(),
            }
        }
        "width" => outer_bounds(tree, id).width.into(),
        "height" => outer_bounds(tree, id).height.into(),
        "active" => {
            let front = tree.forms().iter().rev();
            let front = front.copied().find(|form| tree[*form].is_visible);
            (front == Some(id)).into()
        }
        "borderstyle" => match (is_resizable, is_dialog) {
            _ if *frame == Frame::None => 0.into(),
            (true, _) if *frame == Frame::Tool => 5.into(),
            _ if *frame == Frame::Tool => 4.into(),
            (true, _) => 2.into(),
            (_, true) => 3.into(),
            _ => 1.into(),
        },
        "bordericons" => {
            // A dialog of a script has all of them, though only one is shown.
            let has_all = !matches!(class, "TWizardForm" | "TUninstallProgressForm");
            let bits = 1 | u8::from(*can_minimize || has_all) << 1 | u8::from(has_all) << 2;
            Value::Set(vec![bits].into())
        }
        "extraclientwidth" => (tree[id].bounds.width - base_size.0).into(),
        "extraclientheight" => (tree[id].bounds.height - base_size.1).into(),
        "controlsflipped" => (*is_flipped).into(),
        "flipcontrolsonshow" => (*flips).into(),
        "centeronshow" => (*centers).into(),
        "keypreview" | "keepsizex" | "keepsizey" => false.into(),
        "righttoleft" => forms.style.right_to_left.into(),
        _ => {
            let mut defaults = QUIET.iter().chain(FIXED);
            let Some((_, value)) = defaults.find(|(name, _)| *name == key) else {
                return Ok(None);
            };
            match key {
                "popupparent" => ObjectRef::NIL.into(),
                _ => (*value).into(),
            }
        }
    }))
}

pub(super) fn set(
    call: &mut Call<'_>,
    object: ObjectRef,
    id: Id,
    key: &str,
) -> std::result::Result<bool, vm::Error> {
    let (number, flag) = (call.long(0), call.flag(0));
    if let Some((_, fixed)) = FIXED.iter().find(|(name, _)| *name == key) {
        if number == *fixed && !flag {
            return Ok(true);
        }
        // Windows of a script can also be in the middle, which they are at first.
        if key == "position" && matches!(number, 4 | 5) {
            call.change_tree(|tree| {
                if let Data::Form { place, .. } = &mut tree[id].data {
                    *place = None;
                }
            });
            let value = call.args[0].clone();
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), value);
            return Ok(true);
        }
        return Err(vm::Error::cannot_import(format!(
            "{}.{} := {number}",
            call.object(object)?.class,
            call.name
        )));
    }
    if let Some((_, default)) = QUIET.iter().find(|(name, _)| *name == key) {
        let value = call.args[0].clone();
        call.set_quiet(object, key, value, *default)?;
        return Ok(true);
    }
    match key {
        "left" | "top" | "width" | "height" => {
            let mut bounds = call.read_tree(|tree| outer_bounds(tree, id));
            let value = number as i32;
            match key {
                "left" => bounds.left = value,
                "top" => bounds.top = value,
                "width" => bounds.width = value,
                _ => bounds.height = value,
            }
            set_bounds(call, id, bounds)?;
        }
        "clientwidth" | "clientheight" => {
            let mut bounds = call.read_tree(|tree| outer_bounds(tree, id));
            let (x, y) = call.read_tree(|tree| frame(tree, id));
            match key {
                "clientwidth" => bounds.width = number as i32 + x,
                _ => bounds.height = number as i32 + y,
            }
            set_bounds(call, id, bounds)?;
        }
        "activecontrol" => {
            let control = call.control_of(object_at(call, 0));
            if let Some(control) = control {
                if !call.read_tree(|tree| controls::can_focus(tree, control)) {
                    return Err(vm::Error::exception(
                        "Cannot focus a disabled or invisible window",
                    ));
                }
                call.change_tree(|tree| tree.focus(control));
            } else {
                call.change_tree(|tree| {
                    if let Data::Form { active, .. } = &mut tree[id].data {
                        *active = None;
                    }
                });
            }
        }
        "borderstyle" => {
            call.change_tree(|tree| {
                if let Data::Form {
                    is_resizable,
                    is_dialog,
                    frame,
                    ..
                } = &mut tree[id].data
                {
                    *is_resizable = matches!(number, 2 | 5);
                    *is_dialog = number == 3;
                    *frame = match number {
                        0 => Frame::None,
                        4 | 5 => Frame::Tool,
                        _ => Frame::Normal,
                    };
                }
            });
        }
        "bordericons" => {
            let value = call.args[0].clone();
            let bits = match &value {
                Value::Set(bytes) => bytes.first().copied().unwrap_or_default(),
                _ => 0,
            };
            call.change_tree(|tree| {
                if let Data::Form {
                    can_minimize,
                    can_close,
                    ..
                } = &mut tree[id].data
                {
                    *can_close = bits & 1 != 0;
                    *can_minimize = bits & 3 == 3;
                }
            });
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), value);
        }
        "keypreview" => {
            call.object_mut(object)?
                .values
                .insert(key.to_owned(), flag.into());
        }
        "flipcontrolsonshow" => call.change_tree(|tree| {
            if let Data::Form { flips, .. } = &mut tree[id].data {
                *flips = flag;
            }
        }),
        "centeronshow" => call.change_tree(|tree| {
            if let Data::Form { centers, .. } = &mut tree[id].data {
                *centers = flag;
            }
        }),
        _ => return Ok(false),
    }
    Ok(true)
}

impl Cx<'_> {
    /// Shows a window of the script, and waits until something ends it. Returns what it ends with.
    pub(crate) fn show_modal(&mut self, form: Id) -> Result<i32> {
        if self.ui.get().tree[form].is_visible {
            return Err("Cannot make a visible window modal".into());
        }
        let set = |cx: &Self, is_modal: bool| {
            let mut forms = cx.ui.change();
            forms.modal_results.insert(form, 0);
            match is_modal {
                true => forms.modals.push(form),
                false => forms.modals.retain(|other| *other != form),
            }
            if forms.tree.get(form).is_some()
                && let Data::Form { is_modal: own, .. } = &mut forms.tree[form].data
            {
                *own = is_modal;
            }
        };
        set(self, true);
        let shown = self.set_form_visible(form, true);
        let result = match shown.and_then(|()| self.activate(Some(form))) {
            Ok(()) => self.wait_modal(form),
            Err(error) => {
                set(self, false);
                self.set_form_visible(form, false)?;
                return Err(error);
            }
        };
        let is_there = self.ui.get().tree.get(form).is_some();
        let hidden = match is_there {
            true => self
                .activate(None)
                .and_then(|()| self.set_form_visible(form, false)),
            false => Ok(()),
        };
        set(self, false);
        hidden.map(|()| result)
    }

    fn wait_modal(&mut self, form: Id) -> i32 {
        loop {
            let result_of = |cx: &Self| {
                let results = &cx.ui.get().modal_results;
                results.get(&form).copied().unwrap_or_default()
            };
            let result = match self.wait_input(|cx| result_of(cx) != 0) {
                Some(input) => self.handle(&input),
                None if result_of(self) != 0 => Ok(()),
                None => {
                    self.ui
                        .change()
                        .modal_results
                        .insert(form, modal_result::CANCEL);
                    Ok(())
                }
            };
            if let Err(error) = result {
                self.show_error(&error);
            }
            let result = {
                let forms = self.ui.get();
                match forms.tree.get(form) {
                    Some(_) => forms.modal_results.get(&form).copied().unwrap_or_default(),
                    None => return modal_result::CANCEL,
                }
            };
            if result == 0 {
                continue;
            }
            if !self.ui.get().has_window() {
                return result;
            }
            match self.ask_to_close(form) {
                Ok(CloseAction::None) => {}
                Ok(_) => return result,
                Err(error) => self.show_error(&error),
            }
            self.ui.change().modal_results.insert(form, 0);
        }
    }
}

impl App {
    /// The numbers that sizes of layouts are scaled by.
    pub(in crate::code) fn scale(&self) -> setup_forms::Scale {
        self.ui.get().style.scale(&WindowsMetrics).1
    }
}
