// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The windows of an installer or uninstaller, and how they follow the state of the program.
//!
//! The windows are there even when nothing is shown, because scripts read and change their controls in any case.

use std::{
    cell::{Ref, RefCell, RefMut},
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use setup_format::model::{AlphaFormat, DarkStyle, HeaderOptions};
use setup_forms::{
    Contents, Data, Font, Id, ImageBox, Input, Metrics, ProgressState, Style, Texts, Tree,
    UninstallForm, Weight, WizardForm, images, modal_result, picture, split_mnemonic,
};
use setup_win::{
    dialogs::{self, Answer},
    fonts, icons, messages,
};

use crate::{
    app::{App, Cx},
    messages::Messages,
    ui::{Event, Question, ask_with_box},
    wizard::PageId,
};

/// Where windows are shown, and what the user does in them is heard.
pub trait Screen {
    /// Shows the windows as they are now.
    fn show(&mut self, tree: &Tree, dpi: i32, is_dark: bool);

    /// Waits for what the user does next, or for `time` to pass.
    fn wait(&mut self, time: Option<Duration>) -> Option<Input>;

    /// Sets a picture, as a PNG.
    fn set_image(&mut self, number: u32, png: &[u8]);
}

/// Measures with the fonts of Windows.
#[derive(Clone, Copy, Debug)]
pub struct WindowsMetrics;

fn font(font: &Font) -> fonts::Font<'_> {
    fonts::Font {
        name: &font.name,
        height: font.height,
        is_bold: font.weight == Weight::Bold,
        is_italic: font.is_italic,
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
    /// What the user did while the program was busy.
    waiting: VecDeque<Input>,
    /// Whether the user pressed Cancel while the program was busy.
    cancels: bool,
    is_dark: bool,
    is_changed: bool,
    last_shown: Option<Instant>,
    /// The page whose first control got the keyboard.
    focused_page: Option<PageId>,
    /// What is in the labels whose place depends on their text.
    placed: Placed,
}

#[derive(Default, PartialEq)]
struct Placed {
    ready: String,
    finished: String,
    preparing: Option<(String, String, bool)>,
}

/// The windows, for all parts of the program that need them.
#[derive(Clone)]
pub struct SharedForms(Rc<RefCell<Forms>>);

impl std::fmt::Debug for SharedForms {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SharedForms")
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
            waiting: VecDeque::new(),
            cancels: false,
            is_dark: false,
            is_changed: false,
            last_shown: None,
            focused_page: None,
            placed: Placed::default(),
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

    /// Shows the changes now.
    pub fn show(&self) {
        self.change().show();
    }

    /// Asks a question in a box of Windows, and waits for the answer. The second value tells whether the check box is
    /// checked.
    pub fn ask(&self, question: &Question<'_>) -> (Answer, bool) {
        ask_with_box(question, dialogs::front_window())
    }

    /// Lets windows do their work.
    pub fn process(&self) {
        messages::process_messages();
        self.change().process();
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

    /// Waits until the user does something with the wizard. Without a window to do that in, the user cancels.
    pub fn wait_event(&self) -> Event {
        loop {
            let mut forms = self.change();
            let Some(input) = forms.wait(None) else {
                return Event::Cancel;
            };
            if let Some(event) = forms.event(&input) {
                return event;
            }
        }
    }
}

impl Forms {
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
    }

    /// Waits for what the user does next. Controls have done their own part of it already. Returns nothing when there is
    /// no window to do something in, or when the time is over.
    pub fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        if self.is_changed {
            self.show();
        }
        if !self
            .tree
            .forms()
            .iter()
            .any(|form| self.tree[*form].is_visible)
        {
            return None;
        }
        loop {
            let input = match self.waiting.pop_front() {
                Some(input) => input,
                None => self.screen.as_mut()?.wait(time)?,
            };
            if self.is_open(&input) && self.tree.apply(&input) {
                return Some(input);
            }
        }
    }

    /// Whether the window of an input is the one in front. The others wait for it.
    fn is_open(&self, input: &Input) -> bool {
        let shown = |id: &&Id| self.tree[**id].is_visible;
        let front = self.tree.forms().iter().rev().find(shown);
        front.is_some() && self.tree.form_of(input.control()).as_ref() == front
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

    /// The event that a control of the wizard stands for, as it is now.
    pub fn event(&self, input: &Input) -> Option<Event> {
        let form = self.wizard.as_ref()?;
        let id = input.control();
        let tree = &self.tree;
        let text = || tree[id].text.clone();
        let is_checked = || matches!(tree[id].data, Data::Check(Some(true)));
        Some(match input {
            Input::Close(_) if id == form.form => Event::Cancel,
            Input::Click(_) if id == form.next_button => Event::Next,
            Input::Click(_) if id == form.back_button => Event::Back,
            Input::Click(_) if id == form.cancel_button => Event::Cancel,
            Input::Click(_) if id == form.dir_browse_button => Event::BrowseDir,
            Input::Click(_) if id == form.group_browse_button => Event::BrowseGroup,
            Input::Click(_) if id == form.license_accepted_radio => {
                Event::LicenseAccepted(is_checked())
            }
            Input::Click(_) if id == form.license_not_accepted_radio => {
                Event::LicenseAccepted(!is_checked())
            }
            Input::Click(_) if id == form.no_icons_check => Event::NoIcons(is_checked()),
            Input::Click(_) if id == form.preparing_yes_radio => Event::Preparing(is_checked()),
            Input::Click(_) if id == form.preparing_no_radio => Event::Preparing(!is_checked()),
            Input::Click(_) if id == form.yes_radio => Event::Restart(is_checked()),
            Input::Click(_) if id == form.no_radio => Event::Restart(!is_checked()),
            Input::Change(..) if id == form.password_edit => Event::Password(text()),
            Input::Change(..) if id == form.user_info_name_edit => Event::UserName(text()),
            Input::Change(..) if id == form.user_info_org_edit => Event::UserOrganization(text()),
            Input::Change(..) if id == form.user_info_serial_edit => Event::UserSerial(text()),
            Input::Change(..) if id == form.dir_edit => Event::Dir(text()),
            Input::Change(..) if id == form.group_edit => Event::Group(text()),
            Input::Select(_, index) if id == form.types_combo => Event::Type(*index),
            Input::Toggle(_, index) if id == form.components_list => Event::Component(*index),
            Input::Toggle(_, index) if id == form.tasks_list => Event::Task(*index),
            Input::Toggle(_, index) if id == form.run_list => Event::Run(*index),
            _ => return None,
        })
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
pub fn page_control(form: &WizardForm, page: PageId) -> Option<Id> {
    Some(match page {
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
        _ => return None,
    })
}

impl App {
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
        let mut forms = self.ui.change();
        forms.style = style;
        forms.is_dark = match header.wizard_dark_style {
            DarkStyle::Light => false,
            DarkStyle::Dark => true,
            DarkStyle::Dynamic => setup_win::system::is_dark(),
        };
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

    /// Shows the window of the uninstaller, or hides it.
    pub(crate) fn show_uninstall_form(&mut self, is_visible: bool) {
        let mut forms = self.ui.change();
        if let Some(form) = forms.uninstaller.as_ref().map(|form| form.form) {
            forms.tree[form].is_visible = is_visible;
            forms.show();
        }
    }
}

impl Cx<'_> {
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
        let back_color = color(
            header.wizard_back_color,
            header.wizard_back_color_dynamic_dark,
        );
        forms.tree[form.form].color = Some(back_color);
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
            let width = forms.tree[control].bounds.width.unsigned_abs();
            // The compiler checked the images, so only a damaged one is left out.
            let image = picture::choose(images, width);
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
        forms.wizard = Some(form);
    }

    /// Lets the controls of the wizard show its state.
    pub(crate) fn sync_wizard_form(&mut self) {
        let space = self.space_message(
            "ComponentsDiskSpaceMBLabel",
            "ComponentsDiskSpaceGBLabel",
            self.sizes.selected,
        );
        let app = &mut *self.app;
        let mut forms = app.ui.change();
        let forms = &mut *forms;
        let Some(form) = forms.wizard.clone() else {
            return;
        };
        let (tree, wizard, metrics) = (&mut forms.tree, &app.wizard, &WindowsMetrics);
        tree[form.form].is_visible = wizard.is_visible;
        for (control, button) in [
            (form.back_button, &wizard.back_button),
            (form.next_button, &wizard.next_button),
            (form.cancel_button, &wizard.cancel_button),
        ] {
            tree[control].text.clone_from(&button.caption);
            tree[control].is_visible = button.is_visible;
            tree[control].is_enabled = button.is_enabled;
        }
        let can_close = wizard.cancel_button.is_visible && wizard.cancel_button.is_enabled;
        if let Data::Form { can_close: own, .. } = &mut tree[form.form].data {
            *own = can_close;
        }

        let mut check = |yes, no, is_first: bool| {
            tree[yes].data = Data::Check(Some(is_first));
            tree[no].data = Data::Check(Some(!is_first));
        };
        check(
            form.license_accepted_radio,
            form.license_not_accepted_radio,
            wizard.is_license_accepted,
        );
        check(
            form.preparing_yes_radio,
            form.preparing_no_radio,
            wizard.preparing.accepts,
        );
        check(form.yes_radio, form.no_radio, wizard.restarts);
        for (edit, text) in [
            (form.password_edit, &wizard.password),
            (form.user_info_name_edit, &wizard.user_name),
            (form.user_info_org_edit, &wizard.user_organization),
            (form.user_info_serial_edit, &wizard.user_serial),
            (form.dir_edit, &wizard.dir),
            (form.group_edit, &wizard.group),
        ] {
            tree.set_edit(edit, text);
        }
        tree[form.no_icons_check].data = Data::Check(Some(wizard.no_icons));
        tree[form.group_edit].is_enabled = !wizard.no_icons;
        tree[form.group_browse_button].is_enabled = !wizard.no_icons;

        if let Data::List(list) = &mut tree[form.types_combo].data {
            list.items.clone_from(&wizard.types);
            list.index = wizard.type_index;
        }
        for (control, items) in [
            (form.components_list, &wizard.components),
            (form.tasks_list, &wizard.tasks),
            (form.run_list, &wizard.run_list),
        ] {
            if let Data::CheckList { list, .. } = &mut tree[control].data {
                list.clone_from(items);
            }
        }
        tree[form.components_list].is_visible = wizard.shows_components;
        tree[form.components_disk_space_label].is_visible = wizard.shows_components;
        tree[form.components_disk_space_label].text = space;

        let placed = &mut forms.placed;
        if placed.ready != wizard.ready_label {
            placed.ready.clone_from(&wizard.ready_label);
            form.set_ready_label(tree, metrics, &wizard.ready_label);
        }
        if tree[form.ready_memo].text != wizard.ready_memo {
            tree[form.ready_memo].text.clone_from(&wizard.ready_memo);
        }
        if placed.finished != wizard.finished_label {
            placed.finished.clone_from(&wizard.finished_label);
            form.set_finished_label(tree, metrics, &wizard.finished_label);
        }
        tree[form.run_list].is_visible =
            !wizard.asks_for_restart && !wizard.run_list.items.is_empty();
        tree[form.yes_radio].is_visible = wizard.asks_for_restart;
        tree[form.no_radio].is_visible = wizard.asks_for_restart;

        let preparing = &wizard.preparing;
        let wanted = (
            preparing.label.clone(),
            preparing.programs.clone(),
            preparing.needs_restart,
        );
        if placed.preparing.as_ref() != Some(&wanted) {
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
            placed.preparing = Some(wanted);
        }

        let Some(page) = wizard.pages.iter().find(|page| page.id == wizard.current) else {
            return;
        };
        let Some(control) = page_control(&form, page.id) else {
            return;
        };
        tree[form.page_name_label].text.clone_from(&page.caption);
        tree[form.page_description_label]
            .text
            .clone_from(&page.description);
        form.show_page(tree, control);
        let is_outer = matches!(page.id, PageId::WELCOME | PageId::FINISHED);
        tree[form.beveled_label].is_visible =
            !is_outer && !tree[form.beveled_label].text.is_empty();
        if wizard.is_visible && forms.focused_page != Some(page.id) {
            forms.focused_page = Some(page.id);
            let failed = !preparing.failure.is_empty() && !preparing.needs_restart;
            if let Some(first) = form.first_control(tree, control, failed) {
                tree.focus(first);
            }
        }
    }
}
