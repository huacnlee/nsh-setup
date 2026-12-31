// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The smaller windows, which are waited for.

use crate::{
    Texts,
    control::{Control, Data, Kind, Rect},
    images,
    layouts::{DISK, FOLDER, LANGUAGE, SHARED_FILE},
    metrics::Metrics,
    tree::{Id, Style, Tree},
};

/// What a window ends with when a button is pressed, as scripts know it.
pub mod modal_result {
    /// OK
    pub const OK: i32 = 1;
    /// Cancel
    pub const CANCEL: i32 = 2;
    /// Yes
    pub const YES: i32 = 6;
    /// No
    pub const NO: i32 = 7;
    /// No, and for all that follow
    pub const NO_TO_ALL: i32 = 13;
    /// Yes, and for all that follow
    pub const YES_TO_ALL: i32 = 14;
}

fn set_result(tree: &mut Tree, button: Id, text: String, result: i32) {
    tree[button].text = text;
    if let Data::Button { modal_result, .. } = &mut tree[button].data {
        *modal_result = result;
    }
}

fn set_image(tree: &mut Tree, control: Id, number: u32) {
    if let Data::Image(image) = &mut tree[control].data {
        image.image = Some(number);
        image.stretches = true;
    }
}

named_controls! {
    /// The question for the language.
    LanguageForm {
        bevel: "Bevel",
        cancel_button: "CancelButton",
        ok_button: "OKButton",
        main_panel: "MainPanel",
        icon_bitmap_image: "IconBitmapImage",
        lang_combo: "LangCombo",
        select_label: "SelectLabel",
    }
}

impl LanguageForm {
    /// Creates the window.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (languages, selected): (&[String], usize),
    ) -> Self {
        let (form, scale) = tree.build(
            &LANGUAGE,
            "TSelectLanguageForm",
            style,
            metrics,
            (false, true),
        );
        let this = Self::named(tree, form, scale);
        tree[this.bevel].is_visible = !style.hides_bevels;
        tree[form].text = texts.text("SelectLanguageTitle");
        tree[this.select_label].text = texts.text("SelectLanguageLabel");
        set_result(
            tree,
            this.ok_button,
            texts.text("ButtonOK"),
            modal_result::OK,
        );
        set_result(
            tree,
            this.cancel_button,
            texts.text("ButtonCancel"),
            modal_result::CANCEL,
        );
        set_image(tree, this.icon_bitmap_image, images::SETUP);
        // The languages are shown in the order of their names. The objects are their numbers.
        let mut order: Vec<usize> = (0..languages.len()).collect();
        order.sort_by_key(|index| languages[*index].to_lowercase());
        if let Data::List(list) = &mut tree[this.lang_combo].data {
            list.items = order
                .iter()
                .map(|index| languages[*index].clone())
                .collect();
            list.objects = order.iter().map(|index| *index as i64).collect();
            list.index = order.iter().position(|index| *index == selected);
        }
        this
    }

    /// The number of the selected language.
    pub fn selected(&self, tree: &Tree) -> Option<usize> {
        let Data::List(list) = &tree[self.lang_combo].data else {
            return None;
        };
        usize::try_from(*list.objects.get(list.index?)?).ok()
    }
}

named_controls! {
    /// The choice of a folder.
    FolderForm {
        cancel_button: "CancelButton",
        ok_button: "OKButton",
        new_folder_button: "NewFolderButton",
        path_edit: "PathEdit",
        browse_label: "BrowseLabel",
        folder_tree_view: "FolderTreeView",
    }
}

impl FolderForm {
    /// Creates the window. `is_start_menu` tells whether the folder is one of the Start menu.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        is_start_menu: bool,
    ) -> Self {
        // The tree is scaled and stretched with the others, so it has to be there from the start.
        let own_style = Style {
            size_percent: (100, 100),
            ..style.clone()
        };
        let (form, scale) = tree.build(
            &FOLDER,
            "TSelectFolderForm",
            &own_style,
            metrics,
            (false, false),
        );
        let class = match is_start_menu {
            true => "TStartMenuFolderTreeView",
            false => "TFolderTreeView",
        };
        let mut folders = Control::new(Kind::FolderTree, class, "FolderTreeView");
        folders.anchors = crate::control::Anchors::all();
        folders.tab_order = 2;
        folders.bounds = Rect::new(scale.x(16), scale.y(64), scale.x(317), scale.y(229));
        let folders = tree.add(folders);
        tree.set_parent(folders, Some(form));
        let mut bounds = tree[form].bounds;
        let stretch = |size: i32, percent: i32| size * percent.max(100) / 100;
        bounds.width = stretch(bounds.width, style.size_percent.0);
        bounds.height = stretch(bounds.height, style.size_percent.1);
        tree.set_bounds(form, bounds);

        let this = Self::named(tree, form, scale);
        tree[form].text = texts.text("BrowseDialogTitle");
        tree[this.browse_label].text = texts.text("BrowseDialogLabel");
        let grown = tree.adjust_label_height(this.browse_label, metrics);
        let mut bounds = tree[form].bounds;
        bounds.height += grown;
        tree.set_bounds(form, bounds);
        tree.move_down(this.path_edit, grown);
        tree.lower_top(this.folder_tree_view, grown);

        let font = tree.font(form);
        let (new, ok, cancel) = (
            texts.text("ButtonNewFolder"),
            texts.text("ButtonOK"),
            texts.text("ButtonCancel"),
        );
        let mut bounds = tree[this.new_folder_button].bounds;
        bounds.width = Tree::button_width(&font, scale, &[&new], metrics);
        tree.set_bounds(this.new_folder_button, bounds);
        tree[this.new_folder_button].text = new;
        let width = Tree::button_width(&font, scale, &[&ok, &cancel], metrics);
        let mut bounds = tree[this.cancel_button].bounds;
        bounds.left = bounds.right() - width;
        bounds.width = width;
        tree.set_bounds(this.cancel_button, bounds);
        bounds.left -= scale.x(6) + width;
        tree.set_bounds(this.ok_button, bounds);
        set_result(tree, this.ok_button, ok, modal_result::OK);
        set_result(tree, this.cancel_button, cancel, modal_result::CANCEL);
        this
    }
}

named_controls! {
    /// The question for the next disk.
    DiskForm {
        disk_bitmap_image: "DiskBitmapImage",
        cancel_button: "CancelButton",
        ok_button: "OKButton",
        browse_button: "BrowseButton",
        path_edit: "PathEdit",
        path_label: "PathLabel",
        select_disk_label: "SelectDiskLabel",
    }
}

impl DiskForm {
    /// Creates the window. `label` asks for the disk, and `path` is where its files are looked for.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (label, path): (&str, &str),
    ) -> Self {
        let (form, scale) = tree.build(&DISK, "TNewDiskForm", style, metrics, (false, true));
        let this = Self::named(tree, form, scale);
        tree[form].text = texts.text("ChangeDiskTitle");
        label.clone_into(&mut tree[this.select_disk_label].text);
        tree.set_label(this.path_label, &texts.text("PathLabel"), metrics);
        tree.set_edit(this.path_edit, path);
        tree[this.browse_button].text = texts.text("ButtonBrowse");
        set_result(
            tree,
            this.ok_button,
            texts.text("ButtonOK"),
            modal_result::OK,
        );
        set_result(
            tree,
            this.cancel_button,
            texts.text("ButtonCancel"),
            modal_result::CANCEL,
        );
        set_image(tree, this.disk_bitmap_image, images::DISK);
        tree.focus(this.ok_button);
        this
    }
}

named_controls! {
    /// The question whether to delete a shared file.
    SharedFileForm {
        no_to_all_button: "NoToAllButton",
        no_button: "NoButton",
        yes_to_all_button: "YesToAllButton",
        yes_button: "YesButton",
        location_edit: "LocationEdit",
        location_label: "LocationLabel",
        filename_edit: "FilenameEdit",
        filename_label: "FilenameLabel",
        body_label: "BodyLabel",
    }
}

impl SharedFileForm {
    /// Creates the window for a file and its directory.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (filename, location): (&str, &str),
    ) -> Self {
        let class = "TUninstallSharedFileForm";
        let (form, scale) = tree.build(&SHARED_FILE, class, style, metrics, (false, true));
        let this = Self::named(tree, form, scale);
        if let Data::Form { can_close, .. } = &mut tree[form].data {
            *can_close = false;
        }
        tree[form].text = texts.text("ConfirmDeleteSharedFileTitle");
        tree[this.body_label].text = texts.text("ConfirmDeleteSharedFile2");
        tree.set_label(
            this.filename_label,
            &texts.text("SharedFileNameLabel"),
            metrics,
        );
        tree.set_label(
            this.location_label,
            &texts.text("SharedFileLocationLabel"),
            metrics,
        );
        filename.clone_into(&mut tree[this.filename_edit].text);
        location.clone_into(&mut tree[this.location_edit].text);
        for (button, text, result) in [
            (this.yes_button, "ButtonYes", modal_result::YES),
            (
                this.yes_to_all_button,
                "ButtonYesToAll",
                modal_result::YES_TO_ALL,
            ),
            (this.no_button, "ButtonNo", modal_result::NO),
            (
                this.no_to_all_button,
                "ButtonNoToAll",
                modal_result::NO_TO_ALL,
            ),
        ] {
            set_result(tree, button, texts.text(text), result);
        }
        this
    }
}
