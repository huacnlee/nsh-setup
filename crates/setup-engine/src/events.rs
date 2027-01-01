// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What happens when the user does something in a window.
//!
//! Each event of a control has a handler. Those of the wizard are functions of the program, which a script can read, call
//! and replace with its own.

use std::time::Duration;

use pascal_script::vm::{ObjectRef, ProcRef, Value};
use setup_format::model::HeaderOptions;
use setup_forms::{Data, Id, Input, Key, Kind, Mouse, PictureButton};

use crate::{Result, app::Cx, wizard::PageId};

/// The handlers of the program, by the number that a script sees them as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u64)]
pub(crate) enum Handler {
    Next = 1,
    Back,
    /// Closes the window of the button.
    Cancel,
    LicenseAccepted,
    BrowseDir,
    BrowseGroup,
    NoIcons,
    Type,
    Component,
    UserInfo,
    /// The browse button of a page for directories or files.
    BrowsePage,
    /// The button that stops a download or an extraction.
    Abort,
}

/// What happens to a window that closes, by its number in Delphi.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloseAction {
    None,
    Hide,
    Free,
    Minimize,
    /// What the wizard does by itself.
    Default,
}

impl Handler {
    fn from_number(number: u64) -> Option<Self> {
        [
            Self::Next,
            Self::Back,
            Self::Cancel,
            Self::LicenseAccepted,
            Self::BrowseDir,
            Self::BrowseGroup,
            Self::NoIcons,
            Self::Type,
            Self::Component,
            Self::UserInfo,
            Self::BrowsePage,
            Self::Abort,
        ]
        .into_iter()
        .find(|handler| *handler as u64 == number)
    }

    /// The handler as a script sees it.
    pub(crate) fn proc(self) -> ProcRef {
        ProcRef::Host(self as u64)
    }
}

impl Cx<'_> {
    /// The handler that a control of the wizard has before a script sets another one.
    fn first_handler(&self, id: Id, event: &str) -> Option<Handler> {
        let forms = self.ui.get();
        let form = forms.wizard.as_ref()?;
        Some(match event {
            "onclick" if id == form.next_button => Handler::Next,
            "onclick" if id == form.back_button => Handler::Back,
            "onclick" if id == form.cancel_button => Handler::Cancel,
            "onclick"
                if id == form.license_accepted_radio || id == form.license_not_accepted_radio =>
            {
                Handler::LicenseAccepted
            }
            "onclick" if id == form.dir_browse_button => Handler::BrowseDir,
            "onclick" if id == form.group_browse_button => Handler::BrowseGroup,
            "onclick" if id == form.no_icons_check => Handler::NoIcons,
            "onchange" if id == form.types_combo => Handler::Type,
            "onclickcheck" if id == form.components_list => Handler::Component,
            "onchange"
                if [
                    form.user_info_name_edit,
                    form.user_info_org_edit,
                    form.user_info_serial_edit,
                ]
                .contains(&id) =>
            {
                Handler::UserInfo
            }
            _ => return None,
        })
    }

    /// The handler of an event, by its name in lower case.
    pub(crate) fn handler(&self, id: Id, event: &str) -> ProcRef {
        self.code
            .handler(id, event)
            .or_else(|| self.first_handler(id, event).map(Handler::proc))
            .unwrap_or_default()
    }

    /// Calls the handler of an event that only tells who sent it.
    pub(crate) fn fire(&mut self, id: Id, event: &str) -> Result<()> {
        match self.handler(id, event) {
            ProcRef::Nil => Ok(()),
            ProcRef::Host(number) => self.run_handler(number, Some(id)),
            proc => {
                let sender = Value::Object(self.object_of(id));
                self.call_handler(proc, &mut [sender])
            }
        }
    }

    /// Runs a handler of the program.
    pub(crate) fn run_handler(&mut self, number: u64, sender: Option<Id>) -> Result<()> {
        let options = self.setup.header.options;
        self.sync_wizard_form();
        match Handler::from_number(number) {
            Some(Handler::Next) => self.next()?,
            Some(Handler::Back) => self.back()?,
            Some(Handler::Cancel) => {
                let form = {
                    let forms = self.ui.get();
                    let own = forms.wizard.as_ref().map(|form| form.form);
                    own.or_else(|| forms.tree.form_of(sender?))
                };
                if let Some(form) = form {
                    self.close_form(form)?;
                }
            }
            Some(Handler::LicenseAccepted) => {
                self.wizard.next_button.is_enabled = self.wizard.is_license_accepted;
                self.ui.change().shown.buttons[1].is_enabled = None;
            }
            Some(Handler::BrowseDir) => {
                self.browse_dir(options.contains(HeaderOptions::APPEND_DEFAULT_DIR_NAME));
            }
            Some(Handler::BrowseGroup) => {
                self.browse_group(options.contains(HeaderOptions::APPEND_DEFAULT_GROUP_NAME));
            }
            Some(Handler::NoIcons) => self.ui.change().shown.has_group = None,
            Some(Handler::Type) => {
                if let Some(index) = self.wizard.type_index {
                    self.change_type(index)?;
                }
            }
            Some(Handler::Component) => self.update_type()?,
            Some(Handler::UserInfo) => self.check_serial(),
            Some(Handler::BrowsePage) => self.browse_page(sender)?,
            Some(Handler::Abort) => self.abort_page(sender),
            None => return Err(self.internal_error("Unknown event handler")),
        }
        self.sync_wizard_form();
        Ok(())
    }

    /// Calls the handler of a script, or one of the program.
    pub(crate) fn call_handler(&mut self, proc: ProcRef, arguments: &mut [Value]) -> Result<()> {
        self.call_script(proc, arguments).map(drop)
    }

    /// Waits for what the user does next. Returns nothing when there is no window to do something in, or when a timer of
    /// the script has ended what waits.
    pub(crate) fn wait_input(&mut self, is_over: impl Fn(&Self) -> bool) -> Option<Input> {
        /// How long timers of a script can be late.
        const PAUSE: Duration = Duration::from_millis(15);
        loop {
            if !self.ui.get().has_window() {
                return None;
            }
            let time = self.code.has_callbacks().then_some(PAUSE);
            let input = self.ui.change().wait(time);
            let problem = self.ui.change().problem();
            if let Some(problem) = problem {
                self.log(problem);
            }
            if input.is_some() || time.is_none() {
                return input;
            }
            self.set_script_running();
            setup_win::messages::process_messages();
            if self.ui.get().is_touched {
                self.sync_wizard_form();
            }
            if is_over(self) {
                return None;
            }
        }
    }

    /// Does what the user did while a script works.
    pub(crate) fn process_inputs(&mut self) -> Result<()> {
        if self.ui.process_events() {
            self.cancel()?;
        }
        loop {
            let input = self.ui.change().next_waiting();
            match input {
                Some(input) => self.handle(&input)?,
                None => return Ok(()),
            }
        }
    }

    /// Goes through the pages until the last button is pressed.
    pub(crate) fn run_events(&mut self) {
        while !self.wizard.is_done {
            let result = match self.wait_input(|own| own.wizard.is_done) {
                Some(input) => self.handle(&input),
                None if self.wizard.is_done => Ok(()),
                None => self.cancel(),
            };
            if let Err(error) = result {
                self.show_error(&error);
            }
            self.publish();
        }
    }

    /// Whether a label tells of the press that began its drag, which the script heard of as a drag.
    fn is_end_of_drag(&self, id: Id, input: &Input) -> bool {
        const LEFT: u8 = 0;
        let mut forms = self.ui.change();
        if forms.dragged != Some(id) {
            return false;
        }
        match input {
            Input::Click(_) | Input::DoubleClick(_) => true,
            Input::MouseUp(_, mouse) => mouse.button == LEFT,
            Input::MouseMove(_, mouse) if mouse.held.0 & setup_forms::Held::LEFT != 0 => true,
            Input::MouseMove(..) | Input::MouseDown(..) => {
                forms.dragged = None;
                false
            }
            _ => false,
        }
    }

    /// Does what an input leads to. The control has done its own part already.
    pub(crate) fn handle(&mut self, input: &Input) -> Result<()> {
        self.sync_wizard_form();
        let id = input.control();
        let kind = self.ui.get().tree[id].kind;
        if self.is_end_of_drag(id, input) {
            return Ok(());
        }
        match input {
            Input::Click(_) => {
                self.set_modal_result(id);
                self.fire(id, "onclick")
            }
            Input::DoubleClick(_) => self.fire(id, "ondblclick"),
            Input::Change(..) => self.fire(id, "onchange"),
            Input::Select(..) if kind == Kind::FolderTree => self.fire(id, "onchange"),
            Input::Select(..) => {
                self.fire(id, "onclick")?;
                match kind {
                    Kind::ComboBox => self.fire(id, "onchange"),
                    _ => Ok(()),
                }
            }
            Input::SelectMany(..) => self.fire(id, "onclick"),
            Input::Toggle(..) => self.fire(id, "onclickcheck"),
            Input::Expand(_, index, is_open) => {
                self.expand_folder(id, *index, *is_open);
                Ok(())
            }
            Input::Rename(_, index, name) => self.rename_folder(id, *index, name),
            Input::Link(_, link) => self.open_link(id, link),
            Input::Resize(..) => self.fire(id, "onresize"),
            // A window does not hear of other programs that come to the front.
            Input::Activate(_, true) => self.activate(Some(id)),
            Input::Focus(_) => {
                let before = self.ui.change().focused.replace(id);
                if before == Some(id) {
                    return Ok(());
                }
                if let Some(before) = before
                    && self.ui.get().tree.get(before).is_some()
                {
                    self.fire(before, "onexit")?;
                }
                self.fire(id, "onenter")
            }
            Input::Menu(_) => {
                self.show_about();
                Ok(())
            }
            Input::Close(_) => self.close_form(id),
            Input::KeyDown(_, key) => {
                let result = self.press_key(self.with_keyboard(id), "onkeydown", *key);
                let is_taken = *result.as_ref().unwrap_or(&true);
                self.ui.change().answer_key(id, *key, is_taken);
                result.map(drop)
            }
            Input::KeyUp(_, key) => self
                .press_key(self.with_keyboard(id), "onkeyup", *key)
                .map(drop),
            Input::Type(_, text) => self.type_letters(self.with_keyboard(id), text),
            Input::MouseDown(_, mouse)
                if mouse.button == 0 && self.ui.get().tree[id].look.drags =>
            {
                self.drag(id, *mouse)?;
                // What the label tells of this press later is a part of the drag.
                self.ui.change().dragged = Some(id);
                Ok(())
            }
            Input::MouseDown(_, mouse) => self.use_mouse(id, "onmousedown", *mouse),
            Input::MouseUp(_, mouse) => self.use_mouse(id, "onmouseup", *mouse),
            Input::MouseMove(_, mouse) => self.use_mouse(id, "onmousemove", *mouse),
            Input::Open(_) => self.fire(id, "ondropdown"),
            _ => Ok(()),
        }
    }

    /// The control with the keyboard in a window, or the window if there is none. A control is itself.
    fn with_keyboard(&self, id: Id) -> Id {
        let tree = &self.ui.get().tree;
        match tree[id].data {
            Data::Form {
                active: Some(active),
                ..
            } if tree.get(active).is_some() && tree.is_shown(active) => active,
            _ => id,
        }
    }

    /// Who hears of the keys of a control: its window first, if that has `KeyPreview`.
    fn hearers(&self, id: Id, event: &str) -> Vec<(Id, ProcRef)> {
        let form = self
            .ui
            .get()
            .tree
            .form_of(id)
            .filter(|form| self.code.previews_keys(*form));
        let mut hearers: Vec<_> = form.into_iter().filter(|form| *form != id).collect();
        hearers.push(id);
        let hearers = hearers.into_iter().map(|id| (id, self.handler(id, event)));
        hearers.filter(|(_, proc)| *proc != ProcRef::Nil).collect()
    }

    /// Whether a key moves the keyboard or presses a button of the window, so that its control does not hear of it.
    fn is_for_window(&self, id: Id, code: u16) -> bool {
        const TAB: u16 = 9;
        const ENTER: u16 = 13;
        const ESCAPE: u16 = 27;
        let forms = self.ui.get();
        let tree = &forms.tree;
        let presses = |wanted: fn(&PictureButton) -> bool| {
            let mut rest: Vec<Id> = tree.form_of(id).into_iter().collect();
            while let Some(own) = rest.pop() {
                rest.extend(&tree[own].children);
                let button = match tree[own].data {
                    Data::Button {
                        is_default,
                        is_cancel,
                        ..
                    } => PictureButton {
                        is_default,
                        is_cancel,
                        ..PictureButton::default()
                    },
                    _ => tree[own].look.button.clone(),
                };
                if wanted(&button) && tree.is_shown(own) && tree.is_usable(own) {
                    return true;
                }
            }
            false
        };
        // From the left arrow to the one that points down.
        const ARROWS: std::ops::RangeInclusive<u16> = 37..=40;
        let kind = tree[id].kind;
        match code {
            TAB => !(matches!(kind, Kind::Memo | Kind::RichText) && tree[id].look.wants_tabs),
            ENTER if kind == Kind::Button => true,
            code if ARROWS.contains(&code) => matches!(
                kind,
                Kind::Button | Kind::BitmapButton | Kind::CheckBox | Kind::RadioButton
            ),
            ENTER | ESCAPE if self.wants_returns(id) => false,
            ENTER => presses(|button| button.is_default),
            ESCAPE => presses(|button| button.is_cancel),
            _ => false,
        }
    }

    /// Whether a box for lines keeps the Enter key, and the Escape key with it.
    fn wants_returns(&self, id: Id) -> bool {
        let kind = self.ui.get().tree[id].kind;
        matches!(kind, Kind::Memo | Kind::RichText) && self.keeps_returns(id)
    }

    /// Tells the script of a key. Returns whether the control must not have it.
    fn press_key(&mut self, id: Id, event: &str, key: Key) -> Result<bool> {
        let hearers = self.hearers(id, event);
        // The release of such a key is heard.
        if hearers.is_empty() || event == "onkeydown" && self.is_for_window(id, key.code) {
            return Ok(false);
        }
        let mut code = i64::from(key.code);
        for (hearer, proc) in hearers {
            if code == 0 {
                break;
            }
            let sender = Value::Object(self.object_of(hearer));
            let held = Value::Set(vec![key.held.0].into());
            let mut arguments = [sender, code.into(), held];
            self.call_handler(proc, &mut arguments)?;
            code = arguments[1].as_int().unwrap_or_default();
        }
        const DELETE: u16 = 46;
        const SPACE: u16 = 32;
        if event != "onkeydown" || code == i64::from(key.code) {
            return Ok(false);
        }
        let kind = self.ui.get().tree[id].kind;
        // The letter of the space bar is up to `OnKeyPress`.
        let has_text = matches!(
            kind,
            Kind::Edit | Kind::Memo | Kind::RichText | Kind::ComboBox
        );
        if key.code == DELETE {
            let mut forms = self.ui.change();
            forms.note_typed(id, "\u{7f}".into(), String::new());
        }
        Ok(!(key.code == SPACE && has_text))
    }

    /// Lets the script see or change letters before they reach the text.
    fn type_letters(&mut self, id: Id, text: &str) -> Result<()> {
        let hearers = self.hearers(id, "onkeypress");
        if hearers.is_empty() {
            return Ok(());
        }
        let mut wanted = Vec::new();
        for unit in text.encode_utf16() {
            if self.is_for_window(id, unit) {
                return Ok(());
            }
            let mut unit = unit;
            for (hearer, proc) in &hearers {
                if unit == 0 {
                    break;
                }
                let sender = Value::Object(self.object_of(*hearer));
                let mut arguments = [sender, i64::from(unit).into()];
                self.call_handler(*proc, &mut arguments)?;
                unit = arguments[1].as_int().unwrap_or_default() as u16;
            }
            if unit != 0 {
                wanted.push(unit);
            }
        }
        let wanted = String::from_utf16_lossy(&wanted);
        self.ui.change().note_typed(id, text.to_owned(), wanted);
        Ok(())
    }

    fn use_mouse(&mut self, id: Id, event: &str, mouse: Mouse) -> Result<()> {
        let proc = self.handler(id, event);
        if proc == ProcRef::Nil {
            return Ok(());
        }
        let mut arguments = vec![Value::Object(self.object_of(id))];
        if event != "onmousemove" {
            arguments.push(i64::from(mouse.button).into());
        }
        arguments.push(Value::Set(vec![mouse.held.0].into()));
        arguments.extend([mouse.x, mouse.y].map(|place| i64::from(place).into()));
        self.call_handler(proc, &mut arguments)
    }

    /// A button ends the window that is waited for.
    fn set_modal_result(&mut self, id: Id) {
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        let result = match (&forms.tree[id].data, forms.tree[id].kind) {
            (Data::Button { modal_result, .. }, _) => *modal_result,
            (_, Kind::BitmapButton) => forms.tree[id].look.button.modal_result,
            _ => return,
        };
        if let Some(form) = forms.tree.form_of(id) {
            forms.modal_results.insert(form, result);
        }
    }

    /// Asks the script about a link, which may also do something with it.
    fn open_link(&mut self, id: Id, link: &str) -> Result<()> {
        let proc = self.handler(id, "onlinkclick");
        if proc == ProcRef::Nil {
            return Ok(());
        }
        // Whether the link is an address or a name.
        let is_name = i64::from(!link.contains(':'));
        let sender = Value::Object(self.object_of(id));
        self.call_handler(proc, &mut [sender, link.into(), is_name.into()])
    }

    /// Does what the close button of a window does.
    pub(crate) fn close_form(&mut self, form: Id) -> Result<()> {
        if self.ui.get().modals.contains(&form) {
            // The one that waits for the window asks the script.
            let mut forms = self.ui.change();
            forms
                .modal_results
                .insert(form, setup_forms::modal_result::CANCEL);
            return Ok(());
        }
        match self.ask_to_close(form)? {
            CloseAction::None => Ok(()),
            CloseAction::Hide | CloseAction::Free | CloseAction::Minimize
                if self.is_wizard_form(form) =>
            {
                // Setup ends with its main window, unless its own handler keeps that open.
                self.wizard.is_done = true;
                Ok(())
            }
            CloseAction::Minimize => {
                self.ui.change().tree.minimize(form);
                Ok(())
            }
            CloseAction::Default => self.cancel(),
            CloseAction::Hide => self.set_form_visible(form, false),
            CloseAction::Free => {
                self.set_form_visible(form, false)?;
                let object = self.object_of(form);
                self.free_object(object);
                Ok(())
            }
        }
    }

    fn is_wizard_form(&self, form: Id) -> bool {
        self.ui.get().wizard.as_ref().map(|form| form.form) == Some(form)
    }

    /// Asks the script whether a window may close, and what happens to it then.
    pub(crate) fn ask_to_close(&mut self, form: Id) -> Result<CloseAction> {
        let sender = Value::Object(self.object_of(form));
        let asks = self.handler(form, "onclosequery");
        if asks != ProcRef::Nil {
            let mut arguments = [sender.clone(), true.into()];
            self.call_handler(asks, &mut arguments)?;
            if !arguments[1].as_bool().unwrap_or(true) {
                return Ok(CloseAction::None);
            }
        }
        let closes = self.handler(form, "onclose");
        if closes == ProcRef::Nil {
            return Ok(match self.is_wizard_form(form) {
                true => CloseAction::Default,
                false => CloseAction::Hide,
            });
        }
        let mut arguments = [sender, (CloseAction::Hide as i64).into()];
        self.call_handler(closes, &mut arguments)?;
        Ok(match arguments[1].as_int() {
            Some(0) => CloseAction::None,
            Some(2) => CloseAction::Free,
            Some(3) => CloseAction::Minimize,
            _ => CloseAction::Hide,
        })
    }

    /// Shows or hides a window, and tells the script.
    pub(crate) fn set_form_visible(&mut self, form: Id, is_visible: bool) -> Result<()> {
        if self.ui.get().tree[form].is_visible == is_visible {
            return Ok(());
        }
        {
            let mut forms = self.ui.change();
            forms.tree[form].is_visible = is_visible;
            forms.touch();
        }
        // The script hears of it before the user sees it, as in Delphi.
        self.fire(form, if is_visible { "onshow" } else { "onhide" })?;
        self.sync_wizard_form();
        let is_own = self
            .ui
            .get()
            .tree
            .get(form)
            .is_some_and(|own| own.is_visible)
            && !self.is_wizard_form(form);
        if is_own && is_visible {
            self.ui.change().focus_first(form);
        }
        self.ui.show();
        // Windows tells of it later, which then is no news.
        match is_own && is_visible {
            true => self.activate(Some(form)),
            false => Ok(()),
        }
    }

    /// Shows the wizard or hides it, and gives the state to its window.
    pub(crate) fn show_wizard(&mut self, is_visible: bool) {
        let form = self.ui.get().wizard.as_ref().map(|form| form.form);
        if let Some(form) = form
            && let Err(error) = self.set_form_visible(form, is_visible)
        {
            self.show_error(&error);
        }
        self.publish();
    }

    /// Tells the script that another of its windows is in front.
    pub(crate) fn activate(&mut self, form: Option<Id>) -> Result<()> {
        let before = std::mem::replace(&mut self.ui.change().active, form);
        if before == form {
            return Ok(());
        }
        if let Some(before) = before
            && self.ui.get().tree.get(before).is_some()
        {
            self.fire(before, "ondeactivate")?;
        }
        match form {
            Some(form) => self.fire(form, "onactivate"),
            None => Ok(()),
        }
    }

    /// Asks the script about a page with the handler of the page itself. Returns nothing without one.
    pub(crate) fn ask_page(&mut self, page: PageId, event: &str) -> Result<Option<bool>> {
        let Some((sender, proc)) = self.page_handler(page, event) else {
            return Ok(None);
        };
        let result = self.call_script(proc, &mut [Value::Object(sender)])?;
        Ok(Some(
            result.and_then(|value| value.as_bool()).unwrap_or_default(),
        ))
    }

    /// The object of a page with its handler for an event.
    pub(crate) fn page_handler(&self, page: PageId, event: &str) -> Option<(ObjectRef, ProcRef)> {
        let index = self.wizard.index(page)?;
        let object = self.wizard.pages[index].object;
        let proc = self.code.object_handler(object, event)?;
        (proc != ProcRef::Nil).then_some((object, proc))
    }
}
