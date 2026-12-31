// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The windows of an installer and uninstaller, as trees of controls.
//!
//! Scripts know the windows by the names and coordinates of their controls, so they are kept as such, on any system and
//! without a real window. What they look like is up to the program that shows them.

pub mod check_list;
mod control;
#[macro_use]
mod names;
mod dialogs;
mod input;
mod layouts;
mod metrics;
pub mod picture;
pub mod rich_text;
mod tree;
mod uninstall;
mod wizard;

/// The texts of the active language.
pub trait Texts {
    /// A text as it is.
    fn text(&self, name: &str) -> String;

    /// A text with the name of the app in it.
    fn expanded(&self, name: &str) -> String;
}

/// The pictures that windows show, by the numbers that [`ImageBox`] has.
pub mod images {
    /// `WizardImageFile`
    pub const WIZARD: u32 = 0;
    /// `WizardSmallImageFile`
    pub const WIZARD_SMALL: u32 = 1;
    /// A folder.
    pub const FOLDER: u32 = 2;
    /// A folder in the Start menu.
    pub const GROUP: u32 = 3;
    /// A sign for an error.
    pub const ERROR: u32 = 4;
    /// A disk.
    pub const DISK: u32 = 5;
    /// The icon of the installer.
    pub const SETUP: u32 = 6;
    /// The icon of the uninstaller.
    pub const UNINSTALL: u32 = 7;
    /// The picture behind all of the wizard.
    pub const WIZARD_BACK: u32 = 8;
    /// The first number for the pictures of a script.
    pub const FIRST_OF_SCRIPT: u32 = 100;
}

pub use control::{
    Align, Alignment, Anchors, Control, Data, Folder, Folders, Font, Frame, Hears, ImageBox, Kind,
    LetterCase, ListBox, Look, PictureButton, ProgressState, Rect, Selection, Shape, Weight,
};
pub use dialogs::{DiskForm, FolderForm, LanguageForm, SharedFileForm, modal_result};
pub use input::{Held, Input, Key, Mouse, retyped};
pub use metrics::{Approximate, Metrics};
pub use tree::{Id, Scale, Style, Tree, split_mnemonic, without_links};
pub use uninstall::UninstallForm;
pub use wizard::{Contents, WizardForm};
