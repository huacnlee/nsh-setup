// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What a control is.

use bitflags::bitflags;

use crate::{check_list::CheckList, tree::Id};

/// Which control it is, as far as its look and behavior go.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(missing_docs, reason = "each kind is the control of its name")]
#[non_exhaustive]
pub enum Kind {
    Form,
    Panel,
    Notebook,
    /// A page of a notebook.
    Page,
    Bevel,
    Image,
    StaticText,
    LinkLabel,
    Edit,
    Memo,
    /// A memo that shows RTF, and opens links.
    RichText,
    Button,
    /// A picture that is a button.
    BitmapButton,
    CheckBox,
    RadioButton,
    ComboBox,
    ListBox,
    CheckListBox,
    ProgressBar,
    /// A tree of folders.
    FolderTree,
}

impl Kind {
    /// Whether other controls can lie in it.
    pub fn is_container(self) -> bool {
        matches!(self, Self::Form | Self::Panel | Self::Notebook | Self::Page)
    }

    /// Whether it is painted on its parent, below the controls with a window of their own.
    pub fn is_graphic(self) -> bool {
        matches!(self, Self::Bevel | Self::Image)
    }

    /// Whether it can have the keyboard.
    pub fn takes_focus(self) -> bool {
        !self.is_container()
            && !matches!(
                self,
                Self::Bevel | Self::Image | Self::StaticText | Self::ProgressBar
            )
    }
}

bitflags! {
    /// The edges of its parent that a control follows.
    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    pub struct Anchors: u8 {
        /// The left edge.
        const LEFT = 1;
        /// The top edge.
        const TOP = 1 << 1;
        /// The right edge.
        const RIGHT = 1 << 2;
        /// The bottom edge.
        const BOTTOM = 1 << 3;
    }
}

impl Default for Anchors {
    fn default() -> Self {
        Self::LEFT | Self::TOP
    }
}

/// Which part of its parent a control fills.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "each value is the side of its name")]
pub enum Align {
    #[default]
    None,
    Top,
    Bottom,
    Left,
    Right,
    /// What the others leave.
    Client,
}

/// A place in a parent, in pixels.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    /// A place.
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    /// Where it ends at the right.
    pub fn right(self) -> i32 {
        self.left + self.width
    }

    /// Where it ends at the bottom.
    pub fn bottom(self) -> i32 {
        self.top + self.height
    }
}

/// How heavy letters are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Weight {
    #[default]
    Normal,
    Bold,
}

/// A font.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Font {
    /// The name.
    pub name: String,
    /// The height of its letters in pixels, without the space above them.
    pub height: i32,
    /// How heavy it is.
    pub weight: Weight,
    /// Whether it is slanted.
    pub is_italic: bool,
    /// Whether it is underlined.
    pub is_underlined: bool,
    /// Whether it is struck out.
    pub is_struck_out: bool,
    /// The color as `0x00BBGGRR`, or one of the colors of Windows with the highest bit set.
    pub color: i32,
}

/// The color of text, as Windows has it.
pub(crate) const WINDOW_TEXT: i32 = i32::MIN | 8;

impl Default for Font {
    fn default() -> Self {
        Self {
            name: "Segoe UI".to_owned(),
            height: 12,
            weight: Weight::Normal,
            is_italic: false,
            is_underlined: false,
            is_struck_out: false,
            color: WINDOW_TEXT,
        }
    }
}

/// What a progress bar says with its color.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum ProgressState {
    #[default]
    Normal,
    Error,
    Paused,
}

/// The items of a list or of a box with a list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ListBox {
    /// The items.
    pub items: Vec<String>,
    /// The number that a script gave each item.
    pub objects: Vec<i64>,
    /// The selected item.
    pub index: Option<usize>,
    /// Whether the items are kept in order.
    pub is_sorted: bool,
    /// Whether any text can be typed.
    pub is_editable: bool,
    /// Whether more than one item can be selected.
    pub selects_many: bool,
    /// The selected items, where that can be more than one.
    pub selected: Vec<usize>,
    /// The most letters that can be typed, or 0.
    pub max_length: u32,
    /// Counts how often the program set the text.
    pub revision: u32,
}

/// A picture.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImageBox {
    /// The number of the picture among those of the window, or nothing.
    pub image: Option<u32>,
    /// The color below it as `0x00BBGGRR`.
    pub back_color: Option<i32>,
    /// Whether the picture fills its place.
    pub stretches: bool,
    /// Whether the picture is in the middle.
    pub is_centered: bool,
    /// How much of it can be seen, up to 255.
    pub opacity: u8,
}

/// Where the text of a control starts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Alignment {
    #[default]
    Left,
    Right,
    Center,
}

/// The case of what is typed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum LetterCase {
    #[default]
    Any,
    Upper,
    Lower,
}

/// What a bevel draws.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Shape {
    #[default]
    Box,
    Frame,
    TopLine,
    BottomLine,
    LeftLine,
    RightLine,
    /// Nothing.
    Spacer,
}

/// Selected letters, counted in units of UTF-16.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Selection {
    /// The place of the first one.
    pub start: usize,
    /// How many there are.
    pub length: usize,
    /// Counts how often the program selected something.
    pub revision: u32,
}

/// What a picture that is a button does.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PictureButton {
    /// Whether the Enter key presses it.
    pub is_default: bool,
    /// Whether the Escape key presses it.
    pub is_cancel: bool,
    /// What a window that is waited for ends with when it is pressed, or 0.
    pub modal_result: i32,
}

/// What only scripts change about a control.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Look {
    /// The mouse pointer above it, by its number in Delphi, or 0 for the usual one.
    pub cursor: i32,
    /// Where its text starts.
    pub alignment: Alignment,
    /// Whether it has no border.
    pub is_borderless: bool,
    /// Whether a panel has an edge.
    pub has_edge: bool,
    /// The case of what is typed into it.
    pub letter_case: LetterCase,
    /// The selected letters of a box for text.
    pub selection: Selection,
    /// Whether the user can drag a label.
    pub drags: bool,
    /// The mouse pointer above a label that accepts this one, by its number in Delphi.
    pub drag_cursor: i32,
    /// What an empty box for text shows.
    pub placeholder: String,
    /// Whether a box for lines gets the Tab key as a letter.
    pub wants_tabs: bool,
    /// Whether the Enter key in a box for lines is for the window.
    pub leaves_returns: bool,
    /// Whether the user changed its text.
    pub is_modified: bool,
    /// What a bevel draws.
    pub shape: Shape,
    /// Whether a label, a picture or a panel hears of clicks.
    pub is_clickable: bool,
    /// What else a script listens to.
    pub hears: Hears,
    /// Whether the user can also set a check box to neither checked nor unchecked.
    pub allows_neither: bool,
    /// What a picture that is a button does.
    pub button: PictureButton,
}

/// What a script listens to, so that only this has to be told.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "each is on its own")]
pub struct Hears {
    /// Keys that go down and up.
    pub keys: bool,
    /// Letters, before they change the text.
    pub letters: bool,
    /// The buttons and the moves of the mouse.
    pub mouse: bool,
    /// The list of a box that opens.
    pub opening: bool,
}

/// What is around a window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Frame {
    /// A title and buttons.
    #[default]
    Normal,
    /// The same, and no button in the taskbar.
    Tool,
    /// Nothing.
    None,
}

/// What only some controls have.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum Data {
    /// Nothing.
    #[default]
    None,
    /// A window.
    #[allow(missing_docs, reason = "the names say it")]
    Form {
        /// Whether the user can change its size.
        is_resizable: bool,
        can_minimize: bool,
        /// Whether its close button works.
        can_close: bool,
        is_dialog: bool,
        /// What is around it.
        frame: Frame,
        /// Whether the windows before it wait for it.
        is_modal: bool,
        /// What the menu of the window has at its end.
        menu_item: Option<String>,
        /// Where it is on the screen, or nothing for the middle.
        place: Option<(i32, i32)>,
        /// The size that it had before the script's percentage made it larger.
        base_size: (i32, i32),
        /// The smallest and the largest size with its frame, or 0 for none.
        limits: [(i32, i32); 2],
        /// Whether its texts are written from right to left.
        right_to_left: bool,
        /// Whether its controls are mirrored when it is shown.
        flips: bool,
        /// Whether they are.
        is_flipped: bool,
        /// Whether it goes to the middle of the screen when it is shown.
        centers: bool,
        /// The control with the keyboard, as the program wants it.
        active: Option<Id>,
        /// Counts how often the program set that.
        activations: u32,
        /// How often the program minimized it.
        minimizations: u32,
        /// Whether the program knows its window by its handle, so that it has one also while nobody sees it.
        keeps_window: bool,
        /// The picture behind all controls.
        back_image: ImageBox,
    },
    /// The page that a notebook shows.
    Notebook(Option<Id>),
    /// Whether a box or radio button is checked. Nothing stands for neither.
    Check(Option<bool>),
    /// A button.
    #[allow(missing_docs, reason = "the names say it")]
    Button {
        /// Whether the Enter key presses it.
        is_default: bool,
        /// Whether the Escape key presses it.
        is_cancel: bool,
        /// What a window that is waited for ends with when it is pressed, or 0.
        modal_result: i32,
        /// Whether it is as large as a command.
        is_command_link: bool,
        note: String,
    },
    /// A box for text.
    #[allow(missing_docs, reason = "the names say it")]
    Edit {
        is_read_only: bool,
        is_password: bool,
        /// Whether long lines are broken.
        wraps: bool,
        max_length: u32,
        /// The text as RTF, instead of the plain one.
        rtf: Option<Vec<u8>>,
        has_horizontal_scroll_bar: bool,
        has_vertical_scroll_bar: bool,
        /// Counts how often the program set the text.
        revision: u32,
    },
    /// A label.
    #[allow(missing_docs, reason = "the names say it")]
    Text {
        /// Whether it is as large as its text.
        is_auto_size: bool,
        /// Whether a label with links was on the screen. Its size follows the text from then on.
        has_window: bool,
        wraps: bool,
        /// Whether `&` marks a letter for the keyboard.
        has_mnemonic: bool,
        /// The control that the letter goes to.
        focus_control: Option<Id>,
    },
    /// A list, or a box with one.
    List(ListBox),
    /// A tree of check boxes.
    #[allow(missing_docs, reason = "the names say it")]
    CheckList {
        list: CheckList,
        selected: Option<usize>,
        shows_lines: bool,
        has_border: bool,
        min_item_height: i32,
        /// `WantTabs`: the Tab key goes from item to item, and `&` in an item marks its letter.
        wants_tabs: bool,
    },
    /// A picture.
    Image(ImageBox),
    /// A progress bar.
    #[allow(missing_docs, reason = "the names say it")]
    Progress {
        minimum: i32,
        maximum: i32,
        position: i32,
        state: ProgressState,
        /// Whether it only shows that there is work.
        is_marquee: bool,
    },
    /// A tree of folders.
    Folders(Folders),
}

/// A folder in a tree.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Folder {
    /// The place of the folder that it lies in.
    pub parent: Option<usize>,
    /// The name that is shown.
    pub name: String,
    /// Its path.
    pub path: String,
    /// Whether there are folders in it.
    pub has_children: bool,
    /// Whether those are shown. They are added when that is first asked for.
    pub is_expanded: bool,
    /// Whether it does not exist yet.
    pub is_new: bool,
}

/// A tree of folders.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Folders {
    /// The folders that were looked at, each after the one that it lies in.
    pub items: Vec<Folder>,
    /// The selected one.
    pub selected: Option<usize>,
    /// The one whose name the user is changing.
    pub renamed: Option<usize>,
}

impl Folders {
    /// The path of the selected folder, or an empty one.
    pub fn directory(&self) -> &str {
        let selected = self.selected.and_then(|index| self.items.get(index));
        selected.map_or("", |folder| &folder.path)
    }

    /// Removes a folder that has no others in it.
    pub fn remove(&mut self, index: usize) {
        self.items.remove(index);
        let moved = |place: usize| (place != index).then(|| place - usize::from(place > index));
        self.selected = self.selected.and_then(moved);
        self.renamed = self.renamed.and_then(moved);
        for item in &mut self.items {
            item.parent = item.parent.and_then(moved);
        }
    }
}

/// A control.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// What it is.
    pub kind: Kind,
    /// The name of its class, as scripts know it.
    pub class: &'static str,
    /// Its own name, as scripts know it.
    pub name: String,
    /// The control that it lies in.
    pub parent: Option<Id>,
    /// The controls in it, the first ones at the back.
    pub children: Vec<Id>,
    /// Its place. Of a window, only the size of its inside counts.
    pub bounds: Rect,
    /// What it follows when its parent is resized.
    pub anchors: Anchors,
    /// What it fills.
    pub align: Align,
    /// Its place before it filled a part of its parent.
    pub own_bounds: Option<Rect>,
    /// Whether it is shown, if its parent is.
    pub is_visible: bool,
    /// Whether it can be used, if its parent can.
    pub is_enabled: bool,
    /// Its text or title.
    pub text: String,
    /// The text of its tool tip.
    pub hint: String,
    /// Whether the tool tip is shown.
    pub shows_hint: bool,
    /// The color below it, or nothing for that of its parent.
    pub color: Option<i32>,
    /// The font, or nothing for that of its parent.
    pub font: Option<Font>,
    /// Its place in the order of the Tab key.
    pub tab_order: i32,
    /// Whether the Tab key goes to it.
    pub is_tab_stop: bool,
    /// What only scripts change.
    pub look: Look,
    /// What only its kind has.
    pub data: Data,
}

impl Control {
    /// A control as a program creates it.
    pub fn new(kind: Kind, class: &'static str, name: &str) -> Self {
        let data = match kind {
            Kind::Form => Data::Form {
                is_resizable: false,
                can_minimize: false,
                can_close: true,
                is_dialog: true,
                frame: Frame::Normal,
                is_modal: false,
                menu_item: None,
                place: None,
                base_size: (0, 0),
                limits: [(0, 0); 2],
                right_to_left: false,
                flips: false,
                is_flipped: false,
                centers: true,
                active: None,
                activations: 0,
                minimizations: 0,
                keeps_window: false,
                back_image: ImageBox::default(),
            },
            Kind::Notebook => Data::Notebook(None),
            Kind::CheckBox | Kind::RadioButton => Data::Check(Some(false)),
            Kind::Button => Data::Button {
                is_default: false,
                is_cancel: false,
                modal_result: 0,
                is_command_link: false,
                note: String::new(),
            },
            Kind::Edit | Kind::Memo | Kind::RichText => Data::Edit {
                is_read_only: false,
                is_password: class == "TPasswordEdit",
                wraps: true,
                max_length: 0,
                rtf: None,
                has_horizontal_scroll_bar: false,
                has_vertical_scroll_bar: false,
                revision: 0,
            },
            Kind::StaticText | Kind::LinkLabel => Data::Text {
                is_auto_size: true,
                has_window: false,
                wraps: false,
                has_mnemonic: true,
                focus_control: None,
            },
            Kind::ComboBox | Kind::ListBox => Data::List(ListBox {
                is_editable: kind == Kind::ComboBox,
                ..ListBox::default()
            }),
            Kind::CheckListBox => Data::CheckList {
                list: CheckList::default(),
                selected: None,
                shows_lines: true,
                has_border: true,
                min_item_height: 16,
                wants_tabs: false,
            },
            Kind::Image | Kind::BitmapButton => Data::Image(ImageBox {
                opacity: 255,
                ..ImageBox::default()
            }),
            Kind::ProgressBar => Data::Progress {
                minimum: 0,
                maximum: 100,
                position: 0,
                state: ProgressState::Normal,
                is_marquee: false,
            },
            Kind::FolderTree => Data::Folders(Folders::default()),
            Kind::Panel | Kind::Page | Kind::Bevel => Data::None,
        };
        Self {
            kind,
            class,
            name: name.to_owned(),
            parent: None,
            children: Vec::new(),
            bounds: Rect::default(),
            anchors: Anchors::default(),
            align: Align::None,
            own_bounds: None,
            is_visible: true,
            is_enabled: true,
            text: String::new(),
            hint: String::new(),
            shows_hint: false,
            color: None,
            font: None,
            tab_order: -1,
            is_tab_stop: kind.takes_focus(),
            look: Look {
                shape: match kind {
                    // Those of the wizard are lines.
                    Kind::Bevel if !name.is_empty() => Shape::TopLine,
                    _ => Shape::Box,
                },
                // `crDrag`
                drag_cursor: -12,
                ..Look::default()
            },
            data,
        }
    }
}
