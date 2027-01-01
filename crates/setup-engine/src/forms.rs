// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The windows of an installer or uninstaller, and how they follow the state of the program.
//!
//! The windows are there even when nothing is shown, because scripts read and change their controls in any case.

use std::{
    cell::{Ref, RefCell, RefMut},
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::{Duration, Instant},
};

use setup_format::model::{AlphaFormat, DarkStyle, HeaderOptions};
use setup_forms::{
    Contents, Data, Font, Id, ImageBox, Input, Kind, Metrics, ProgressState, Style, Texts, Tree,
    UninstallForm, Weight, WizardForm, images, modal_result, picture, retyped, split_mnemonic,
};
use setup_win::{
    dialogs::{self, Answer},
    fonts, icons, messages, window_procedures,
};

use crate::{
    app::{App, Cx},
    check_list::CheckList,
    messages::Messages,
    ui::{Question, ask_with_box},
    wizard::{Page, PageId},
};

/// Where windows are shown, and what the user does in them is heard.
pub trait Screen {
    /// Shows the windows as they are now.
    fn show(&mut self, tree: &Tree, dpi: i32, is_dark: bool);

    /// Waits for what the user does next, or for `time` to pass.
    fn wait(&mut self, time: Option<Duration>) -> Option<Input>;

    /// Sets a picture, as a PNG.
    fn set_image(&mut self, number: u32, png: &[u8]);

    /// The handle of the window of a form that the tree has shown, or nothing while it is not there yet. Without
    /// windows, it is 0.
    fn handle(&mut self, form: Id) -> Option<isize> {
        let _ = form;
        Some(0)
    }

    /// Whether Windows shows and hides those windows that a script may ask Windows about, as the tree says.
    fn is_settled(&self, tree: &Tree) -> bool {
        let _ = tree;
        true
    }

    /// Lets the control of a form have the key that waits for this, or not if the script `is_taken` it.
    fn answer_key(&mut self, form: Id, is_taken: bool) {
        let _ = (form, is_taken);
    }

    /// Sets the theme of the author, as JSON. Windows that are shown already keep theirs.
    fn set_theme(&mut self, theme: &str) {
        let _ = theme;
    }

    /// What went wrong with the windows since the last call, for the log. They went on without it.
    fn problem(&mut self) -> Option<String> {
        None
    }

    /// Answers a question in the place of a box of Windows. A screen for people leaves that to the box.
    fn answer(&mut self, question: &Question<'_>) -> Option<(Answer, bool)> {
        let _ = question;
        None
    }

    /// Whether it tells when an event such as `onkeydown` happens to a control. A script cannot listen to the others.
    fn tells(&self, _kind: Kind, _event: &str) -> bool {
        false
    }
}

/// `clNone`, for no color at all.
pub(crate) const NO_COLOR: i32 = 0x1FFF_FFFF;

/// Measures with the fonts of Windows.
#[derive(Clone, Copy, Debug)]
pub struct WindowsMetrics;

pub(crate) fn font(font: &Font) -> fonts::Font<'_> {
    fonts::Font {
        name: &font.name,
        height: font.height,
        is_bold: font.weight == Weight::Bold,
        is_italic: font.is_italic,
        is_underlined: font.is_underlined,
        is_struck_out: font.is_struck_out,
    }
}

impl Metrics for WindowsMetrics {
    fn dpi(&self) -> i32 {
        fonts::dpi()
    }

    fn has_font(&self, name: &str) -> bool {
        fonts::exists(name)
    }

    fn base_units(&self, own: &Font) -> (i32, i32) {
        fonts::base_units(font(own))
    }

    fn width(&self, text: &str, own: &Font, has_mnemonic: bool) -> i32 {
        match has_mnemonic {
            true => fonts::size(font(own), &split_mnemonic(text).0, None).0,
            false => fonts::size(font(own), text, None).0,
        }
    }

    fn height(&self, text: &str, own: &Font, width: i32) -> i32 {
        fonts::size(font(own), text, Some(width)).1
    }
}

/// All windows of the program.
pub struct Forms {
    /// The controls.
    pub tree: Tree,
    /// How windows look.
    pub style: Style,
    /// The window of the installer.
    pub wizard: Option<WizardForm>,
    /// The window of the uninstaller.
    pub uninstaller: Option<UninstallForm>,
    screen: Option<Box<dyn Screen>>,
    /// What was typed into a control, and what the script made of it, until the text changes.
    typed: Option<(Id, String, String)>,
    /// What the user did while the program was busy.
    waiting: VecDeque<Input>,
    /// The label that was dragged last.
    pub(crate) dragged: Option<Id>,
    /// The label with the pointer of a drag, and the pointer that it had.
    pub(crate) dragged_over: Option<(Id, i32)>,
    /// Whether the user pressed Cancel while the program was busy.
    cancels: bool,
    is_dark: bool,
    is_changed: bool,
    last_shown: Option<Instant>,
    /// What the wizard and its controls agree on.
    pub(crate) shown: Shown,
    /// Whether the script may have changed a control of the wizard.
    pub(crate) is_touched: bool,
    /// The control with the keyboard, as far as the script has heard.
    pub(crate) focused: Option<Id>,
    /// The window of the program that is in front, as far as the script was told.
    pub(crate) active: Option<Id>,
    /// The windows that the script waits for, the last one in front.
    pub(crate) modals: Vec<Id>,
    /// What those windows end with, or 0.
    pub(crate) modal_results: HashMap<Id, i32>,
    /// The progress bars of the pages that a script shows, the last one in front.
    pub(crate) bars: Vec<Id>,
    /// The pictures by their numbers, for scripts that read them.
    pictures: HashMap<u32, picture::Picture>,
}

/// Whether a button is there and works, and its text.
#[derive(Default)]
pub(crate) struct ShownButton {
    caption: Option<String>,
    is_visible: Option<bool>,
    pub is_enabled: Option<bool>,
}

/// The state that the wizard and its controls agreed on last.
///
/// Both sides can change it: the program its own state, and a script or the user the controls. Whatever differs from
/// this is new, and goes to the other side. Nothing stands for what the program shows again, whatever a script did.
#[derive(Default)]
pub(crate) struct Shown {
    is_visible: Option<bool>,
    pub buttons: [ShownButton; 3],
    checks: [Option<bool>; 3],
    edits: [Option<String>; 6],
    no_icons: Option<bool>,
    pub has_group: Option<bool>,
    types: Option<Vec<String>>,
    type_index: Option<Option<usize>>,
    lists: [Option<CheckList>; 3],
    shows_components: Option<bool>,
    space: Option<String>,
    shows_run_list: Option<bool>,
    asks_for_restart: Option<bool>,
    ready_memo: Option<String>,
    pub shows_ready_memo: Option<bool>,
    pub ready_label: Option<String>,
    finished_label: Option<String>,
    preparing: Option<(String, String, bool)>,
    pub page: Option<(PageId, String, String)>,
}

/// Moves a value to the side that does not have it yet. Returns it when that is the control.
fn exchange<T: Clone + PartialEq>(shown: &mut Option<T>, own: &mut T, control: T) -> Option<T> {
    if shown.as_ref() != Some(own) {
        *shown = Some(own.clone());
        return (control != *own).then(|| own.clone());
    }
    if control != *own {
        *own = control;
        *shown = Some(own.clone());
    }
    None
}

/// Whether a value has to go to the control, which has no way back.
fn is_new<T: Clone + PartialEq>(shown: &mut Option<T>, own: &T) -> bool {
    let is_new = shown.as_ref() != Some(own);
    if is_new {
        *shown = Some(own.clone());
    }
    is_new
}

/// The windows, for all parts of the program that need them.
#[derive(Clone)]
pub struct SharedForms(Rc<RefCell<Forms>>);

impl std::fmt::Debug for SharedForms {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SharedForms")
    }
}

/// Waits for something that windows do, and answers what they ask meanwhile.
fn wait_until(limit: Duration, mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() && start.elapsed() < limit {
        messages::answer_sent();
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl SharedForms {
    /// No windows yet. Without a screen, none of them is ever shown.
    pub fn new(screen: Option<Box<dyn Screen>>) -> Self {
        Self(Rc::new(RefCell::new(Forms {
            tree: Tree::default(),
            style: Style::default(),
            wizard: None,
            uninstaller: None,
            screen,
            typed: None,
            waiting: VecDeque::new(),
            dragged: None,
            dragged_over: None,
            cancels: false,
            is_dark: false,
            is_changed: false,
            last_shown: None,
            shown: Shown::default(),
            is_touched: false,
            focused: None,
            active: None,
            modals: Vec::new(),
            modal_results: HashMap::new(),
            bars: Vec::new(),
            pictures: HashMap::new(),
        })))
    }

    /// Reads the windows.
    pub fn get(&self) -> Ref<'_, Forms> {
        self.0.borrow()
    }

    /// Changes the windows. `show` shows the changes.
    pub fn change(&self) -> RefMut<'_, Forms> {
        self.0.borrow_mut()
    }

    /// The handle of the window of a form. From now on, the form has the same window until it is freed.
    ///
    /// Nothing is borrowed while this waits, as windows may ask procedures of the script before they come up.
    pub(crate) fn window_of(&self, form: Id) -> isize {
        // NSH may have to start first.
        const LIMIT: Duration = Duration::from_secs(20);
        if !self.change().keep_window(form) {
            return 0;
        }
        let mut handle = None;
        wait_until(LIMIT, || {
            handle = match &mut self.change().screen {
                Some(screen) => screen.handle(form),
                None => Some(0),
            };
            handle.is_some()
        });
        handle.unwrap_or_default()
    }

    /// Waits until Windows shows the windows as they are, for a script that is about to ask Windows about them.
    pub(crate) fn settle(&self) {
        const LIMIT: Duration = Duration::from_secs(2);
        // A window that waits for a procedure of the script cannot go on.
        if window_procedures::is_calling() {
            return;
        }
        let is_settled = || {
            let forms = self.get();
            let screen = forms.screen.as_ref();
            screen.is_none_or(|screen| screen.is_settled(&forms.tree))
        };
        if is_settled() {
            return;
        }
        // The windows may not know of it yet.
        if self.get().is_changed {
            self.show();
        }
        wait_until(LIMIT, is_settled);
    }

    /// Shows the changes now.
    pub fn show(&self) {
        self.change().show();
    }

    /// Asks a question in a box of Windows, and waits for the answer. The second value tells whether the check box is
    /// checked.
    pub fn ask(&self, question: &Question<'_>) -> (Answer, bool) {
        self.settle();
        // Nothing is borrowed while the box is open.
        let answer = self.change().answer(question);
        if let Some(answer) = answer {
            return answer;
        }
        let is_fatal = question.kind == dialogs::Kind::CriticalError;
        self.change().show_question(Some(is_fatal));
        let answer = ask_with_box(question, dialogs::front_window());
        self.change().show_question(None);
        answer
    }

    /// Lets windows do their work.
    pub fn process(&self) {
        messages::process_messages();
        self.change().process();
        // As in the original, a window is there before the program goes on, and its script has heard of that.
        self.settle();
    }

    /// Lets windows do their work. Returns whether the user wants to cancel.
    pub fn process_events(&self) -> bool {
        self.process();
        std::mem::take(&mut self.change().cancels)
    }

    /// Leaves time to read that changes were undone.
    pub fn end_rollback(&self) {
        const PAUSE: u32 = 500;
        let is_visible = {
            let mut forms = self.change();
            forms.show();
            let form = forms.wizard.as_ref().map(|form| form.form);
            form.is_some_and(|form| forms.tree[form].is_visible)
        };
        if is_visible {
            messages::sleep(PAUSE);
        }
    }
}

impl Forms {
    fn answer(&mut self, question: &Question<'_>) -> Option<(Answer, bool)> {
        self.screen.as_mut()?.answer(question)
    }

    /// Asks a question in a box of Windows, as long as all other windows wait.
    pub fn ask(&mut self, question: &Question<'_>) -> (Answer, bool) {
        self.answer(question)
            .unwrap_or_else(|| ask_with_box(question, dialogs::front_window()))
    }

    /// What went wrong with the windows, for the log.
    pub(crate) fn problem(&mut self) -> Option<String> {
        self.screen.as_mut()?.problem()
    }

    /// Whether windows are shown.
    pub fn has_screen(&self) -> bool {
        self.screen.is_some()
    }

    /// Whether the windows are dark.
    pub fn is_dark(&self) -> bool {
        self.is_dark
    }

    /// Shows the changes now.
    pub fn show(&mut self) {
        self.tree.prepare_forms();
        self.tree.show_link_labels(&WindowsMetrics);
        if let Some(screen) = &mut self.screen {
            screen.show(&self.tree, WindowsMetrics.dpi(), self.is_dark);
        }
        self.is_changed = false;
        self.last_shown = Some(Instant::now());
    }

    /// Shows a change soon, together with the ones that follow it at once.
    pub fn show_soon(&mut self) {
        const PAUSE: Duration = Duration::from_millis(30);
        self.is_changed = true;
        if self.last_shown.is_none_or(|last| last.elapsed() >= PAUSE) {
            self.show();
        }
    }

    /// Sets a picture for the controls with this number.
    pub fn set_image(&mut self, number: u32, image: &picture::Picture) {
        if let Some(screen) = &mut self.screen {
            screen.set_image(number, &image.to_png());
        }
        self.pictures.insert(number, image.clone());
    }

    /// Gives a control a picture of its own.
    pub(crate) fn set_picture(&mut self, id: Id, picture: &picture::Picture) {
        let number = images::FIRST_OF_SCRIPT + id.0;
        let is_empty = picture.width == 0 || picture.height == 0;
        if !is_empty {
            self.set_image(number, picture);
        }
        if let Data::Image(image) = &mut self.tree[id].data {
            image.image = (!is_empty).then_some(number);
        }
        self.touch();
    }

    /// The picture that a control shows.
    pub(crate) fn picture_of(&self, id: Id) -> Option<picture::Picture> {
        match &self.tree[id].data {
            Data::Image(image) => self.pictures.get(&image.image?).cloned(),
            _ => None,
        }
    }

    /// Removes a control that a script freed.
    pub(crate) fn forget(&mut self, id: Id) {
        self.tree.remove(id);
        if self.focused == Some(id) {
            self.focused = None;
        }
        self.modals.retain(|own| *own != id);
        self.bars.retain(|own| *own != id);
        self.modal_results.remove(&id);
        self.pictures.remove(&(images::FIRST_OF_SCRIPT + id.0));
    }

    /// Colors the progress bar while a question is open. `is_fatal` tells about the question, and nothing that it is
    /// answered.
    fn show_question(&mut self, is_fatal: Option<bool>) {
        let main = self.progress_bar().filter(|bar| self.tree.is_shown(*bar));
        let Some(bar) = self.bars.last().copied().or(main) else {
            return;
        };
        if let Data::Progress { state, .. } = &mut self.tree[bar].data {
            *state = match is_fatal {
                Some(true) => ProgressState::Error,
                Some(false) => ProgressState::Paused,
                None => ProgressState::Normal,
            };
        }
        self.show();
    }

    /// Does as if the user did something, once the script has returned.
    pub(crate) fn press(&mut self, input: Input) {
        self.waiting.push_back(input);
    }

    /// What the user did while the program was busy. The controls have done their own part of it.
    pub(crate) fn next_waiting(&mut self) -> Option<Input> {
        while let Some(input) = self.waiting.pop_front() {
            if let Some(input) = self.accept(input) {
                return Some(input);
            }
        }
        None
    }

    /// Lets a control do its own part of an input. Returns nothing if the input does not count.
    fn accept(&mut self, mut input: Input) -> Option<Input> {
        if !self.is_open(&input) {
            if let Input::KeyDown(form, key) = input {
                self.answer_key(form, key, true);
            }
            return None;
        }
        if matches!(input, Input::KeyDown(..)) {
            self.typed = None;
        }
        let mut place = None;
        if let Input::Change(id, text) = &mut input
            && let Some((_, typed, wanted)) = self.typed.take_if(|typed| typed.0 == *id)
            && let Some(control) = self.tree.get(*id)
        {
            let lines = |text: &str| text.replace("\r\n", "\n");
            let (typed, wanted) = (typed.replace('\r', "\n"), wanted.replace('\r', "\n"));
            let before = lines(&control.text);
            if let Some((new, start)) = retyped(&before, &lines(text), &typed, &wanted) {
                // The program counts the two letters at the end of a line.
                let ends = match control.kind {
                    Kind::Memo => new
                        .encode_utf16()
                        .take(start)
                        .filter(|unit| *unit == 10)
                        .count(),
                    _ => 0,
                };
                place = Some((*id, start + ends, new == before));
                *text = new;
            }
        }
        let counts = match place {
            Some((_, _, true)) => false,
            _ => self.tree.apply(&input),
        };
        if let Some((id, start, _)) = place {
            self.tree.restore_edit(id, start);
            self.show();
        }
        counts.then_some(input)
    }

    /// Gives the keyboard to the first control of a window, if the script gave it to none.
    pub(crate) fn focus_first(&mut self, form: Id) {
        if let Data::Form { active: None, .. } = self.tree[form].data
            && let Some(first) = self.tree.tab_stops(form).first().copied()
        {
            self.tree.focus(first);
            self.touch();
        }
    }

    /// Says what becomes of a key that waits, once the script has heard of it.
    pub(crate) fn answer_key(&mut self, form: Id, key: setup_forms::Key, is_taken: bool) {
        if key.waits
            && let Some(screen) = &mut self.screen
        {
            screen.answer_key(form, is_taken);
        }
    }

    /// Whether a script can listen to an event of a control. Without a screen, nothing ever happens to one.
    pub(crate) fn tells(&self, kind: Kind, event: &str) -> bool {
        let screen = self.screen.as_ref();
        screen.is_none_or(|screen| screen.tells(kind, event))
    }

    /// Notes what the script made of typed letters, for the change of the text that follows.
    pub(crate) fn note_typed(&mut self, id: Id, typed: String, wanted: String) {
        self.typed = Some((id, typed, wanted));
    }

    /// Waits for what the user does next. Controls have done their own part of it already. Returns nothing when there is
    /// no window to do something in, or when the time is over.
    pub fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        if self.is_changed {
            self.show();
        }
        if !self.has_window() {
            return None;
        }
        loop {
            let input = match self.waiting.pop_front() {
                Some(input) => input,
                None => self.screen.as_mut()?.wait(time)?,
            };
            if let Some(input) = self.accept(input) {
                return Some(input);
            }
        }
    }

    /// Whether there is a window that the user can do something in.
    pub fn has_window(&self) -> bool {
        self.screen.is_some()
            && self
                .tree
                .forms()
                .iter()
                .any(|form| self.tree[*form].is_visible)
    }

    /// Gives a form the same window until it is freed. Returns whether it is a form.
    fn keep_window(&mut self, form: Id) -> bool {
        let Data::Form { keeps_window, .. } = &mut self.tree[form].data else {
            return false;
        };
        if !std::mem::replace(keeps_window, true) || self.is_changed {
            self.show();
        }
        true
    }

    /// Whether the window of an input can be used. Those behind one that is waited for cannot.
    fn is_open(&self, input: &Input) -> bool {
        let form = self.tree.form_of(input.control());
        for own in self.tree.forms().iter().rev() {
            if !self.tree[*own].is_visible {
                continue;
            }
            if Some(*own) == form {
                return true;
            }
            if matches!(self.tree[*own].data, Data::Form { is_modal: true, .. }) {
                return false;
            }
        }
        false
    }

    /// Notes that a script changed controls.
    pub(crate) fn touch(&mut self) {
        self.is_touched = true;
        self.is_changed = true;
    }

    /// Hears what the user did while the program is busy.
    pub fn process(&mut self) {
        if self.is_changed {
            self.show_soon();
        }
        let cancel = match (&self.wizard, &self.uninstaller) {
            (Some(form), _) => Some((form.form, form.cancel_button)),
            (_, Some(form)) => Some((form.form, form.cancel_button)),
            _ => None,
        };
        while let Some(input) = self
            .screen
            .as_mut()
            .and_then(|screen| screen.wait(Some(Duration::ZERO)))
        {
            match (&input, cancel) {
                (Input::Click(id) | Input::Close(id), Some((form, button)))
                    if *id == form || *id == button =>
                {
                    self.cancels |= self.tree.is_shown(button) && self.tree.is_usable(button);
                }
                _ => self.waiting.push_back(input),
            }
        }
    }

    /// Shows a window, and waits until a button ends it. `handle` hears all else. Returns the result of the button.
    pub fn show_modal(&mut self, form: Id, mut handle: impl FnMut(&mut Self, &Input)) -> i32 {
        self.tree[form].is_visible = true;
        if let Data::Form { is_modal, .. } = &mut self.tree[form].data {
            *is_modal = true;
        }
        loop {
            self.show();
            let Some(input) = self.wait(None) else {
                return modal_result::CANCEL;
            };
            if self.tree.form_of(input.control()) != Some(form) {
                continue;
            }
            match input {
                Input::Close(_) => return modal_result::CANCEL,
                Input::Click(id) => match self.tree[id].data {
                    Data::Button { modal_result, .. } if modal_result != 0 => return modal_result,
                    _ => handle(self, &input),
                },
                _ => handle(self, &input),
            }
        }
    }

    /// Removes a window that is not needed any more.
    pub fn close(&mut self, form: Id) {
        self.tree.remove(form);
        self.show();
    }

    fn progress_bar(&self) -> Option<Id> {
        let wizard = self.wizard.as_ref().map(|form| form.progress_gauge);
        wizard.or(self.uninstaller.as_ref().map(|form| form.progress_bar))
    }

    /// Shows how far the work is.
    pub fn set_progress(&mut self, done: u32, all: u32) {
        let Some(bar) = self.progress_bar() else {
            return;
        };
        if let Data::Progress {
            maximum, position, ..
        } = &mut self.tree[bar].data
        {
            *maximum = i32::try_from(all).unwrap_or(i32::MAX);
            *position = i32::try_from(done).unwrap_or(i32::MAX);
        }
        self.show_soon();
    }

    /// Shows that changes are undone.
    pub fn show_rollback(&mut self) {
        if let Some(bar) = self.progress_bar() {
            if let Data::Progress { state, .. } = &mut self.tree[bar].data {
                *state = ProgressState::Error;
            }
        }
        if let Some(button) = self.wizard.as_ref().map(|form| form.cancel_button) {
            self.tree[button].is_enabled = false;
        }
        self.show();
    }

    /// Shows what is being done.
    pub fn set_status(&mut self, text: &str) {
        let wizard = self.wizard.as_ref().map(|form| form.status_label);
        let label = wizard.or(self.uninstaller.as_ref().map(|form| form.status_label));
        if let Some(label) = label {
            text.clone_into(&mut self.tree[label].text);
            self.show_soon();
        }
    }

    /// Shows the file that is being worked on.
    pub fn set_filename(&mut self, name: &str) {
        if let Some(label) = self.wizard.as_ref().map(|form| form.filename_label) {
            name.clone_into(&mut self.tree[label].text);
            self.show_soon();
        }
    }
}

/// The texts of a language, with the names that belong into them.
pub(crate) struct Named<'a> {
    pub messages: &'a Messages,
    pub expand: &'a dyn Fn(&str) -> String,
}

impl Texts for Named<'_> {
    fn text(&self, name: &str) -> String {
        self.messages.get(name).to_owned()
    }

    fn expanded(&self, name: &str) -> String {
        (self.expand)(name)
    }
}

/// The control of a page.
pub fn page_control(form: &WizardForm, page: &Page) -> Option<Id> {
    Some(match page.id {
        PageId::WELCOME => form.welcome_page,
        PageId::LICENSE => form.license_page,
        PageId::PASSWORD => form.password_page,
        PageId::INFO_BEFORE => form.info_before_page,
        PageId::USER_INFO => form.user_info_page,
        PageId::SELECT_DIR => form.select_dir_page,
        PageId::SELECT_COMPONENTS => form.select_components_page,
        PageId::SELECT_PROGRAM_GROUP => form.select_program_group_page,
        PageId::SELECT_TASKS => form.select_tasks_page,
        PageId::READY => form.ready_page,
        PageId::PREPARING => form.preparing_page,
        PageId::INSTALLING => form.installing_page,
        PageId::INFO_AFTER => form.info_after_page,
        PageId::FINISHED => form.finished_page,
        _ => return page.control,
    })
}

impl App {
    /// Whether the windows have the look that the script asks for. People who need a high contrast, or who pass
    /// `/NOSTYLE`, get that of Setup itself.
    pub fn has_style(&self) -> bool {
        !setup_win::system::has_high_contrast() && !self.parameters.no_style
    }

    /// Whether the windows are dark.
    pub fn is_dark(&self) -> bool {
        self.has_style()
            && match self.setup.header.wizard_dark_style {
                DarkStyle::Light => false,
                DarkStyle::Dark => true,
                DarkStyle::Dynamic => setup_win::system::is_dark(),
            }
    }

    /// Takes the look of the windows from the compiled script.
    pub fn set_style(&mut self) {
        let setup = self.setup.clone();
        let header = &setup.header;
        let language = setup.languages.get(self.language);
        let options = header.options;
        let mut style = Style {
            size_percent: (header.wizard_size_percent_x, header.wizard_size_percent_y),
            keeps_aspect_ratio: options.contains(HeaderOptions::WIZARD_KEEP_ASPECT_RATIO),
            right_to_left: self.right_to_left,
            is_modern: options.contains(HeaderOptions::WIZARD_MODERN),
            hides_bevels: options.contains(HeaderOptions::WIZARD_BEVELS_HIDDEN),
            ..Style::default()
        };
        if let Some(language) = language {
            style.font = (language.dialog_font_name.clone(), language.dialog_font_size);
            style.base_scale = (
                language.dialog_font_base_scale_width,
                language.dialog_font_base_scale_height,
            );
            style.welcome_font = (
                language.welcome_font_name.clone(),
                language.welcome_font_size,
            );
        }
        let (has_style, is_dark) = (self.has_style(), self.is_dark());
        let mut forms = self.ui.change();
        forms.style = style;
        if let Some(screen) = &mut forms.screen
            && has_style
            && !header.wizard_theme.is_empty()
        {
            screen.set_theme(&header.wizard_theme);
        }
        forms.is_dark = is_dark;
        const ICON_SIZE: u32 = 64;
        for (number, name) in [
            (images::SETUP, "MAINICON"),
            (images::UNINSTALL, "Z_UNINSTALLICON"),
        ] {
            let dark = format!("{name}_DARK");
            let dots = forms
                .is_dark
                .then(|| icons::draw(&dark, ICON_SIZE))
                .flatten()
                .or_else(|| icons::draw(name, ICON_SIZE));
            if let Some(dots) = dots {
                let (width, height) = (ICON_SIZE, ICON_SIZE);
                forms.set_image(
                    number,
                    &picture::Picture {
                        width,
                        height,
                        dots,
                    },
                );
            }
        }
    }

    /// Creates the window of the uninstaller. `name` is that of the app.
    pub(crate) fn create_uninstall_form(&mut self, name: &str) {
        self.set_style();
        let messages = self.messages.clone();
        let title = messages.format("UninstallAppFullTitle", &[name]);
        let description = messages.format("UninstallStatusLabel", &[name]);
        let status = messages.format("StatusUninstalling", &[name]);
        let texts = Named {
            messages: &messages,
            expand: &|name| messages.get(name).to_owned(),
        };
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        forms.uninstaller = Some(UninstallForm::new(
            &mut forms.tree,
            &forms.style,
            &WindowsMetrics,
            &texts,
            (&title, &description, &status),
        ));
    }
}

impl Cx<'_> {
    /// Shows the window of the uninstaller.
    pub(crate) fn show_uninstall_form(&mut self) -> crate::Result<()> {
        let form = self.ui.get().uninstaller.as_ref().map(|form| form.form);
        form.map_or(Ok(()), |form| self.set_form_visible(form, true))
    }

    /// Creates the window of the wizard, once its state is there.
    pub(crate) fn create_wizard_form(&mut self) {
        self.set_style();
        let setup = self.setup.clone();
        let header = &setup.header;
        let options = header.options;
        let is_dark = self.ui.get().is_dark;
        let dynamic = is_dark && header.wizard_dark_style == DarkStyle::Dynamic;
        let pictures = &setup.images;
        let pick = |usual, dark: &'_ Vec<Vec<u8>>| -> Vec<Vec<u8>> {
            match dynamic && !dark.is_empty() {
                true => dark.clone(),
                false => Vec::clone(usual),
            }
        };
        let large = pick(&pictures.wizard, &pictures.wizard_dynamic_dark);
        let small = pick(&pictures.wizard_small, &pictures.wizard_small_dynamic_dark);
        let back = pick(&pictures.wizard_back, &pictures.wizard_back_dynamic_dark);
        let color = |usual, dark| match dynamic {
            true => dark,
            false => usual,
        };
        let first_small = small.first().and_then(|image| picture::size(image));
        let contents = Contents {
            caption: self.wizard.caption.clone(),
            disk_space: self.space_message(
                "DiskSpaceMBLabel",
                "DiskSpaceGBLabel",
                self.sizes.minimum,
            ),
            needs_serial: self.wizard.needs_serial,
            has_only_custom_type: setup.types.len() == 1 && setup.types[0].is_custom,
            types: self.wizard.types.clone(),
            allows_no_icons: options.contains(HeaderOptions::ALLOW_NO_ICONS),
            shows_tasks_lines: options.contains(HeaderOptions::SHOW_TASKS_TREE_LINES),
            documents: [
                self.license_text().to_vec(),
                self.info_before_text().to_vec(),
                self.info_after_text().to_vec(),
            ],
            has_square_image: large
                .first()
                .and_then(|image| picture::size(image))
                .is_some_and(|(width, height)| width == height),
            small_image: first_small
                .map(|(width, height)| (width as i32, height as i32, small.len())),
            image_colors: (
                Some(color(
                    header.wizard_image_back_color,
                    header.wizard_image_back_color_dynamic_dark,
                )),
                Some(color(
                    header.wizard_small_image_back_color,
                    header.wizard_small_image_back_color_dynamic_dark,
                )),
            ),
            image_opacity: header.wizard_image_opacity,
            stretches_images: options.contains(HeaderOptions::WIZARD_IMAGE_STRETCH),
        };
        let expand = |name: &str| self.message(name);
        let texts = Named {
            messages: &self.messages,
            expand: &expand,
        };
        let mut forms = self.ui.change();
        let forms = &mut *forms;
        let form = WizardForm::new(
            &mut forms.tree,
            &forms.style,
            &WindowsMetrics,
            &texts,
            &contents,
        );
        let back_color = match self.has_style() {
            true => color(
                header.wizard_back_color,
                header.wizard_back_color_dynamic_dark,
            ),
            false => NO_COLOR,
        };
        forms.tree[form.form].color = (back_color != NO_COLOR).then_some(back_color);
        let alpha = match header.wizard_image_alpha_format {
            AlphaFormat::Ignored => picture::Alpha::Ignored,
            AlphaFormat::Defined => picture::Alpha::Defined,
            AlphaFormat::Premultiplied => picture::Alpha::Premultiplied,
        };
        for (number, images, control) in [
            (images::WIZARD, &large, form.wizard_bitmap_image),
            (images::WIZARD_SMALL, &small, form.wizard_small_bitmap_image),
            (images::WIZARD_BACK, &back, form.form),
        ] {
            let place = forms.tree[control].bounds;
            let place = (place.width.unsigned_abs(), place.height.unsigned_abs());
            let sizes: Vec<_> = images
                .iter()
                .map(|image| picture::size(image).unwrap_or_default())
                .collect();
            // The compiler checked the images, so only a damaged one is left out.
            let image = picture::choose(&sizes, place).map(|index| &images[index]);
            if let Some(image) = image.and_then(|image| picture::Picture::read(image, alpha).ok()) {
                forms.set_image(number, &image);
                if number == images::WIZARD_BACK {
                    if let Data::Form { back_image, .. } = &mut forms.tree[control].data {
                        *back_image = ImageBox {
                            image: Some(number),
                            stretches: contents.stretches_images,
                            is_centered: true,
                            opacity: header.wizard_back_image_opacity,
                            ..ImageBox::default()
                        };
                    }
                }
            }
        }
        // What the layout shows until the program has something to say.
        forms.shown.ready_label = Some(String::new());
        forms.shown.finished_label = Some(String::new());
        forms.shown.shows_ready_memo = Some(true);
        forms.wizard = Some(form);
    }

    /// Brings the wizard and its controls together: what the program changed goes to the controls, and what the user or a
    /// script changed in them goes to the wizard.
    pub(crate) fn sync_wizard_form(&mut self) {
        let space = self.space_message(
            "ComponentsDiskSpaceMBLabel",
            "ComponentsDiskSpaceGBLabel",
            self.sizes.selected,
        );
        let app = &mut *self.app;
        let ui = app.ui.clone();
        let mut forms = ui.change();
        let forms = &mut *forms;
        forms.is_touched = false;
        let Some(form) = forms.wizard.clone() else {
            return;
        };
        let (tree, wizard, metrics) = (&mut forms.tree, &mut app.wizard, &WindowsMetrics);
        let shown = &mut forms.shown;
        let is_visible = tree[form.form].is_visible;
        if let Some(value) = exchange(&mut shown.is_visible, &mut wizard.is_visible, is_visible) {
            tree[form.form].is_visible = value;
        }
        for (control, button, number) in [
            (form.back_button, &mut wizard.back_button, 0),
            (form.next_button, &mut wizard.next_button, 1),
            (form.cancel_button, &mut wizard.cancel_button, 2),
        ] {
            let (shown, control) = (&mut shown.buttons[number], &mut tree[control]);
            let text = control.text.clone();
            if let Some(value) = exchange(&mut shown.caption, &mut button.caption, text) {
                control.text = value;
            }
            let is_visible = control.is_visible;
            if let Some(value) = exchange(&mut shown.is_visible, &mut button.is_visible, is_visible)
            {
                control.is_visible = value;
            }
            let is_enabled = control.is_enabled;
            if let Some(value) = exchange(&mut shown.is_enabled, &mut button.is_enabled, is_enabled)
            {
                control.is_enabled = value;
            }
        }
        form.close_gap(tree);
        let own = tree[form.cancel_button].is_visible && tree[form.cancel_button].is_enabled;
        if let Data::Form {
            can_close,
            menu_item,
            ..
        } = &mut tree[form.form].data
        {
            *can_close = own;
            if menu_item.is_none() {
                *menu_item = Some(wizard.about_item.clone());
            }
        }

        for (number, [yes, no], own) in [
            (
                0,
                [form.license_accepted_radio, form.license_not_accepted_radio],
                &mut wizard.is_license_accepted,
            ),
            (
                1,
                [form.preparing_yes_radio, form.preparing_no_radio],
                &mut wizard.preparing.accepts,
            ),
            (2, [form.yes_radio, form.no_radio], &mut wizard.restarts),
        ] {
            let is_checked = tree[yes].data == Data::Check(Some(true));
            if let Some(value) = exchange(&mut shown.checks[number], own, is_checked) {
                tree[yes].data = Data::Check(Some(value));
                tree[no].data = Data::Check(Some(!value));
            }
        }
        for (number, edit, own) in [
            (0, form.password_edit, &mut wizard.password),
            (1, form.user_info_name_edit, &mut wizard.user_name),
            (2, form.user_info_org_edit, &mut wizard.user_organization),
            (3, form.user_info_serial_edit, &mut wizard.user_serial),
            (4, form.dir_edit, &mut wizard.dir),
            (5, form.group_edit, &mut wizard.group),
        ] {
            let text = tree[edit].text.clone();
            if let Some(value) = exchange(&mut shown.edits[number], own, text) {
                tree.set_edit(edit, &value);
            }
        }
        let is_checked = tree[form.no_icons_check].data == Data::Check(Some(true));
        if let Some(value) = exchange(&mut shown.no_icons, &mut wizard.no_icons, is_checked) {
            tree[form.no_icons_check].data = Data::Check(Some(value));
        }
        if is_new(&mut shown.has_group, &!wizard.no_icons) {
            tree[form.group_edit].is_enabled = !wizard.no_icons;
            tree[form.group_browse_button].is_enabled = !wizard.no_icons;
        }

        if let Data::List(list) = &mut tree[form.types_combo].data {
            if is_new(&mut shown.types, &wizard.types) {
                list.items.clone_from(&wizard.types);
            }
            let index = list.index;
            if let Some(value) = exchange(&mut shown.type_index, &mut wizard.type_index, index) {
                list.index = value;
            }
        }
        for (number, control, own) in [
            (0, form.components_list, &mut wizard.components),
            (1, form.tasks_list, &mut wizard.tasks),
            (2, form.run_list, &mut wizard.run_list),
        ] {
            if let Data::CheckList { list, .. } = &mut tree[control].data
                && let Some(value) = exchange(&mut shown.lists[number], own, list.clone())
            {
                *list = value;
            }
        }
        if is_new(&mut shown.shows_components, &wizard.shows_components) {
            tree[form.components_list].is_visible = wizard.shows_components;
            tree[form.components_disk_space_label].is_visible = wizard.shows_components;
        }
        if is_new(&mut shown.space, &space) {
            form.set_components_space(tree, metrics, &space);
        }

        if is_new(&mut shown.ready_label, &wizard.ready_label) {
            form.set_ready_label(tree, metrics, &wizard.ready_label);
        }
        let text = tree[form.ready_memo].text.clone();
        if let Some(value) = exchange(&mut shown.ready_memo, &mut wizard.ready_memo, text) {
            tree.set_edit(form.ready_memo, &value);
        }
        let has_memo = !wizard.ready_memo.is_empty();
        if shown.shows_ready_memo.is_none() {
            shown.shows_ready_memo = Some(has_memo);
            tree[form.ready_memo].is_visible = has_memo;
        }
        if is_new(&mut shown.finished_label, &wizard.finished_label) {
            form.set_finished_label(tree, metrics, &wizard.finished_label);
        }
        let shows_run_list = !wizard.asks_for_restart && !wizard.run_list.items.is_empty();
        if is_new(&mut shown.shows_run_list, &shows_run_list) {
            tree[form.run_list].is_visible = shows_run_list;
        }
        if is_new(&mut shown.asks_for_restart, &wizard.asks_for_restart) {
            tree[form.yes_radio].is_visible = wizard.asks_for_restart;
            tree[form.no_radio].is_visible = wizard.asks_for_restart;
        }

        let preparing = &wizard.preparing;
        let wanted = (
            preparing.label.clone(),
            preparing.programs.clone(),
            preparing.needs_restart,
        );
        // The page is cleared when it opens for the first time.
        let is_untouched = shown.preparing.is_none()
            && wizard.current != PageId::PREPARING
            && wanted == Default::default();
        if !is_untouched && is_new(&mut shown.preparing, &wanted) {
            form.clear_preparing(tree);
            let messages = &app.messages;
            let texts = Named {
                messages,
                expand: &|name| messages.get(name).to_owned(),
            };
            if !preparing.failure.is_empty() {
                let failure = (wanted.0.as_str(), wanted.2);
                form.show_failure(tree, metrics, &texts, failure);
            } else if !preparing.programs.is_empty() {
                let programs = (wanted.0.as_str(), wanted.1.as_str());
                form.show_applications(tree, metrics, &texts, programs);
            }
        }

        let Some(page) = wizard.pages.iter().find(|page| page.id == wizard.current) else {
            return;
        };
        let Some(control) = page_control(&form, page) else {
            return;
        };
        let wanted = (page.id, page.caption.clone(), page.description.clone());
        let was_shown = shown.page.as_ref().map(|shown| shown.0);
        if is_new(&mut shown.page, &wanted) {
            tree.set_label(form.page_name_label, &page.caption, metrics);
            tree.set_label(form.page_description_label, &page.description, metrics);
            if was_shown != Some(page.id) {
                form.show_page(tree, control);
                let is_outer = matches!(page.id, PageId::WELCOME | PageId::FINISHED);
                tree[form.beveled_label].is_visible =
                    !is_outer && !tree[form.beveled_label].text.is_empty();
                let failed = !preparing.failure.is_empty() && !preparing.needs_restart;
                let first = form.first_control(tree, control, failed);
                match (first, &mut tree[form.form].data) {
                    (Some(first), _) => tree.focus(first),
                    (None, Data::Form { active, .. }) => *active = None,
                    _ => {}
                }
            }
        }
    }
}
