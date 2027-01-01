// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The objects of a script.
//!
//! A script holds the number of an object. Controls live in the tree of windows, and have an object here only for what
//! the tree does not know, such as handlers. A member that is declared but not implemented is an error with its name.

mod controls;
mod folders;
mod forms;
mod graphics;
mod handles;
pub(crate) mod pages;
mod streams;
mod strings;

use std::collections::HashMap;

use pascal_script::{
    inno_classes::{self, is_below},
    vm::{self, ObjectRef, ProcRef, Value},
};
use setup_forms::Id;

pub(super) use self::{
    forms::create_custom_form,
    streams::{Stream, digest_of_stream},
    strings::{set_strings, strings_of},
};
use super::call::{Answer, Call, DONE, answer};
use crate::{
    Error, Result,
    app::{App, Cx},
    string_list::StringList,
};

/// What an object is made of.
#[derive(Debug)]
enum Body {
    /// Nothing but what all objects have.
    None,
    Strings(StringList),
    /// The lines or items of a control.
    Items(Id),
    Stream(Stream),
    Control(Id),
    Page(Box<pages::Page>),
    Font(graphics::Font),
    /// The font of a control.
    ControlFont(Id),
    Pen(graphics::Pen),
    Brush(graphics::Brush),
    Canvas(graphics::Canvas),
    Graphic(graphics::Graphic),
    /// The smallest and largest sizes of a window.
    Constraints(Id),
}

/// An object.
#[derive(Debug)]
struct Object {
    class: &'static str,
    /// The name of a component.
    name: String,
    owner: ObjectRef,
    /// The components that go together with this one.
    components: Vec<ObjectRef>,
    /// The handlers that the script set, by the names of the events in lower case.
    handlers: HashMap<String, ProcRef>,
    /// Properties without an effect, by their names in lower case.
    values: HashMap<String, Value>,
    /// Objects behind properties, by their names in lower case.
    parts: HashMap<&'static str, ObjectRef>,
    body: Body,
}

/// All objects. The numbers of removed ones are not used again.
#[derive(Debug, Default)]
pub(super) struct Objects {
    list: Vec<Option<Object>>,
    controls: HashMap<Id, ObjectRef>,
    /// The windows that stand for controls.
    windows: HashMap<isize, Id>,
    /// What the windows of Setup belong to, once it is there.
    application: ObjectRef,
    /// The number of the next page.
    next_page: i32,
}

impl Objects {
    fn get(&self, object: ObjectRef) -> Option<&Object> {
        let index = usize::try_from(object.0).ok()?.checked_sub(1)?;
        self.list.get(index)?.as_ref()
    }

    fn get_mut(&mut self, object: ObjectRef) -> Option<&mut Object> {
        let index = usize::try_from(object.0).ok()?.checked_sub(1)?;
        self.list.get_mut(index)?.as_mut()
    }

    fn add(&mut self, class: &'static str, body: Body) -> ObjectRef {
        if let Body::Control(id) = body {
            self.controls
                .insert(id, ObjectRef(self.list.len() as u64 + 1));
        }
        self.list.push(Some(Object {
            class,
            name: String::new(),
            owner: ObjectRef::NIL,
            components: Vec::new(),
            handlers: HashMap::new(),
            values: HashMap::new(),
            parts: HashMap::new(),
            body,
        }));
        ObjectRef(self.list.len() as u64)
    }

    fn set_owner(&mut self, object: ObjectRef, owner: ObjectRef) {
        if let Some(own) = self.get_mut(object) {
            let before = std::mem::replace(&mut own.owner, owner);
            if let Some(before) = self.get_mut(before) {
                before.components.retain(|other| *other != object);
            }
        }
        if let Some(owner) = self.get_mut(owner) {
            owner.components.push(object);
        }
    }

    /// The owner of the windows of Setup. Two components without a name come before them, as in the original.
    fn application(&mut self) -> ObjectRef {
        if self.application == ObjectRef::NIL {
            self.application = self.add("TComponent", Body::None);
            for _ in 0..2 {
                let component = self.add("TComponent", Body::None);
                self.set_owner(component, self.application);
            }
        }
        self.application
    }

    /// The component with a name.
    fn find(&self, owner: ObjectRef, name: &str) -> Option<ObjectRef> {
        let owner = self.get(owner)?;
        let has_name = |object: &&ObjectRef| {
            self.get(**object)
                .is_some_and(|object| !name.is_empty() && object.name.eq_ignore_ascii_case(name))
        };
        owner.components.iter().find(has_name).copied()
    }
}

/// The name of a class as the declarations have it.
fn class_name(name: &str) -> Option<&'static str> {
    inno_classes::find(name).map(|(class, _)| class)
}

/// The error for a member that is declared but not implemented.
fn missing<T>(class: &str, name: &str) -> std::result::Result<T, vm::Error> {
    Err(vm::Error::cannot_import(format!("{class}.{name}")))
}

/// Events that not every screen tells of. Where it does not, a handler would wait in vain.
const RARE_EVENTS: &[&str] = &[
    "ondragdrop",
    "ondragover",
    "ondropdown",
    "onenddrag",
    "onkeydown",
    "onkeypress",
    "onkeyup",
    "onmousedown",
    "onmousemove",
    "onmouseup",
    "onstartdrag",
];

impl super::State {
    /// The handler that the script set for an event of a control.
    pub(crate) fn handler(&self, id: Id, event: &str) -> Option<ProcRef> {
        let object = *self.objects.controls.get(&id)?;
        self.object_handler(object, event)
    }

    /// Whether a window hears of the keys of its controls before they do.
    pub(crate) fn previews_keys(&self, form: Id) -> bool {
        let object = self.objects.controls.get(&form);
        let object = object.and_then(|object| self.objects.get(*object));
        let previews = object.and_then(|object| object.values.get("keypreview"));
        previews.and_then(Value::as_int).unwrap_or_default() != 0
    }

    /// The handler that the script set for an event of an object.
    pub(crate) fn object_handler(&self, object: ObjectRef, event: &str) -> Option<ProcRef> {
        self.objects.get(object)?.handlers.get(event).copied()
    }
}

impl App {
    fn object(&self, object: ObjectRef) -> Result<&Object> {
        let found = self.code.objects.get(object);
        found.ok_or_else(|| self.internal_error("The script uses an object that it has freed"))
    }

    fn object_mut(&mut self, object: ObjectRef) -> Result<&mut Object> {
        self.object(object)?;
        Ok(self
            .code
            .objects
            .get_mut(object)
            .expect("the object was just found"))
    }

    /// The object of a control, which is created when it is first asked for.
    pub(crate) fn object_of(&mut self, id: Id) -> ObjectRef {
        if let Some(object) = self.code.objects.controls.get(&id) {
            return *object;
        }
        let (class, name, form) = {
            let forms = self.ui.get();
            let control = &forms.tree[id];
            let form = forms.tree.form_of(id).filter(|form| *form != id);
            (control.class, control.name.clone(), form)
        };
        let object = self.code.objects.add(class, Body::Control(id));
        if let Some(own) = self.code.objects.get_mut(object) {
            // The fields of the class of the wizard have these names, without the letter before them.
            own.name = match form {
                Some(_) if !name.is_empty() => format!("F{name}"),
                _ => name,
            };
        }
        if let Some(form) = form {
            let owner = self.object_of(form);
            self.code.objects.set_owner(object, owner);
        } else if matches!(class, "TWizardForm" | "TUninstallProgressForm") {
            let owner = self.code.objects.application();
            self.code.objects.set_owner(object, owner);
        }
        object
    }

    /// Notes a property that a script set and that has no effect here, and says so in the log.
    pub(super) fn set_quiet(
        &mut self,
        object: ObjectRef,
        key: &str,
        value: Value,
        default: i64,
    ) -> std::result::Result<(), vm::Error> {
        let own = self.object_mut(object)?;
        let class = own.class;
        let is_new = value.as_int().is_none_or(|number| number != default);
        own.values.insert(key.to_owned(), value);
        if is_new && self.code.quiet.insert((class, key.to_owned())) {
            self.log(format!("Property {class}.{key} has no effect"));
        }
        Ok(())
    }

    /// Whether a box for lines keeps the Enter key. Those of the wizard that only show a text do not.
    pub(crate) fn keeps_returns(&self, id: Id) -> bool {
        let object = self.code.objects.controls.get(&id);
        let own = object.and_then(|object| self.code.objects.get(*object));
        let value = own.and_then(|own| own.values.get("wantreturns")?.as_bool());
        value.unwrap_or_else(|| !self.ui.get().tree[id].look.leaves_returns)
    }

    /// Says once in the log that a key was not changed by the script, whose control uses it already.
    pub(crate) fn set_without_effect(&mut self, class: &'static str, event: &str) {
        if self.code.quiet.insert((class, event.to_owned())) {
            self.log(format!("The key that {class}.{event} sets has no effect"));
        }
    }

    /// Notes a property that has no effect, for a script that reads it.
    pub(super) fn store_property(&mut self, id: Id, name: &str, value: Value) {
        let object = self.object_of(id);
        if let Some(own) = self.code.objects.get_mut(object) {
            own.values.insert(name.to_owned(), value);
        }
    }

    /// Creates the objects of all controls of a window, in their order.
    pub(crate) fn create_objects(&mut self, form: Id) -> ObjectRef {
        let ids = {
            let forms = self.ui.get();
            let mut ids = vec![form];
            let mut next = 0;
            while let Some(id) = ids.get(next) {
                let children = forms.tree[*id].children.clone();
                next += 1;
                ids.splice(next..next, children);
            }
            ids
        };
        for id in ids {
            self.object_of(id);
        }
        self.object_of(form)
    }

    /// Whether the object is of a class.
    pub(super) fn is_of(&self, object: ObjectRef, class: &str) -> bool {
        let object = self.code.objects.get(object);
        object.is_some_and(|object| is_below(object.class, class))
    }

    /// The control behind an object.
    pub(super) fn control_of(&self, object: ObjectRef) -> Option<Id> {
        match self.code.objects.get(object)?.body {
            Body::Control(id) => Some(id),
            _ => None,
        }
    }

    /// The control behind an object that must be one.
    pub(super) fn control_id(&self, object: ObjectRef) -> Result<Id> {
        self.object(object)?;
        self.control_of(object)
            .ok_or_else(|| self.internal_error("The object is not a control"))
    }

    /// An object behind a property, which is created when it is first asked for.
    fn part(
        &mut self,
        object: ObjectRef,
        name: &'static str,
        class: &'static str,
        body: impl FnOnce() -> Body,
    ) -> Result<ObjectRef> {
        if let Some(part) = self.object(object)?.parts.get(name) {
            return Ok(*part);
        }
        let part = self.code.objects.add(class, body());
        self.object_mut(object)?.parts.insert(name, part);
        Ok(part)
    }
}

impl Cx<'_> {
    /// Removes an object with all that belongs to it.
    pub(crate) fn free_object(&mut self, object: ObjectRef) {
        let Some(own) = self.code.objects.get(object) else {
            return;
        };
        let mut rest: Vec<ObjectRef> = own.components.iter().rev().copied().collect();
        rest.extend(own.parts.values());
        let control = self.control_of(object);
        if let Some(id) = control {
            let is_form = self.ui.get().tree.get(id).map(|control| control.kind)
                == Some(setup_forms::Kind::Form);
            if is_form && let Err(error) = self.fire(id, "ondestroy") {
                self.show_error(&error);
            }
            let children = self.ui.get().tree.get(id).map(|own| own.children.clone());
            for child in children.unwrap_or_default() {
                if let Some(child) = self.code.objects.controls.get(&child) {
                    rest.push(*child);
                }
            }
        }
        for own in rest {
            self.free_object(own);
        }
        if let Some(id) = control {
            self.code.objects.controls.remove(&id);
            self.code.objects.windows.retain(|window, own| {
                let stays = *own != id;
                if !stays {
                    setup_win::control_windows::destroy(*window);
                }
                stays
            });
            let mut forms = self.ui.change();
            forms.forget(id);
            forms.touch();
        }
        let index = object.0 as usize - 1;
        let owner = self.code.objects.list[index]
            .take()
            .map(|object| object.owner);
        if let Some(owner) = owner.and_then(|owner| self.code.objects.get_mut(owner)) {
            owner.components.retain(|other| *other != object);
        }
    }

    /// Removes the window of the uninstaller, which scripts see as nil from then on.
    pub(crate) fn free_uninstall_form(&mut self) {
        let Some(form) = self.ui.change().uninstaller.take().map(|form| form.form) else {
            return;
        };
        let object = self.code.objects.controls.get(&form).copied();
        match object {
            Some(object) => self.free_object(object),
            None => self.ui.change().forget(form),
        }
        if let Some(vm) = self.vm.as_deref_mut() {
            // A script that does not use the variable has none.
            let _ = vm.set_global("UninstallProgressForm", Value::Object(ObjectRef::NIL));
        }
        self.ui.change().show();
    }

    /// Calls the handler of an object that only tells who sent it.
    fn fire_object(&mut self, object: ObjectRef, event: &str) -> Result<()> {
        match self.code.object_handler(object, event) {
            Some(proc) if proc != ProcRef::Nil => {
                self.call_handler(proc, &mut [Value::Object(object)])
            }
            _ => Ok(()),
        }
    }
}

/// An argument that is an object.
fn object_at(call: &Call<'_>, index: usize) -> ObjectRef {
    let value = call.args.get(index);
    value.and_then(Value::as_object).unwrap_or_default()
}

/// Creates an object.
pub(super) fn construct(
    call: &mut Call<'_>,
    class: &str,
) -> std::result::Result<ObjectRef, vm::Error> {
    let Some(class) = class_name(class) else {
        return missing(class, call.name);
    };
    let body = match class {
        "TObject" | "TPersistent" | "TComponent" => Body::None,
        "TStringList" => Body::Strings(strings::create()),
        "TFont" => Body::Font(graphics::Font::new()),
        "TPen" => Body::Pen(graphics::Pen::default()),
        "TBrush" => Body::Brush(graphics::Brush::default()),
        "TBitmap" | "TPngImage" => Body::Graphic(graphics::Graphic::default()),
        _ if is_below(class, "TStream") => match streams::create(call, class)? {
            Some(stream) => Body::Stream(stream),
            None => return missing(class, call.name),
        },
        _ if is_below(class, "TControl") => match controls::create(call, class)? {
            Some(id) => Body::Control(id),
            None => return missing(class, call.name),
        },
        _ => return missing(class, call.name),
    };
    let object = call.code.objects.add(class, body);
    if is_below(class, "TComponent") {
        let owner = object_at(call, 0);
        call.code.objects.set_owner(object, owner);
    }
    Ok(object)
}

/// Calls a method.
pub(super) fn method(call: &mut Call<'_>, object: ObjectRef, class: &str) -> Answer {
    let key = call.name.to_ascii_lowercase();
    if key == "free" {
        call.free_object(object);
        return DONE;
    }
    call.object(object)?;
    match key.as_str() {
        "assign" => {
            let source = object_at(call, 0);
            return assign(call, object, source);
        }
        "findcomponent" => {
            let name = call.text(0);
            return answer(call.code.objects.find(object, &name).unwrap_or_default());
        }
        "destroycomponents" => {
            for component in call.object(object)?.components.clone().into_iter().rev() {
                call.free_object(component);
            }
            return DONE;
        }
        _ => {}
    }
    let found = match &call.object(object)?.body {
        Body::Strings(_) | Body::Items(_) => strings::method(call, object, &key)?,
        Body::Stream(_) => streams::method(call, object, &key)?,
        Body::Control(id) => {
            let id = *id;
            controls::method(call, object, id, &key)?
        }
        Body::Page(_) => pages::method(call, object, &key)?,
        Body::Canvas(_) => graphics::canvas_method(call, object, &key)?,
        Body::Graphic(_) => graphics::graphic_method(call, object, &key)?,
        _ => None,
    };
    found.map_or_else(|| missing(class, call.name), Ok)
}

/// Copies an object into another one of its kind.
fn assign(call: &mut Call<'_>, object: ObjectRef, source: ObjectRef) -> Answer {
    let is_done = match call.object(object)?.body {
        Body::Strings(_) | Body::Items(_) => strings::assign(call, object, source)?,
        Body::Font(_) | Body::ControlFont(_) | Body::Pen(_) | Body::Brush(_) | Body::Graphic(_) => {
            graphics::assign(call, object, source)?
        }
        _ => false,
    };
    if is_done {
        return DONE;
    }
    let to = call.object(object)?.class;
    let from = call.code.objects.get(source).map_or("nil", |own| own.class);
    Err(Error::from(format!("Cannot assign a {from} to a {to}")).into())
}

/// Reads a property. The arguments are the values between its brackets.
pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, class: &str) -> Answer {
    let key = call.name.to_ascii_lowercase();
    let own = call.object(object)?;
    if let Body::Control(id) = own.body
        && key.starts_with("on")
    {
        return answer(call.handler(id, &key));
    }
    if key.starts_with("on") {
        return answer(own.handlers.get(&key).copied().unwrap_or_default());
    }
    let found = match &own.body {
        Body::Strings(_) | Body::Items(_) => strings::get(call, object, &key)?,
        Body::Stream(_) => streams::get(call, object, &key)?,
        Body::Control(id) => {
            let id = *id;
            controls::get(call, object, id, &key)?
        }
        Body::Page(_) => pages::get(call, object, &key)?,
        Body::Constraints(id) => {
            let id = *id;
            forms::get_constraint(call, id, &key)?
        }
        Body::None => None,
        _ => graphics::get(call, object, &key)?,
    };
    if let Some(value) = found {
        return Ok(value);
    }
    let own = call.object(object)?;
    if let Some(value) = own.values.get(&key) {
        return Ok(value.clone());
    }
    match key.as_str() {
        "owner" => answer(own.owner),
        "name" => answer(own.name.as_str()),
        "tag" | "designinfo" => answer(0),
        "componentcount" => answer(own.components.len() as i64),
        "components" => {
            const COMPONENTS: &str = "TList<System.Classes.TComponent>";
            let index = call.long(0);
            let place = controls::place(COMPONENTS, index, own.components.len())?;
            answer(own.components[place])
        }
        "componentindex" => {
            let owner = call.code.objects.get(own.owner);
            let index = owner.and_then(|owner| {
                let mut components = owner.components.iter();
                components.position(|other| *other == object)
            });
            answer(index.map_or(-1, |index| index as i64))
        }
        "componentstate" => answer(Value::Set(vec![0, 0].into())),
        _ => missing(class, call.name),
    }
}

/// Writes a property. The last argument is the value, and those before it are between the brackets.
pub(super) fn set(call: &mut Call<'_>, object: ObjectRef, class: &str) -> Answer {
    let key = call.name.to_ascii_lowercase();
    let value = call.args.last().cloned().unwrap_or_default();
    call.object(object)?;
    if key.starts_with("on") {
        let proc = match value {
            Value::Proc(proc) => proc,
            _ => ProcRef::Nil,
        };
        if RARE_EVENTS.contains(&key.as_str()) && proc != ProcRef::Nil {
            let kind = call
                .control_of(object)
                .map(|id| call.read_tree(|tree| tree[id].kind));
            if !kind.is_some_and(|kind| call.ui.get().tells(kind, &key)) {
                return missing(class, call.name);
            }
        }
        call.object_mut(object)?.handlers.insert(key.clone(), proc);
        if let Some(id) = call.control_of(object) {
            controls::update_events(call, object, id);
        }
        return DONE;
    }
    let is_done = match &call.object(object)?.body {
        Body::Strings(_) | Body::Items(_) => strings::set(call, object, &key)?,
        Body::Stream(_) => streams::set(call, object, &key)?,
        Body::Control(id) => {
            let id = *id;
            controls::set(call, object, id, &key)?
        }
        Body::Page(_) => pages::set(call, object, &key)?,
        Body::Constraints(id) => {
            let id = *id;
            forms::set_constraint(call, id, &key)?
        }
        Body::None => false,
        _ => graphics::set(call, object, &key)?,
    };
    if is_done {
        return DONE;
    }
    match key.as_str() {
        "tag" | "designinfo" => {
            call.object_mut(object)?.values.insert(key, value);
        }
        "name" => rename(call, object)?,
        "componentindex" => {
            let owner = call.object(object)?.owner;
            let index = call.long(0).max(0) as usize;
            if let Some(owner) = call.code.objects.get_mut(owner) {
                owner.components.retain(|other| *other != object);
                let index = index.min(owner.components.len());
                owner.components.insert(index, object);
            }
        }
        _ => return missing(class, call.name),
    }
    DONE
}

/// Gives a component a name.
fn rename(call: &mut Call<'_>, object: ObjectRef) -> Result<()> {
    let name = call.text(0);
    let own = call.object(object)?;
    if own.name == name {
        return Ok(());
    }
    let (before, owner) = (own.name.clone(), own.owner);
    let is_letter = |letter: char| letter.is_alphabetic() || letter == '_';
    let is_name = name
        .chars()
        .enumerate()
        .all(|(index, letter)| is_letter(letter) || index > 0 && letter.is_ascii_digit());
    if !is_name {
        return Err(format!("''{name}'' is not a valid component name").into());
    }
    let other = call.code.objects.find(owner, &name);
    if other.is_some_and(|other| other != object) {
        return Err(format!("A component named {name} already exists").into());
    }
    call.object_mut(object)?.name.clone_from(&name);
    if let Some(id) = call.control_of(object) {
        controls::renamed(call, object, id, &before, &name)?;
    }
    Ok(())
}
