//! The handles of controls.
//!
//! Controls are drawn, so a hidden window stands for each one whose handle a script asks for. What the script asks
//! that window for is done to the control, as if the script had used its properties. The log names the rest.

use pascal_script::vm::{self, ObjectRef, Value};
use setup_forms::{Data, Frame, Id, Input, Kind, Look, Metrics};
use setup_win::control_windows::{self as windows, Event};

use super::{super::dll, controls, method};
use crate::{
    app::{App, Cx},
    code::call::Call,
    forms::WindowsMetrics,
};

type Result<T> = std::result::Result<T, vm::Error>;

/// The height of the title bar that we draw, in units of a screen with 96 dots per inch.
const TITLE_BAR: i32 = 32;

mod message {
    pub(super) const SETFOCUS: u32 = 0x07;
    pub(super) const ENABLE: u32 = 0x0A;
    pub(super) const SETREDRAW: u32 = 0x0B;
    pub(super) const SETTEXT: u32 = 0x0C;
    pub(super) const GETTEXT: u32 = 0x0D;
    pub(super) const GETTEXTLENGTH: u32 = 0x0E;
    pub(super) const CLOSE: u32 = 0x10;
    pub(super) const VSCROLL: u32 = 0x115;

    pub(super) const BM_GETCHECK: u32 = 0xF0;
    pub(super) const BM_SETCHECK: u32 = 0xF1;
    pub(super) const BM_CLICK: u32 = 0xF5;
    pub(super) const BCM_SETNOTE: u32 = 0x1609;
    pub(super) const BCM_SETSHIELD: u32 = 0x160C;

    pub(super) const EM_GETSEL: u32 = 0xB0;
    pub(super) const EM_SETSEL: u32 = 0xB1;
    pub(super) const EM_SCROLLCARET: u32 = 0xB7;
    pub(super) const EM_GETMODIFY: u32 = 0xB8;
    pub(super) const EM_SETMODIFY: u32 = 0xB9;
    pub(super) const EM_GETLINECOUNT: u32 = 0xBA;
    pub(super) const EM_REPLACESEL: u32 = 0xC2;
    pub(super) const EM_LIMITTEXT: u32 = 0xC5;
    pub(super) const EM_SETREADONLY: u32 = 0xCF;
    pub(super) const EM_GETLIMITTEXT: u32 = 0xD5;
    pub(super) const EM_SETCUEBANNER: u32 = 0x1501;

    pub(super) const CB_ADDSTRING: u32 = 0x143;
    pub(super) const CB_DELETESTRING: u32 = 0x144;
    pub(super) const CB_GETCOUNT: u32 = 0x146;
    pub(super) const CB_GETCURSEL: u32 = 0x147;
    pub(super) const CB_GETLBTEXT: u32 = 0x148;
    pub(super) const CB_GETLBTEXTLEN: u32 = 0x149;
    pub(super) const CB_INSERTSTRING: u32 = 0x14A;
    pub(super) const CB_RESETCONTENT: u32 = 0x14B;
    pub(super) const CB_SETCURSEL: u32 = 0x14E;
    pub(super) const CB_SETCUEBANNER: u32 = 0x1703;

    pub(super) const LB_ADDSTRING: u32 = 0x180;
    pub(super) const LB_INSERTSTRING: u32 = 0x181;
    pub(super) const LB_DELETESTRING: u32 = 0x182;
    pub(super) const LB_RESETCONTENT: u32 = 0x184;
    pub(super) const LB_SETCURSEL: u32 = 0x186;
    pub(super) const LB_GETCURSEL: u32 = 0x188;
    pub(super) const LB_GETTEXT: u32 = 0x189;
    pub(super) const LB_GETTEXTLEN: u32 = 0x18A;
    pub(super) const LB_GETCOUNT: u32 = 0x18B;

    pub(super) const PBM_SETRANGE: u32 = 0x401;
    pub(super) const PBM_SETPOS: u32 = 0x402;
    pub(super) const PBM_SETRANGE32: u32 = 0x406;
    pub(super) const PBM_GETPOS: u32 = 0x408;
    pub(super) const PBM_SETMARQUEE: u32 = 0x40A;
    pub(super) const PBM_SETSTATE: u32 = 0x410;
    pub(super) const PBM_GETSTATE: u32 = 0x411;
}

/// The handle of a control that is no form.
pub(super) fn handle(call: &mut Call<'_>, id: Id) -> Result<isize> {
    let mut windows = call.code.objects.windows.iter();
    let known = windows
        .find(|(_, own)| **own == id)
        .map(|(window, _)| *window);
    let window = match known {
        Some(window) => window,
        None => {
            let class = call.read_tree(|tree| tree[id].class);
            let window = windows::create(class, answer)
                .map_err(|code| vm::Error::exception(code.describe()))?;
            call.code.objects.windows.insert(window, id);
            dll::expect_calls();
            window
        }
    };
    place(call, window, id);
    Ok(window)
}

/// Puts the window of a control where the control is.
fn place(app: &App, window: isize, id: Id) {
    let Some((form, mut bounds, has_bar, is_enabled)) = ({
        let forms = app.ui.get();
        let tree = &forms.tree;
        let mut bounds = tree[id].bounds;
        let mut own = id;
        while let Some(parent) = tree[own].parent
            && tree[parent].kind != Kind::Form
        {
            bounds.left += tree[parent].bounds.left;
            bounds.top += tree[parent].bounds.top;
            own = parent;
        }
        tree.form_of(id).map(|form| {
            let has_bar = !matches!(
                tree[form].data,
                Data::Form {
                    frame: Frame::None,
                    ..
                }
            );
            (form, bounds, has_bar, tree[id].is_enabled)
        })
    }) else {
        return;
    };
    let window_of_form = app.ui.change().window_of(form);
    let (left, top) = windows::client_origin(window_of_form);
    bounds.left += left;
    bounds.top += top;
    if has_bar {
        bounds.top += crate::delphi::mul_div(TITLE_BAR, WindowsMetrics.dpi(), 96);
    }
    let bounds = [bounds.left, bounds.top, bounds.width, bounds.height];
    windows::place(window, bounds, is_enabled);
}

/// Answers for a control, on behalf of its window.
fn answer(window: isize, event: Event) -> Option<isize> {
    let result = dll::with_running(|app, vm| {
        let id = *app.code.objects.windows.get(&window)?;
        app.ui.get().tree.get(id)?;
        let object = app.object_of(id);
        let mut cx = Cx { app, vm: Some(vm) };
        let mut control = Control {
            cx: &mut cx,
            object,
            id,
        };
        let result = control.answer(event);
        // The control may be somewhere else now, or gone.
        if matches!(event, Event::Move(..) | Event::Resize(..))
            && control.cx.ui.get().tree.get(id).is_some()
        {
            place(control.cx, window, id);
        }
        Some(result)
    })??;
    result.unwrap_or_else(|error| {
        dll::fail(error);
        Some(0)
    })
}

struct Control<'a, 'b> {
    cx: &'a mut Cx<'b>,
    object: ObjectRef,
    id: Id,
}

impl Control<'_, '_> {
    fn kind(&self) -> Kind {
        self.cx.ui.get().tree[self.id].kind
    }

    /// Calls a function of the class with these arguments.
    fn call<T>(
        &mut self,
        key: &str,
        args: &mut [Value],
        work: impl FnOnce(&mut Call<'_>) -> Result<T>,
    ) -> Result<T> {
        let vm = self.cx.vm.as_deref_mut();
        let mut call = Call {
            cx: Cx {
                app: self.cx.app,
                vm,
            },
            name: key,
            args,
        };
        work(&mut call)
    }

    fn set(&mut self, key: &str, value: impl Into<Value>) -> Result<()> {
        let (object, id) = (self.object, self.id);
        self.call(key, &mut [value.into()], |call| {
            controls::set(call, object, id, key)
        })?;
        Ok(())
    }

    fn get(&mut self, key: &str) -> Result<Value> {
        let (object, id) = (self.object, self.id);
        let found = self.call(key, &mut [], |call| controls::get(call, object, id, key))?;
        Ok(found.unwrap_or_default())
    }

    fn number(&mut self, key: &str) -> Result<isize> {
        Ok(self.get(key)?.as_int().unwrap_or_default() as isize)
    }

    fn change_look(&mut self, change: impl FnOnce(&mut Look)) {
        let id = self.id;
        self.cx.change_tree(|tree| change(&mut tree[id].look));
    }

    fn text(&self) -> String {
        self.cx.ui.get().tree[self.id].text.clone()
    }

    fn items(&self) -> Vec<String> {
        match &self.cx.ui.get().tree[self.id].data {
            Data::List(list) => list.items.clone(),
            Data::CheckList { list, .. } => {
                list.items.iter().map(|item| item.caption.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Calls a method of the items of a list.
    fn change_items(&mut self, key: &str, args: &mut [Value]) -> Result<Value> {
        let items = self.get("items")?.as_object().unwrap_or_default();
        let class = "TStrings";
        self.call(key, args, |call| method(call, items, class))
    }

    fn answer(&mut self, event: Event) -> Result<Option<isize>> {
        match event {
            Event::Move(left, top) => {
                self.set("left", left)?;
                self.set("top", top)?;
            }
            Event::Resize(width, height) => {
                self.set("width", width)?;
                self.set("height", height)?;
            }
            Event::Show(is_visible) => self.set("visible", is_visible)?,
            Event::IsVisible => {
                let forms = self.cx.ui.get();
                let form = forms.tree.form_of(self.id);
                let is_open = form.is_some_and(|form| forms.tree[form].is_visible);
                return Ok(Some((is_open && forms.tree.is_shown(self.id)).into()));
            }
            Event::Parent => {
                let form = self.cx.ui.get().tree.form_of(self.id);
                return Ok(form.map(|form| self.cx.ui.change().window_of(form)));
            }
            Event::Child => self.note("A window within"),
            Event::Message(message, wparam, lparam) => {
                return self.send(message, wparam, lparam);
            }
        }
        Ok(Some(0))
    }

    /// Says once in the log that something has no effect on such a control.
    fn note(&mut self, what: &str) {
        let class = self.cx.ui.get().tree[self.id].class;
        if self.cx.code.quiet.insert((class, what.to_owned())) {
            self.cx
                .log(format!("{what} the handle of a {class} has no effect"));
        }
    }

    fn send(&mut self, message: u32, wparam: usize, lparam: isize) -> Result<Option<isize>> {
        // SAFETY: who sends a message with a text passes its address.
        let text = || unsafe { windows::read_text(lparam) };
        let kind = self.kind();
        let result = match message {
            message::SETTEXT => {
                let key = match kind {
                    Kind::Edit | Kind::Memo | Kind::RichText | Kind::ComboBox => "text",
                    _ => "caption",
                };
                self.set(key, text())?;
                1
            }
            // SAFETY: the first number is the room for the text.
            message::GETTEXT => unsafe {
                windows::write_text(lparam, wparam, &self.text()) as isize
            },
            message::GETTEXTLENGTH => self.text().encode_utf16().count() as isize,
            message::ENABLE => {
                self.set("enabled", wparam != 0)?;
                0
            }
            message::SETFOCUS => {
                let id = self.id;
                let form = self.cx.ui.get().tree.form_of(id);
                if let Some(form) = form {
                    let object = self.cx.object_of(form);
                    let own = Value::Object(self.object);
                    self.call("activecontrol", &mut [own], |call| {
                        controls::set(call, object, form, "activecontrol")
                    })?;
                }
                0
            }
            // These windows belong to their controls, and are never drawn.
            message::CLOSE | message::SETREDRAW | message::EM_SCROLLCARET => 0,
            _ => {
                let answer = match kind {
                    Kind::Button | Kind::BitmapButton | Kind::CheckBox | Kind::RadioButton => {
                        self.send_button(message, wparam, text)?
                    }
                    Kind::Edit | Kind::Memo | Kind::RichText => {
                        self.send_edit(message, wparam, lparam, text)?
                    }
                    Kind::ComboBox | Kind::ListBox | Kind::CheckListBox => {
                        self.send_list(message, wparam, lparam, text)?
                    }
                    Kind::ProgressBar => self.send_progress(message, wparam, lparam)?,
                    _ => None,
                };
                let Some(answer) = answer else {
                    // Those of controls. Windows itself sends many others.
                    if matches!(message, 0xB0..=0xDF | 0xF0..=0xF8 | 0x140..=0x1BF | 0x400..=0xBFFF)
                    {
                        self.note(&format!("Message 0x{message:04X} for"));
                        return Ok(Some(0));
                    }
                    return Ok(None);
                };
                answer
            }
        };
        Ok(Some(result))
    }

    fn send_button(
        &mut self,
        message: u32,
        wparam: usize,
        text: impl FnOnce() -> String,
    ) -> Result<Option<isize>> {
        let kind = self.kind();
        Ok(Some(match message {
            message::BM_CLICK => {
                match kind {
                    Kind::CheckBox => {
                        let is_checked = self.number("checked")? != 0;
                        self.set("checked", !is_checked)?;
                    }
                    Kind::RadioButton => self.set("checked", true)?,
                    // The wizard goes on once the script has returned.
                    _ => self.cx.ui.change().press(Input::Click(self.id)),
                }
                0
            }
            message::BM_GETCHECK if kind == Kind::CheckBox => self.number("state")?,
            message::BM_GETCHECK => self.number("checked")?,
            // Windows tells nobody of this.
            message::BM_SETCHECK => {
                let id = self.id;
                self.cx.change_tree(|tree| match (kind, wparam) {
                    (Kind::RadioButton, 1) => tree.check_radio(id),
                    (Kind::CheckBox | Kind::RadioButton, _) => {
                        tree[id].data = Data::Check(match wparam {
                            2 => None,
                            number => Some(number != 0),
                        });
                    }
                    _ => {}
                });
                0
            }
            message::BCM_SETSHIELD => {
                let (object, value) = (self.object, Value::from(true));
                self.cx
                    .app
                    .set_quiet(object, "elevationrequired", value, 0)?;
                1
            }
            message::BCM_SETNOTE => {
                self.set("commandlinkhint", text())?;
                1
            }
            _ => return Ok(None),
        }))
    }

    fn send_edit(
        &mut self,
        message: u32,
        wparam: usize,
        lparam: isize,
        text: impl FnOnce() -> String,
    ) -> Result<Option<isize>> {
        let id = self.id;
        Ok(Some(match message {
            message::EM_GETSEL => {
                let start = self.number("selstart")? as u32;
                let end = start + self.number("sellength")? as u32;
                // SAFETY: both are 0 or addresses of such numbers.
                unsafe {
                    windows::write_number(wparam, start);
                    windows::write_number(lparam as usize, end);
                }
                (start.min(0xFFFF) | end.min(0xFFFF) << 16) as isize
            }
            message::EM_SETSEL => {
                let count = self.text().encode_utf16().count() as i64;
                let (start, end) = (i64::from(wparam as i32), i64::from(lparam as i32));
                // -1 is the end, and as the start it selects nothing.
                let end = if end < 0 { count } else { end.min(count) };
                let start = if start < 0 { end } else { start.min(count) };
                let (start, end) = (start.min(end), start.max(end));
                self.cx.change_tree(|tree| {
                    controls::select(tree, id, start as usize, (end - start) as usize);
                });
                0
            }
            message::EM_REPLACESEL => {
                self.set("seltext", text())?;
                0
            }
            message::EM_GETMODIFY => self.number("modified")?,
            message::EM_SETMODIFY => {
                self.change_look(|look| look.is_modified = wparam != 0);
                0
            }
            message::EM_GETLINECOUNT => self.text().split('\n').count() as isize,
            message::EM_LIMITTEXT => {
                self.set("maxlength", wparam as i64)?;
                0
            }
            message::EM_GETLIMITTEXT => self.number("maxlength")?,
            message::EM_SETREADONLY => {
                self.set("readonly", wparam != 0)?;
                1
            }
            message::EM_SETCUEBANNER => {
                let text = text();
                self.change_look(|look| look.placeholder = text);
                1
            }
            // To the top, or to the bottom.
            message::VSCROLL if matches!(wparam & 0xFFFF, 6 | 7) => {
                let place = match wparam & 0xFFFF {
                    6 => 0,
                    _ => usize::MAX,
                };
                self.cx
                    .change_tree(|tree| controls::select(tree, id, place, 0));
                0
            }
            _ => return Ok(None),
        }))
    }

    fn send_list(
        &mut self,
        message: u32,
        wparam: usize,
        lparam: isize,
        text: impl FnOnce() -> String,
    ) -> Result<Option<isize>> {
        const FAILED: isize = -1;
        let is_box = self.kind() == Kind::ComboBox;
        // The numbers of both kinds overlap with nothing of the other one.
        if is_box != matches!(message, 0x140..=0x17F | 0x1700..=0x17FF) {
            return Ok(None);
        }
        let item = self.items().get(wparam).cloned();
        Ok(Some(match message {
            message::CB_GETCOUNT | message::LB_GETCOUNT => self.items().len() as isize,
            message::CB_GETCURSEL | message::LB_GETCURSEL => self.number("itemindex")?,
            message::CB_SETCURSEL | message::LB_SETCURSEL => {
                let index = wparam as i32;
                let is_there = usize::try_from(index).is_ok_and(|at| at < self.items().len());
                self.set("itemindex", if is_there { index } else { -1 })?;
                if is_there { index as isize } else { FAILED }
            }
            message::CB_ADDSTRING | message::LB_ADDSTRING => {
                let place = self.change_items("add", &mut [Value::string(&text())])?;
                place.as_int().unwrap_or_default() as isize
            }
            message::CB_INSERTSTRING | message::LB_INSERTSTRING => {
                let count = self.items().len() as i64;
                let place = match wparam as i32 {
                    -1 => count,
                    place => i64::from(place),
                };
                if place < 0 || place > count {
                    return Ok(Some(FAILED));
                }
                self.change_items("insert", &mut [place.into(), Value::string(&text())])?;
                place as isize
            }
            message::CB_DELETESTRING | message::LB_DELETESTRING => match item {
                Some(_) => {
                    self.change_items("delete", &mut [(wparam as i64).into()])?;
                    self.items().len() as isize
                }
                None => FAILED,
            },
            message::CB_RESETCONTENT | message::LB_RESETCONTENT => {
                self.change_items("clear", &mut [])?;
                0
            }
            message::CB_GETLBTEXT | message::LB_GETTEXT => match item {
                // SAFETY: who asks for the text has room for all of it.
                Some(item) => unsafe {
                    let room = item.encode_utf16().count() + 1;
                    windows::write_text(lparam, room, &item) as isize
                },
                None => FAILED,
            },
            message::CB_GETLBTEXTLEN | message::LB_GETTEXTLEN => {
                item.map_or(FAILED, |item| item.encode_utf16().count() as isize)
            }
            message::CB_SETCUEBANNER => {
                let text = text();
                self.change_look(|look| look.placeholder = text);
                1
            }
            _ => return Ok(None),
        }))
    }

    fn send_progress(
        &mut self,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> Result<Option<isize>> {
        Ok(Some(match message {
            message::PBM_GETPOS => self.number("position")?,
            message::PBM_SETPOS => {
                let before = self.number("position")?;
                self.set("position", i64::from(wparam as i32))?;
                before
            }
            message::PBM_SETRANGE | message::PBM_SETRANGE32 => {
                let (least, most) = match message {
                    message::PBM_SETRANGE => (lparam & 0xFFFF, lparam >> 16 & 0xFFFF),
                    _ => (wparam as i32 as isize, lparam as i32 as isize),
                };
                self.set("min", least as i64)?;
                self.set("max", most as i64)?;
                0
            }
            // The states of Windows start with 1, in the order of ours.
            message::PBM_GETSTATE => self.number("state")? + 1,
            message::PBM_SETSTATE => {
                let before = self.number("state")? + 1;
                self.set("state", wparam as i64 - 1)?;
                before
            }
            message::PBM_SETMARQUEE => {
                self.set("style", i64::from(wparam != 0))?;
                1
            }
            _ => return Ok(None),
        }))
    }
}
