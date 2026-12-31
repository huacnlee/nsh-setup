// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The window of an installer.

use crate::{
    Texts,
    control::{Align, Alignment, Control, Data, Kind, ListBox, Rect, Weight},
    images,
    layouts::WIZARD,
    metrics::Metrics,
    tree::{Id, Style, Tree, mul_div},
};

named_controls! {
    /// The window of an installer.
    WizardForm {
        bevel: "Bevel",
        cancel_button: "CancelButton",
        next_button: "NextButton",
        back_button: "BackButton",
        outer_notebook: "OuterNotebook",
        welcome_page: "WelcomePage",
        wizard_bitmap_image: "WizardBitmapImage",
        welcome_label2: "WelcomeLabel2",
        welcome_label1: "WelcomeLabel1",
        inner_page: "InnerPage",
        bevel1: "Bevel1",
        inner_notebook: "InnerNotebook",
        license_page: "LicensePage",
        license_not_accepted_radio: "LicenseNotAcceptedRadio",
        license_accepted_radio: "LicenseAcceptedRadio",
        license_memo: "LicenseMemo",
        license_label1: "LicenseLabel1",
        password_page: "PasswordPage",
        password_edit: "PasswordEdit",
        password_edit_label: "PasswordEditLabel",
        password_label: "PasswordLabel",
        info_before_page: "InfoBeforePage",
        info_before_memo: "InfoBeforeMemo",
        info_before_click_label: "InfoBeforeClickLabel",
        user_info_page: "UserInfoPage",
        user_info_serial_edit: "UserInfoSerialEdit",
        user_info_serial_label: "UserInfoSerialLabel",
        user_info_org_edit: "UserInfoOrgEdit",
        user_info_org_label: "UserInfoOrgLabel",
        user_info_name_edit: "UserInfoNameEdit",
        user_info_name_label: "UserInfoNameLabel",
        select_dir_page: "SelectDirPage",
        select_dir_bitmap_image: "SelectDirBitmapImage",
        disk_space_label: "DiskSpaceLabel",
        dir_browse_button: "DirBrowseButton",
        dir_edit: "DirEdit",
        select_dir_browse_label: "SelectDirBrowseLabel",
        select_dir_label: "SelectDirLabel",
        select_components_page: "SelectComponentsPage",
        components_disk_space_label: "ComponentsDiskSpaceLabel",
        components_list: "ComponentsList",
        types_combo: "TypesCombo",
        select_components_label: "SelectComponentsLabel",
        select_program_group_page: "SelectProgramGroupPage",
        select_group_bitmap_image: "SelectGroupBitmapImage",
        no_icons_check: "NoIconsCheck",
        group_browse_button: "GroupBrowseButton",
        group_edit: "GroupEdit",
        select_start_menu_folder_browse_label: "SelectStartMenuFolderBrowseLabel",
        select_start_menu_folder_label: "SelectStartMenuFolderLabel",
        select_tasks_page: "SelectTasksPage",
        tasks_list: "TasksList",
        select_tasks_label: "SelectTasksLabel",
        ready_page: "ReadyPage",
        ready_memo: "ReadyMemo",
        ready_label: "ReadyLabel",
        preparing_page: "PreparingPage",
        preparing_error_bitmap_image: "PreparingErrorBitmapImage",
        preparing_label: "PreparingLabel",
        preparing_yes_radio: "PreparingYesRadio",
        preparing_no_radio: "PreparingNoRadio",
        preparing_memo: "PreparingMemo",
        installing_page: "InstallingPage",
        filename_label: "FilenameLabel",
        status_label: "StatusLabel",
        progress_gauge: "ProgressGauge",
        info_after_page: "InfoAfterPage",
        info_after_memo: "InfoAfterMemo",
        info_after_click_label: "InfoAfterClickLabel",
        main_panel: "MainPanel",
        wizard_small_bitmap_image: "WizardSmallBitmapImage",
        page_description_label: "PageDescriptionLabel",
        page_name_label: "PageNameLabel",
        finished_page: "FinishedPage",
        wizard_bitmap_image2: "WizardBitmapImage2",
        run_list: "RunList",
        no_radio: "NoRadio",
        yes_radio: "YesRadio",
        finished_label: "FinishedLabel",
        finished_heading_label: "FinishedHeadingLabel",
        beveled_label: "BeveledLabel",
    }
}

/// What the window needs to know at first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// The title.
    pub caption: String,
    /// The text about the space that the app needs.
    pub disk_space: String,
    /// Whether there is a box for a serial number.
    pub needs_serial: bool,
    /// Whether there is only one setup type, which the user makes up.
    pub has_only_custom_type: bool,
    /// The descriptions of the setup types.
    pub types: Vec<String>,
    /// Whether the user can choose to have no icons.
    pub allows_no_icons: bool,
    /// Whether the lines of the tree of tasks are drawn.
    pub shows_tasks_lines: bool,
    /// `LicenseFile`, `InfoBeforeFile` and `InfoAfterFile`
    pub documents: [Vec<u8>; 3],
    /// Whether the large image is a square. It stands above the heading then, and not beside the text.
    pub has_square_image: bool,
    /// The size of the first of the small images, and how many there are.
    pub small_image: Option<(i32, i32, usize)>,
    /// `WizardImageBackColor` and `WizardSmallImageBackColor`
    pub image_colors: (Option<i32>, Option<i32>),
    /// `WizardImageOpacity`
    pub image_opacity: u8,
    /// `WizardImageStretch`
    pub stretches_images: bool,
}

impl WizardForm {
    /// Creates the window. It is not visible yet.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        contents: &Contents,
    ) -> Self {
        let (form, scale) = tree.build(&WIZARD, "TWizardForm", style, metrics, (false, false));
        let this = Self::named(tree, form, scale);
        if let Data::Form {
            can_minimize,
            is_dialog,
            ..
        } = &mut tree[form].data
        {
            *can_minimize = true;
            *is_dialog = false;
        }
        contents.caption.clone_into(&mut tree[form].text);
        // Texts that nobody has set yet.
        let mut rest = tree[form].children.clone();
        while let Some(id) = rest.pop() {
            rest.extend_from_slice(&tree[id].children);
            let has_text = matches!(
                tree[id].kind,
                Kind::StaticText | Kind::Button | Kind::CheckBox | Kind::RadioButton
            );
            if has_text {
                "*".clone_into(&mut tree[id].text);
            }
        }
        for label in [this.status_label, this.filename_label] {
            tree[label].text.clear();
        }
        this.set_notebook(tree, this.outer_notebook, this.inner_page);
        this.set_notebook(tree, this.inner_notebook, this.license_page);

        let mut welcome_font = Style::make_font(metrics, &style.welcome_font, 14);
        welcome_font.weight = Weight::Bold;
        tree[this.welcome_label1].font = Some(welcome_font.clone());
        tree[this.finished_heading_label].font = Some(welcome_font);
        tree.set_title(this.page_name_label, metrics);

        this.place_buttons(tree, metrics, texts);
        if style.is_modern || style.hides_bevels {
            tree[this.bevel1].is_visible = false;
        }
        if style.hides_bevels {
            tree[this.bevel].is_visible = false;
        }
        match contents.has_square_image {
            true => this.center_outer_pages(tree),
            false => this.anchor_outer_pages(tree),
        }
        this.place_small_image(tree, contents);
        let grown = tree.adjust_label_height(this.page_name_label, metrics);
        tree.move_down(this.page_description_label, grown);
        this.set_images(tree, contents);
        this.fill_pages(tree, metrics, texts, contents);

        let beveled = texts.text("BeveledLabel");
        let beveled = match beveled.is_empty() {
            true => String::new(),
            false => format!(" {beveled} "),
        };
        tree.set_label(this.beveled_label, &beveled, metrics);
        let mut bounds = tree[this.beveled_label].bounds;
        bounds.top = tree[this.bevel].bounds.top - (bounds.height - 1) / 2;
        tree.set_bounds(this.beveled_label, bounds);
        this
    }

    fn set_notebook(&self, tree: &mut Tree, notebook: Id, page: Id) {
        tree[notebook].data = Data::Notebook(Some(page));
    }

    /// Shows a page: one of the outer notebook, or one of the inner one.
    pub fn show_page(&self, tree: &mut Tree, page: Id) {
        if tree[page].parent == Some(self.inner_notebook) {
            self.set_notebook(tree, self.inner_notebook, page);
            self.set_notebook(tree, self.outer_notebook, self.inner_page);
        } else {
            self.set_notebook(tree, self.outer_notebook, page);
        }
    }

    /// Adds an empty page for a script.
    pub fn add_page(&self, tree: &mut Tree) -> Id {
        let page = tree.add(Control::new(Kind::Page, "TNewNotebookPage", ""));
        tree.set_parent(page, Some(self.inner_notebook));
        page
    }

    fn place_buttons(&self, tree: &mut Tree, metrics: &dyn Metrics, texts: &dyn Texts) {
        let font = tree.font(self.form);
        let captions = [
            "ButtonBack",
            "ButtonCancel",
            "ButtonFinish",
            "ButtonInstall",
            "ButtonNext",
        ]
        .map(|name| texts.text(name));
        let captions: Vec<&str> = captions.iter().map(String::as_str).collect();
        let width = Tree::button_width(&font, self.scale, &captions, metrics);
        let (margin, gap) = (self.scale.x(24), self.scale.x(8));
        let mut left = tree[self.form].bounds.width - margin - width;
        for button in [self.cancel_button, self.next_button, self.back_button] {
            let bounds = tree[button].bounds;
            tree.set_bounds(button, Rect::new(left, bounds.top, width, bounds.height));
            left -= gap + width;
        }
    }

    /// Lets the button before take the place of Cancel while that is hidden, unless a script moved it.
    pub fn close_gap(&self, tree: &mut Tree) {
        let (next, cancel) = (
            tree[self.next_button].bounds,
            tree[self.cancel_button].bounds,
        );
        let step = cancel.width + self.scale.x(8);
        let moved = match tree[self.cancel_button].is_visible {
            false if next.left + step == cancel.left => step,
            true if next.left == cancel.left => -step,
            _ => return,
        };
        for button in [self.next_button, self.back_button] {
            let mut bounds = tree[button].bounds;
            bounds.left += moved;
            tree.set_bounds(button, bounds);
        }
    }

    /// Restores the shape of the large image, and moves what is beside it.
    pub fn anchor_outer_pages(&self, tree: &mut Tree) {
        for (page, image) in [
            (self.welcome_page, self.wizard_bitmap_image),
            (self.finished_page, self.wizard_bitmap_image2),
        ] {
            if !tree[image].is_visible || tree[image].align != Align::None {
                continue;
            }
            let page_width = tree[page].bounds.width;
            let mut bounds = tree[image].bounds;
            bounds.width = mul_div(bounds.height, 164, 314);
            tree.set_bounds(image, bounds);
            let left = bounds.width + self.scale.x(28);
            for child in tree[page].children.clone() {
                if child != image {
                    let mut bounds = tree[child].bounds;
                    bounds.left = left;
                    bounds.width = page_width - self.scale.x(24) - left;
                    tree.set_bounds(child, bounds);
                }
            }
        }
    }

    /// Puts the image, the heading and the text of the first and the last page below each other, in the middle.
    fn center_outer_pages(&self, tree: &mut Tree) {
        for (page, image, heading, label) in [
            (
                self.welcome_page,
                self.wizard_bitmap_image,
                self.welcome_label1,
                self.welcome_label2,
            ),
            (
                self.finished_page,
                self.wizard_bitmap_image2,
                self.finished_heading_label,
                self.finished_label,
            ),
        ] {
            let page = tree[page].bounds;
            let center = |width: i32| (page.width - width) / 2;
            let side = self.scale.y(64);
            let top = page.height / 8;
            tree[image].align = Align::None;
            tree.set_bounds(image, Rect::new(center(side), top, side, side));
            let width = page.width - 2 * self.scale.x(48);
            for (text, gap) in [(heading, 16), (label, 40)] {
                let height = tree[text].bounds.height;
                let top = top + side + self.scale.y(gap);
                tree.set_bounds(text, Rect::new(center(width), top, width, height));
                tree[text].look.alignment = Alignment::Center;
            }
        }
        let page = tree[self.finished_page].bounds;
        let width = self.scale.x(320);
        for control in [self.run_list, self.yes_radio, self.no_radio] {
            let mut bounds = tree[control].bounds;
            (bounds.left, bounds.width) = ((page.width - width) / 2, width);
            tree.set_bounds(control, bounds);
        }
        tree[self.run_list].look.alignment = Alignment::Center;
    }

    fn place_small_image(&self, tree: &mut Tree, contents: &Contents) {
        let image = self.wizard_small_bitmap_image;
        let mut bounds = tree[image].bounds;
        let old_left = bounds.left;
        bounds.width = bounds.height;
        bounds.left = tree[self.main_panel].bounds.width - self.scale.x(24) - bounds.width;
        let moved = old_left - bounds.left;
        for label in [self.page_name_label, self.page_description_label] {
            let mut bounds = tree[label].bounds;
            bounds.width -= moved;
            tree.set_bounds(label, bounds);
        }
        if let Some((width, height, count)) = contents.small_image {
            // A smaller image than usual keeps its size.
            let (width, height) = match count > 1 || width > 58 || height > 58 {
                true => (58, 58),
                false => (width, height),
            };
            let spare_height = bounds.height - mul_div(height, bounds.height, 58);
            let spare_width = bounds.width - mul_div(width, bounds.width, 58);
            if spare_height > 0 {
                bounds.height -= spare_height;
                bounds.top += spare_height / 2;
            }
            if spare_width > 0 {
                bounds.width -= spare_width;
                bounds.left += spare_width / 2;
            }
        }
        tree.set_bounds(image, bounds);
    }

    fn set_images(&self, tree: &mut Tree, contents: &Contents) {
        let (large, small) = contents.image_colors;
        for (control, number, color) in [
            (self.wizard_bitmap_image, images::WIZARD, large),
            (self.wizard_bitmap_image2, images::WIZARD, large),
            (self.wizard_small_bitmap_image, images::WIZARD_SMALL, small),
        ] {
            if let Data::Image(image) = &mut tree[control].data {
                image.image = Some(number);
                image.back_color = color;
                image.stretches = contents.stretches_images;
                image.is_centered = number == images::WIZARD;
                image.opacity = contents.image_opacity;
            }
        }
        // The sizes that icons have, of which the largest that fits is taken.
        const FOLDER_SIZES: [i32; 3] = [64, 48, 32];
        const ERROR_SIZES: [i32; 3] = [32, 24, 16];
        for (control, number, sizes) in [
            (self.select_dir_bitmap_image, images::FOLDER, FOLDER_SIZES),
            (self.select_group_bitmap_image, images::GROUP, FOLDER_SIZES),
            (
                self.preparing_error_bitmap_image,
                images::ERROR,
                ERROR_SIZES,
            ),
        ] {
            let mut bounds = tree[control].bounds;
            let room = bounds.width.min(bounds.height);
            let size = sizes.into_iter().find(|size| *size <= room);
            (bounds.width, bounds.height) = (size.unwrap_or(room), size.unwrap_or(room));
            tree.set_bounds(control, bounds);
            if let Data::Image(image) = &mut tree[control].data {
                image.image = Some(number);
                image.stretches = true;
            }
        }
    }

    fn fill_pages(
        &self,
        tree: &mut Tree,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        contents: &Contents,
    ) {
        let text = |name: &str| texts.text(name);
        let expanded = |name: &str| texts.expanded(name);

        tree[self.welcome_label1].text = expanded("WelcomeLabel1") + "\r\n";
        tree.adjust_label_height(self.welcome_label1, metrics);
        let below = tree[self.welcome_label1].bounds.bottom();
        let top = tree[self.welcome_label2].bounds.top;
        tree.lower_top(self.welcome_label2, below - top);
        tree[self.welcome_label2].text =
            format!("{}\r\n\r\n{}", expanded("WelcomeLabel2"), text("ClickNext"));

        tree[self.license_label1].text = expanded("LicenseLabel3");
        tree[self.license_accepted_radio].text = text("LicenseAccepted");
        tree[self.license_not_accepted_radio].text = text("LicenseNotAccepted");
        tree[self.info_before_click_label].text = text("InfoBeforeClickLabel");
        tree[self.info_after_click_label].text = text("InfoAfterClickLabel");
        let [license, before, after] = &contents.documents;
        for (label, memo, document) in [
            (self.license_label1, self.license_memo, license),
            (self.info_before_click_label, self.info_before_memo, before),
            (self.info_after_click_label, self.info_after_memo, after),
        ] {
            let grown = tree.adjust_label_height(label, metrics);
            tree.lower_top(memo, grown);
            if let Data::Edit {
                rtf,
                has_vertical_scroll_bar,
                ..
            } = &mut tree[memo].data
            {
                *rtf = Some(document.clone());
                *has_vertical_scroll_bar = true;
            }
        }
        for memo in [self.ready_memo, self.preparing_memo] {
            if let Data::Edit {
                wraps,
                has_horizontal_scroll_bar,
                has_vertical_scroll_bar,
                ..
            } = &mut tree[memo].data
            {
                *wraps = false;
                *has_horizontal_scroll_bar = true;
                *has_vertical_scroll_bar = true;
            }
        }
        for (label, edit) in [
            (self.password_edit_label, self.password_edit),
            (self.user_info_name_label, self.user_info_name_edit),
            (self.user_info_org_label, self.user_info_org_edit),
            (self.user_info_serial_label, self.user_info_serial_edit),
        ] {
            if let Data::Text { focus_control, .. } = &mut tree[label].data {
                *focus_control = Some(edit);
            }
        }

        tree[self.password_label].text = text("PasswordLabel3");
        tree[self.password_edit_label].text = text("PasswordEditLabel");
        self.stack(
            tree,
            metrics,
            0,
            &[
                (self.password_label, None),
                (self.password_edit_label, Some(self.password_edit)),
            ],
        );

        tree[self.user_info_name_label].text = text("UserInfoName");
        tree[self.user_info_org_label].text = text("UserInfoOrg");
        let mut fields = vec![
            (self.user_info_name_label, Some(self.user_info_name_edit)),
            (self.user_info_org_label, Some(self.user_info_org_edit)),
        ];
        if contents.needs_serial {
            tree[self.user_info_serial_label].text = text("UserInfoSerial");
            fields.push((
                self.user_info_serial_label,
                Some(self.user_info_serial_edit),
            ));
        } else {
            tree[self.user_info_serial_label].is_visible = false;
            tree[self.user_info_serial_edit].is_visible = false;
        }
        self.stack(tree, metrics, 0, &fields);
        for edit in [
            self.user_info_name_edit,
            self.user_info_org_edit,
            self.user_info_serial_edit,
        ] {
            if let Data::Edit { max_length, .. } = &mut tree[edit].data {
                *max_length = 255;
            }
        }

        let browse = text("ButtonWizardBrowse");
        self.fill_folder_page(
            tree,
            metrics,
            [
                self.select_dir_label,
                self.select_dir_browse_label,
                self.dir_edit,
                self.dir_browse_button,
            ],
            [
                expanded("SelectDirLabel3"),
                expanded("SelectDirBrowseLabel"),
                browse.clone(),
            ],
        );
        self.fill_folder_page(
            tree,
            metrics,
            [
                self.select_start_menu_folder_label,
                self.select_start_menu_folder_browse_label,
                self.group_edit,
                self.group_browse_button,
            ],
            [
                expanded("SelectStartMenuFolderLabel3"),
                expanded("SelectStartMenuFolderBrowseLabel"),
                browse,
            ],
        );
        contents
            .disk_space
            .clone_into(&mut tree[self.disk_space_label].text);
        let grown = tree.adjust_label_height(self.disk_space_label, metrics);
        tree.move_down(self.disk_space_label, -grown);
        tree[self.no_icons_check].text = text("NoProgramGroupCheck2");
        tree[self.no_icons_check].is_visible = contents.allows_no_icons;

        tree[self.select_components_label].text = expanded("SelectComponentsLabel2");
        let grown = tree.adjust_label_height(self.select_components_label, metrics);
        tree.move_down(self.types_combo, grown);
        tree.lower_top(self.components_list, grown);
        if contents.has_only_custom_type {
            tree[self.types_combo].is_visible = false;
            let up = tree[self.types_combo].bounds.top - tree[self.components_list].bounds.top;
            tree.lower_top(self.components_list, up);
        }
        tree[self.types_combo].data = Data::List(ListBox {
            items: contents.types.clone(),
            ..ListBox::default()
        });

        tree[self.select_tasks_label].text = expanded("SelectTasksLabel2");
        let grown = tree.adjust_label_height(self.select_tasks_label, metrics);
        tree.lower_top(self.tasks_list, grown);
        for (list, lines) in [
            (self.tasks_list, contents.shows_tasks_lines),
            (self.run_list, true),
        ] {
            if let Data::CheckList {
                shows_lines,
                has_border,
                min_item_height,
                wants_tabs,
                ..
            } = &mut tree[list].data
            {
                *wants_tabs = true;
                *shows_lines = lines;
                *has_border = false;
                *min_item_height = self.scale.y(26);
            }
        }

        if let Data::CheckList {
            min_item_height, ..
        } = &mut tree[self.components_list].data
        {
            *min_item_height = self.scale.y(26);
        }

        tree[self.finished_heading_label].text = expanded("FinishedHeadingLabel") + "\r\n";
        tree.adjust_label_height(self.finished_heading_label, metrics);
        let below = tree[self.finished_heading_label].bounds.bottom();
        let top = tree[self.finished_label].bounds.top;
        tree.move_down(self.finished_label, below - top);
        tree[self.yes_radio].text = text("YesRadio");
        tree[self.no_radio].text = text("NoRadio");
    }

    /// Makes labels as high as their texts, and moves what is below them down.
    fn stack(
        &self,
        tree: &mut Tree,
        metrics: &dyn Metrics,
        mut down: i32,
        rows: &[(Id, Option<Id>)],
    ) {
        for (label, edit) in rows {
            tree.move_down(*label, down);
            down += tree.adjust_label_height(*label, metrics);
            if let Some(edit) = edit {
                tree.move_down(*edit, down);
            }
        }
    }

    fn fill_folder_page(
        &self,
        tree: &mut Tree,
        metrics: &dyn Metrics,
        [label, browse_label, edit, button]: [Id; 4],
        [text, browse_text, button_text]: [String; 3],
    ) {
        let scale = self.scale;
        tree[label].text = text;
        let mut down = tree.adjust_label_height(label, metrics);
        tree[browse_label].text = browse_text;
        tree.move_down(browse_label, down);
        down += tree.adjust_label_height(browse_label, metrics);
        tree.move_down(edit, down);
        let font = tree.font(self.form);
        let width = Tree::button_width(&font, scale, &[&button_text], metrics);
        tree[button].text = button_text;
        let bounds = tree[button].bounds;
        let left = tree[self.inner_notebook].bounds.width - width;
        tree.set_bounds(
            button,
            Rect::new(left, bounds.top + down, width, bounds.height),
        );
        let mut bounds = tree[edit].bounds;
        bounds.width = left - scale.x(8) - bounds.left;
        tree.set_bounds(edit, bounds);
    }

    /// Sets the text below the components, and makes room for it.
    pub fn set_components_space(&self, tree: &mut Tree, metrics: &dyn Metrics, text: &str) {
        let label = self.components_disk_space_label;
        text.clone_into(&mut tree[label].text);
        let grown = tree.adjust_label_height(label, metrics);
        tree.move_down(label, -grown);
        let mut bounds = tree[self.components_list].bounds;
        bounds.height -= grown;
        tree.set_bounds(self.components_list, bounds);
    }

    /// Sets the text above the list on the page before the installation.
    pub fn set_ready_label(&self, tree: &mut Tree, metrics: &dyn Metrics, text: &str) {
        text.clone_into(&mut tree[self.ready_label].text);
        let grown = tree.adjust_label_height(self.ready_label, metrics);
        tree.lower_top(self.ready_memo, grown);
    }

    /// Sets the text of the last page, and moves what is below it.
    pub fn set_finished_label(&self, tree: &mut Tree, metrics: &dyn Metrics, text: &str) {
        tree[self.finished_label].text = format!("{text}\r\n");
        tree.adjust_label_height(self.finished_label, metrics);
        let below = tree[self.finished_label].bounds.bottom();
        let yes = tree[self.yes_radio].bounds.top;
        tree.lower_top(self.run_list, below - yes);
        tree.move_down(self.yes_radio, below - yes);
        let no = tree[self.no_radio].bounds.top;
        tree.move_down(self.no_radio, below + self.scale.y(26) - no);
    }

    /// Hides everything on the page that prepares the installation.
    pub fn clear_preparing(&self, tree: &mut Tree) {
        for control in [
            self.preparing_error_bitmap_image,
            self.preparing_label,
            self.preparing_yes_radio,
            self.preparing_no_radio,
            self.preparing_memo,
        ] {
            tree[control].is_visible = false;
        }
    }

    fn show_radios(&self, tree: &mut Tree, yes: (i32, String), no: (i32, String)) {
        for (radio, (top, text)) in [
            (self.preparing_yes_radio, yes),
            (self.preparing_no_radio, no),
        ] {
            let down = top - tree[radio].bounds.top;
            tree.move_down(radio, down);
            tree[radio].text = text;
            tree[radio].is_visible = true;
        }
    }

    fn show_preparing_label(&self, tree: &mut Tree, metrics: &dyn Metrics, text: &str) -> i32 {
        text.clone_into(&mut tree[self.preparing_label].text);
        tree.adjust_label_height(self.preparing_label, metrics);
        tree[self.preparing_error_bitmap_image].is_visible = true;
        tree[self.preparing_label].is_visible = true;
        tree[self.preparing_label].bounds.bottom()
    }

    /// Says why the installation cannot start.
    pub fn show_failure(
        &self,
        tree: &mut Tree,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (text, needs_restart): (&str, bool),
    ) {
        let below = self.show_preparing_label(tree, metrics, text);
        if needs_restart {
            self.show_radios(
                tree,
                (below, texts.text("YesRadio")),
                (below + self.scale.y(26), texts.text("NoRadio")),
            );
        }
    }

    /// Lists the programs that use files of the app.
    pub fn show_applications(
        &self,
        tree: &mut Tree,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (text, programs): (&str, &str),
    ) {
        let scale = self.scale;
        let below = self.show_preparing_label(tree, metrics, text);
        let page = tree[self.preparing_page].bounds;
        let no = page.height - scale.y(15) - tree[self.preparing_no_radio].bounds.height;
        let yes = no - scale.y(26);
        let top = below + scale.y(12);
        let bounds = tree[self.preparing_memo].bounds;
        tree.set_bounds(
            self.preparing_memo,
            Rect::new(bounds.left, top, bounds.width, yes - scale.y(12) - top),
        );
        programs.clone_into(&mut tree[self.preparing_memo].text);
        tree[self.preparing_memo].is_visible = true;
        self.show_radios(
            tree,
            (yes, texts.text("CloseApplications")),
            (no, texts.text("DontCloseApplications")),
        );
    }

    /// The control that gets the keyboard when a page opens, or nothing.
    pub fn first_control(&self, tree: &Tree, page: Id, preparing_failed: bool) -> Option<Id> {
        let can_focus = |id| tree.can_focus(id);
        let first = if page == self.ready_page {
            Some(self.next_button)
        } else if page == self.preparing_page && preparing_failed {
            Some(self.cancel_button)
        } else if page == self.preparing_page && can_focus(self.preparing_yes_radio) {
            Some(self.preparing_yes_radio)
        } else {
            tree.tab_stops(self.form).first().copied()
        };
        match first {
            Some(first) if first == self.back_button && can_focus(self.next_button) => {
                Some(self.next_button)
            }
            first => first.filter(|first| can_focus(*first)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::Approximate;

    struct Names;

    impl Texts for Names {
        fn text(&self, name: &str) -> String {
            name.to_owned()
        }

        fn expanded(&self, name: &str) -> String {
            name.to_owned()
        }
    }

    fn wizard(style: &Style) -> (Tree, WizardForm) {
        let mut tree = Tree::default();
        let contents = Contents::default();
        let form = WizardForm::new(&mut tree, style, &Approximate, &Names, &contents);
        (tree, form)
    }

    #[test]
    fn the_window_has_the_size_that_the_style_asks_for() {
        let (tree, form) = wizard(&Style::default());
        assert_eq!(tree[form.form].bounds, Rect::new(0, 0, 596, 432));
        // The buttons stay in the corner, with the same room between them.
        let (cancel, next, back) = (
            tree[form.cancel_button].bounds,
            tree[form.next_button].bounds,
            tree[form.back_button].bounds,
        );
        assert_eq!(cancel.right(), 572);
        assert_eq!(next.right() + 8, cancel.left);
        assert_eq!(back.right() + 8, next.left);
        assert_eq!(cancel.top, 323 + 72);
    }

    #[test]
    fn the_large_image_keeps_its_shape() {
        let (tree, form) = wizard(&Style::default());
        let image = tree[form.wizard_bitmap_image].bounds;
        assert_eq!((image.width, image.height), (201, 384));
        assert_eq!(tree[form.welcome_label1].bounds.left, 229);
    }

    #[test]
    fn a_square_image_stands_above_the_heading() {
        let mut tree = Tree::default();
        let contents = Contents {
            has_square_image: true,
            ..Contents::default()
        };
        let form = WizardForm::new(
            &mut tree,
            &Style::default(),
            &Approximate,
            &Names,
            &contents,
        );
        let image = tree[form.wizard_bitmap_image].bounds;
        assert_eq!(image, Rect::new(266, 48, 64, 64));
        let heading = tree[form.welcome_label1].bounds;
        assert_eq!((heading.left, heading.right()), (48, 548));
        assert!(heading.top > image.bottom());
        assert!(tree[form.welcome_label2].bounds.top >= heading.bottom());
        assert!(tree[form.run_list].bounds.height > 0);
    }

    #[test]
    fn only_the_controls_of_the_open_page_are_shown() {
        let (mut tree, form) = wizard(&Style::default());
        form.show_page(&mut tree, form.select_dir_page);
        assert!(tree.is_shown(form.dir_edit));
        assert!(!tree.is_shown(form.welcome_label1));
        assert!(!tree.is_shown(form.license_memo));
        let stops = tree.tab_stops(form.form);
        assert_eq!(
            stops,
            [
                form.dir_edit,
                form.dir_browse_button,
                form.back_button,
                form.next_button,
                form.cancel_button
            ]
        );
        form.show_page(&mut tree, form.welcome_page);
        assert!(tree.is_shown(form.welcome_label1) && !tree.is_shown(form.dir_edit));
    }

    #[test]
    fn a_page_opens_with_its_first_control() {
        let (mut tree, form) = wizard(&Style::default());
        form.show_page(&mut tree, form.welcome_page);
        let first = form.first_control(&tree, form.welcome_page, false);
        assert_eq!(first, Some(form.next_button));
        form.show_page(&mut tree, form.select_dir_page);
        let first = form.first_control(&tree, form.select_dir_page, false);
        assert_eq!(first, Some(form.dir_edit));
    }

    #[test]
    fn a_page_of_a_script_is_as_large_as_the_others() {
        let (mut tree, form) = wizard(&Style::default());
        let page = form.add_page(&mut tree);
        assert_eq!(tree[page].bounds, tree[form.license_page].bounds);
        assert_eq!(tree[page].bounds, Rect::new(0, 0, 548, 309));
    }
}
