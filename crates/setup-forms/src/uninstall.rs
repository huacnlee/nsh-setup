// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The window of an uninstaller.

use crate::{
    Texts,
    control::{Data, Weight},
    images,
    layouts::UNINSTALL,
    metrics::Metrics,
    tree::{Style, Tree},
};

named_controls! {
    /// The window of an uninstaller.
    UninstallForm {
        bevel: "Bevel",
        cancel_button: "CancelButton",
        outer_notebook: "OuterNotebook",
        inner_page: "InnerPage",
        bevel1: "Bevel1",
        inner_notebook: "InnerNotebook",
        installing_page: "InstallingPage",
        progress_bar: "ProgressBar",
        status_label: "StatusLabel",
        main_panel: "MainPanel",
        wizard_small_bitmap_image: "WizardSmallBitmapImage",
        page_description_label: "PageDescriptionLabel",
        page_name_label: "PageNameLabel",
        beveled_label: "BeveledLabel",
    }
}

impl UninstallForm {
    /// Creates the window. It is not visible yet.
    pub fn new(
        tree: &mut Tree,
        style: &Style,
        metrics: &dyn Metrics,
        texts: &dyn Texts,
        (title, description, status): (&str, &str, &str),
    ) -> Self {
        let class = "TUninstallProgressForm";
        let (form, scale) = tree.build(&UNINSTALL, class, style, metrics, (false, false));
        let this = Self::named(tree, form, scale);
        if let Data::Form { can_close, .. } = &mut tree[form].data {
            *can_close = false;
        }
        title.clone_into(&mut tree[form].text);
        // Where it is until it is shown, which scripts can read.
        (tree[form].bounds.left, tree[form].bounds.top) = (191, 139);
        tree[this.outer_notebook].data = Data::Notebook(Some(this.inner_page));
        tree[this.inner_notebook].data = Data::Notebook(Some(this.installing_page));
        tree.set_weight(this.page_name_label, Weight::Bold);
        tree[this.page_name_label].text = texts.text("WizardUninstalling");
        let grown = tree.adjust_label_height(this.page_name_label, metrics);
        tree.move_down(this.page_description_label, grown);
        description.clone_into(&mut tree[this.page_description_label].text);
        status.clone_into(&mut tree[this.status_label].text);
        tree[this.cancel_button].text = texts.text("ButtonCancel");
        if style.is_modern || style.hides_bevels {
            tree[this.bevel1].is_visible = false;
        }
        if style.hides_bevels {
            tree[this.bevel].is_visible = false;
        }
        let beveled = texts.text("BeveledLabel");
        if beveled.is_empty() {
            tree.set_label(this.beveled_label, "*", metrics);
        } else {
            tree.set_label(this.beveled_label, &format!(" {beveled} "), metrics);
            let mut bounds = tree[this.beveled_label].bounds;
            bounds.top = tree[this.bevel].bounds.top - (bounds.height - 1) / 2;
            tree.set_bounds(this.beveled_label, bounds);
            tree[this.beveled_label].is_visible = true;
        }
        if let Data::Image(image) = &mut tree[this.wizard_small_bitmap_image].data {
            image.image = Some(images::UNINSTALL);
            image.stretches = true;
        }
        if let Data::Progress { maximum, .. } = &mut tree[this.progress_bar].data {
            *maximum = 400;
        }
        this
    }
}
