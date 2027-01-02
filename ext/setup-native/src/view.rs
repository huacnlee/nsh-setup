//! The windows as TSX sees them: flat lists of the controls that are shown, in points.

use nsh_core::prelude::*;
use setup_forms::{
    Alignment, Control, Data, Id, LetterCase, ProgressState, Shape, Tree, Weight, check_list,
    rich_text, split_mnemonic,
};

/// Whether the windows are light or dark.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

/// What a control is.
/// What is around a window.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PropEnum)]
pub enum Frame {
    /// A title and buttons.
    Normal,
    /// The same, and no button in the taskbar.
    Tool,
    /// Nothing.
    None,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Kind {
    Panel,
    Page,
    Label,
    Link,
    Button,
    /// A picture that is a button.
    PictureButton,
    CheckBox,
    Radio,
    Edit,
    Memo,
    RichText,
    Select,
    Combo,
    List,
    CheckList,
    Image,
    Progress,
    Line,
    Folders,
}

/// Whether a box is checked.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Mark {
    #[default]
    Off,
    On,
    Mixed,
}

/// Where a text starts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Side {
    #[default]
    Left,
    Right,
    Center,
}

/// The colors of Windows for texts that the theme has too.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Tone {
    #[default]
    Normal,
    Gray,
    Link,
}

/// The case of what is typed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Case {
    #[default]
    Any,
    Upper,
    Lower,
}

/// The lines that a bevel draws.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Lines {
    Box,
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    None,
}

/// All windows.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Windows {
    /// The windows, the last one in front.
    pub forms: Vec<Form>,
    /// Whether they are light or dark.
    pub appearance: Appearance,
}

/// A window.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Form {
    /// Its number.
    pub id: u32,
    /// Its title.
    pub title: String,
    /// The width of its inside.
    pub width: f64,
    /// The height of its inside.
    pub height: f64,
    /// Whether it has a close button.
    pub can_close: bool,
    /// Whether it can be put away.
    pub can_minimize: bool,
    /// Whether it looks like a dialog.
    pub is_dialog: bool,
    /// What is around it.
    pub frame: Frame,
    /// Whether the windows before it wait for it.
    pub is_modal: bool,
    /// Whether the user sees it. A window that a program knows by its handle is there all the time.
    pub is_visible: bool,
    /// Whether the user can change its size.
    pub is_resizable: bool,
    /// Where it starts on the screen, or nothing for the middle.
    pub x: Option<f64>,
    /// Where it starts on the screen, or nothing for the middle.
    pub y: Option<f64>,
    /// The control that the program gave the keyboard to.
    pub active: Option<u32>,
    /// Counts how often it did that.
    pub activations: u32,
    /// How often the program minimized it.
    pub minimizations: u32,
    /// The color of its inside, where the author chose one.
    pub background: Option<String>,
    /// The number of the picture behind its controls.
    pub back_image: Option<u32>,
    /// How much of that picture can be seen, from 0 to 1.
    pub back_opacity: f64,
    /// Whether that picture fills the window.
    pub stretches: bool,
    /// What is in it.
    pub nodes: Vec<ViewNode>,
}

/// A row of a list.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct RowView {
    /// The text.
    pub text: String,
    /// The letter that toggles it together with Alt, in lower case.
    pub mnemonic: Option<String>,
    /// The text at the end of the row.
    pub detail: String,
    /// How deep it lies in a tree.
    pub level: u32,
    /// Whether it has a check box, a radio button or nothing.
    pub box_kind: Option<Kind>,
    /// Whether it is checked.
    pub mark: Mark,
    /// Whether it can be used.
    pub enabled: bool,
    /// Whether there is something in it that can be shown.
    pub can_expand: bool,
    /// Whether that is shown.
    pub is_expanded: bool,
    /// The row that it lies in.
    pub parent: Option<u32>,
}

/// A control.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct ViewNode {
    /// Its number.
    pub id: u32,
    /// The control that it lies in, or nothing in the window itself.
    pub parent: Option<u32>,
    /// What it is.
    pub kind: Kind,
    /// Its name, as scripts know it.
    pub name: String,
    /// Where it starts in its parent.
    pub x: f64,
    /// Where it starts in its parent.
    pub y: f64,
    /// Its width.
    pub width: f64,
    /// Its height.
    pub height: f64,
    /// Whether it can be used.
    pub enabled: bool,
    /// Its text, without the mark for a letter of the keyboard.
    pub text: String,
    /// The letter that goes to it with the Alt key.
    pub mnemonic: Option<String>,
    /// The control that the letter goes to instead.
    pub focus_control: Option<u32>,
    /// Its tool tip.
    pub hint: Option<String>,
    /// The size of its letters.
    pub font_size: f64,
    /// Whether its letters are bold.
    pub is_bold: bool,
    /// Whether its letters are slanted.
    pub is_italic: bool,
    /// Whether its letters are underlined.
    pub is_underlined: bool,
    /// Whether its letters are struck out.
    pub is_struck_out: bool,
    /// The font, where it is not that of the window.
    pub font_family: Option<String>,
    /// The color of its letters, where a script or the author chose one.
    pub text_color: Option<String>,
    /// The color of Windows that its letters have.
    pub text_tone: Tone,
    /// The color below it, where a script or the author chose one.
    pub background: Option<String>,
    /// Whether the Tab key goes to it.
    pub is_tab_stop: bool,
    /// Whether long lines are broken.
    pub wraps: bool,
    /// Whether a box or radio button is checked.
    pub mark: Mark,
    /// Whether the Enter key presses it.
    pub is_default: bool,
    /// Whether the Escape key presses it.
    pub is_cancel: bool,
    /// The second line of a large button.
    pub note: Option<String>,
    /// Whether it is as large as a command.
    pub is_command: bool,
    /// What it shows while it is empty.
    pub placeholder: Option<String>,
    /// Whether the Tab key is a letter in it.
    pub wants_tabs: bool,
    /// Whether the Enter key in it is for the window.
    pub leaves_returns: bool,
    /// Whether the text can only be read.
    pub is_read_only: bool,
    /// Whether the text is hidden.
    pub is_password: bool,
    /// The most letters that can be typed, or 0.
    pub max_length: u32,
    /// Counts how often the program set the text.
    pub revision: u32,
    /// The rows of a list.
    pub rows: Vec<RowView>,
    /// The selected row.
    pub index: Option<u32>,
    /// The folder whose name is being edited.
    pub renamed: Option<u32>,
    /// The selected rows, where that can be more than one.
    pub selected: Option<Vec<u32>>,
    /// Whether the rows of a tree are joined by lines.
    pub shows_lines: bool,
    /// Whether it has a border.
    pub has_border: bool,
    /// The least height of a row.
    pub row_height: f64,
    /// The number of a picture.
    pub image: Option<u32>,
    /// Whether the picture fills its place.
    pub stretches: bool,
    /// Whether the picture is in the middle of its place.
    pub is_centered: bool,
    /// How much of the picture can be seen, up to 1.
    pub opacity: f64,
    /// How far the work is, from 0 to 100.
    pub progress: f64,
    /// What a progress bar says with its color.
    pub is_error: bool,
    /// What a progress bar says with its color.
    pub is_paused: bool,
    /// Whether a progress bar only shows that there is work.
    pub is_marquee: bool,
    /// The mouse pointer above it, by its name in CSS, where a script chose one.
    pub cursor: Option<Cursor>,
    /// Where its text starts.
    pub alignment: Side,
    /// The case of what is typed.
    pub letter_case: Case,
    /// The place of the first selected letter.
    pub selection_start: u32,
    /// How many letters are selected.
    pub selection_length: u32,
    /// Counts how often the program selected letters.
    pub selection_revision: u32,
    /// The lines that a bevel draws.
    pub lines: Lines,
    /// Whether a label, a picture or a panel hears of clicks.
    pub is_clickable: bool,
    /// Whether a script listens to its keys.
    pub hears_keys: bool,
    /// Whether a script listens to the letters that are typed into it.
    pub hears_letters: bool,
    /// Whether a script listens to the mouse above it.
    pub hears_mouse: bool,
    /// Whether a script listens to its list that opens.
    pub hears_opening: bool,
}

/// Some letters with the same look.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct RunView {
    /// The letters.
    pub text: String,
    /// Whether they are bold.
    pub is_bold: bool,
    /// Whether they are slanted.
    pub is_italic: bool,
    /// Whether they are underlined.
    pub is_underlined: bool,
    /// Their size, where it is not the usual one.
    pub size: Option<f64>,
    /// Their color, where it is not the usual one.
    pub color: Option<String>,
    /// Where a press leads.
    pub link: Option<String>,
}

/// A paragraph of a long text.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct ParagraphView {
    /// Whether its lines are in the middle.
    pub is_centered: bool,
    /// Whether its lines are at the end.
    pub is_at_end: bool,
    /// How far it is moved in.
    pub indent: f64,
    /// Whether it is an item of a list.
    pub is_item: bool,
    /// The letters.
    pub runs: Vec<RunView>,
}

impl From<rich_text::Paragraph> for ParagraphView {
    fn from(paragraph: rich_text::Paragraph) -> Self {
        // A point of a document is 1/72 of an inch, and one of a window is 1/96.
        let size = |size: f64| size * 96.0 / 72.0;
        let runs = paragraph.runs.into_iter().map(|run| RunView {
            text: run.text,
            is_bold: run.is_bold,
            is_italic: run.is_italic,
            is_underlined: run.is_underlined,
            size: run.size.map(size),
            color: run
                .color
                // Black is only the usual color, which is light in dark windows.
                .filter(|color| *color != [0; 3])
                .map(|[red, green, blue]| format!("#{red:02x}{green:02x}{blue:02x}")),
            link: run.link,
        });
        Self {
            is_centered: paragraph.alignment == rich_text::Alignment::Center,
            is_at_end: paragraph.alignment == rich_text::Alignment::End,
            indent: size(paragraph.indent),
            is_item: paragraph.is_item,
            runs: runs.collect(),
        }
    }
}

/// A color that is no color of the system, for which the theme has its own.
fn color(color: i32) -> Option<String> {
    let [red, green, blue, high] = color.to_le_bytes();
    (high == 0).then(|| format!("#{red:02x}{green:02x}{blue:02x}"))
}

impl Windows {
    pub(crate) fn new(tree: &Tree, dpi: u32, appearance: Appearance) -> Self {
        let scale = f64::from(dpi) / 96.0;
        let shown = tree.forms().iter().filter(|id| tree.has_window(**id));
        Self {
            forms: shown.filter_map(|id| Form::new(tree, *id, scale)).collect(),
            appearance,
        }
    }
}

impl Form {
    fn new(tree: &Tree, id: Id, scale: f64) -> Option<Self> {
        let control = &tree[id];
        let Data::Form {
            can_minimize,
            can_close,
            is_dialog,
            frame,
            is_modal,
            is_resizable,
            place,
            active,
            activations,
            minimizations,
            ref back_image,
            ..
        } = control.data
        else {
            return None;
        };
        let mut nodes = Vec::new();
        add_children(tree, id, None, scale, &mut nodes);
        Some(Self {
            id: id.0,
            title: control.text.clone(),
            width: f64::from(control.bounds.width) / scale,
            height: f64::from(control.bounds.height) / scale,
            can_close,
            can_minimize,
            is_dialog,
            frame: match frame {
                setup_forms::Frame::Normal => Frame::Normal,
                setup_forms::Frame::Tool => Frame::Tool,
                setup_forms::Frame::None => Frame::None,
            },
            is_modal,
            is_visible: control.is_visible,
            is_resizable,
            x: place.map(|(left, _)| f64::from(left) / scale),
            y: place.map(|(_, top)| f64::from(top) / scale),
            active: active.map(|id| id.0),
            activations,
            minimizations,
            background: control.color.and_then(color),
            back_image: back_image.image,
            back_opacity: f64::from(back_image.opacity) / 255.0,
            stretches: back_image.stretches,
            nodes,
        })
    }
}

fn add_children(tree: &Tree, id: Id, parent: Option<u32>, scale: f64, nodes: &mut Vec<ViewNode>) {
    let page = match tree[id].data {
        Data::Notebook(page) => Some(page),
        _ => None,
    };
    for child in tree.ordered_children(id) {
        let is_hidden = !tree[child].is_visible || page.is_some_and(|page| page != Some(child));
        if is_hidden {
            continue;
        }
        nodes.push(ViewNode::new(tree, child, parent, scale));
        add_children(tree, child, Some(child.0), scale, nodes);
    }
}

/// The place of a letter once lines end with one character.
fn without_returns(text: &str, end: usize) -> usize {
    let units = text.encode_utf16().take(end);
    end - units.filter(|unit| *unit == u16::from(b'\r')).count()
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// A mouse pointer, by its name in CSS.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PropEnum)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Cursor {
    #[prop(rename = "col-resize")]
    ColResize,
    #[prop(rename = "copy")]
    Copy,
    #[prop(rename = "crosshair")]
    Crosshair,
    #[prop(rename = "default")]
    Default,
    #[prop(rename = "ew-resize")]
    EwResize,
    #[prop(rename = "grabbing")]
    Grabbing,
    #[prop(rename = "help")]
    Help,
    #[prop(rename = "move")]
    Move,
    #[prop(rename = "n-resize")]
    NResize,
    #[prop(rename = "nesw-resize")]
    NeswResize,
    #[prop(rename = "none")]
    None,
    #[prop(rename = "not-allowed")]
    NotAllowed,
    #[prop(rename = "ns-resize")]
    NsResize,
    #[prop(rename = "nwse-resize")]
    NwseResize,
    #[prop(rename = "pointer")]
    Pointer,
    #[prop(rename = "progress")]
    Progress,
    #[prop(rename = "row-resize")]
    RowResize,
    #[prop(rename = "text")]
    Text,
    #[prop(rename = "wait")]
    Wait,
}

/// A mouse pointer, from its number in Delphi.
fn cursor(number: i32) -> Option<Cursor> {
    Some(match number {
        -1 => Cursor::None,
        -2 => Cursor::Default,
        -3 => Cursor::Crosshair,
        -4 => Cursor::Text,
        -6 => Cursor::NeswResize,
        -7 => Cursor::NsResize,
        -8 => Cursor::NwseResize,
        -9 => Cursor::EwResize,
        -10 => Cursor::NResize,
        -11 => Cursor::Wait,
        -12 => Cursor::Grabbing,
        -13 | -18 => Cursor::NotAllowed,
        -14 => Cursor::RowResize,
        -15 => Cursor::ColResize,
        -16 => Cursor::Copy,
        -19 => Cursor::Progress,
        -20 => Cursor::Help,
        -21 => Cursor::Pointer,
        -5 | -22 => Cursor::Move,
        _ => return None,
    })
}

fn index(index: Option<usize>) -> Option<u32> {
    index.and_then(|index| u32::try_from(index).ok())
}

impl ViewNode {
    fn new(tree: &Tree, id: Id, parent: Option<u32>, scale: f64) -> Self {
        let control = &tree[id];
        let font = tree.font(id);
        let window_font = tree.font(tree.form_of(id).unwrap_or(id));
        let points = |pixels: i32| f64::from(pixels) / scale;
        let has_mnemonic = match &control.data {
            Data::Text { has_mnemonic, .. } => *has_mnemonic,
            Data::Button { .. } | Data::Check(_) => true,
            _ => false,
        };
        let (text, mnemonic) = match has_mnemonic {
            true => split_mnemonic(&control.text),
            false => (control.text.clone(), None),
        };
        // A line ends with one character here, and with two in the installer.
        let selection = &control.look.selection;
        let has_ends = matches!(
            control.kind,
            setup_forms::Kind::Memo | setup_forms::Kind::StaticText | setup_forms::Kind::LinkLabel
        );
        let (text, start, end) = match has_ends && text.contains("\r\n") {
            true => (
                text.replace("\r\n", "\n"),
                without_returns(&text, selection.start),
                without_returns(&text, selection.start + selection.length),
            ),
            false => (text, selection.start, selection.start + selection.length),
        };
        let mut node = Self {
            id: id.0,
            parent,
            kind: kind_of(control),
            name: control.name.clone(),
            x: points(control.bounds.left),
            y: points(control.bounds.top),
            width: points(control.bounds.width),
            height: points(control.bounds.height),
            enabled: tree.is_usable(id),
            text,
            mnemonic: mnemonic.map(|letter| letter.to_lowercase().collect()),
            focus_control: None,
            hint: (control.shows_hint && !control.hint.is_empty()).then(|| control.hint.clone()),
            font_size: points(font.height),
            is_bold: font.weight == Weight::Bold,
            is_italic: font.is_italic,
            is_underlined: font.is_underlined,
            is_struck_out: font.is_struck_out,
            font_family: (font.name != window_font.name).then(|| font.name.clone()),
            text_color: color(font.color),
            // The numbers of COLOR_GRAYTEXT and COLOR_HOTLIGHT.
            text_tone: match (font.color < 0, font.color & 0xFF_FFFF) {
                (true, 17) => Tone::Gray,
                (true, 26) => Tone::Link,
                _ => Tone::Normal,
            },
            background: control.color.and_then(color),
            is_tab_stop: control.is_tab_stop,
            wraps: true,
            mark: Mark::Off,
            is_default: false,
            is_cancel: false,
            note: None,
            is_command: false,
            placeholder: Some(control.look.placeholder.clone()).filter(|text| !text.is_empty()),
            wants_tabs: control.look.wants_tabs,
            leaves_returns: control.look.leaves_returns,
            is_read_only: false,
            is_password: false,
            max_length: 0,
            revision: 0,
            rows: Vec::new(),
            index: None,
            renamed: None,
            selected: None,
            shows_lines: false,
            // Notebooks and pages have none, as they only hold the controls of the wizard.
            has_border: match control.kind.is_container() {
                true => control.look.has_edge,
                false => !control.look.is_borderless,
            },
            row_height: 0.0,
            image: None,
            stretches: false,
            is_centered: false,
            opacity: 1.0,
            progress: 0.0,
            is_error: false,
            is_paused: false,
            is_marquee: false,
            cursor: cursor(control.look.cursor),
            alignment: match control.look.alignment {
                Alignment::Left => Side::Left,
                Alignment::Right => Side::Right,
                Alignment::Center => Side::Center,
            },
            letter_case: match control.look.letter_case {
                LetterCase::Any => Case::Any,
                LetterCase::Upper => Case::Upper,
                LetterCase::Lower => Case::Lower,
            },
            selection_start: count(start),
            selection_length: count(end - start),
            selection_revision: control.look.selection.revision,
            lines: match control.look.shape {
                Shape::Box | Shape::Frame => Lines::Box,
                Shape::TopLine => Lines::Top,
                Shape::BottomLine => Lines::Bottom,
                Shape::LeftLine => Lines::Left,
                Shape::RightLine => Lines::Right,
                Shape::Spacer => Lines::None,
            },
            is_clickable: control.look.is_clickable,
            hears_keys: control.look.hears.keys,
            hears_letters: control.look.hears.letters
                || tree
                    .form_of(id)
                    .is_some_and(|form| tree[form].look.hears.letters),
            hears_mouse: control.look.hears.mouse,
            hears_opening: control.look.hears.opening,
        };
        if control.kind == setup_forms::Kind::BitmapButton {
            node.is_default = control.look.button.is_default;
            node.is_cancel = control.look.button.is_cancel;
        }
        node.set_data(&control.data, scale);
        node
    }

    fn set_data(&mut self, data: &Data, scale: f64) {
        match data {
            Data::Check(checked) => {
                self.mark = match checked {
                    Some(true) => Mark::On,
                    Some(false) => Mark::Off,
                    None => Mark::Mixed,
                }
            }
            Data::Button {
                is_default,
                is_cancel,
                is_command_link,
                note,
                ..
            } => {
                self.is_default = *is_default;
                self.is_cancel = *is_cancel;
                self.is_command = *is_command_link;
                self.note = (!note.is_empty()).then(|| note.clone());
            }
            Data::Edit {
                is_read_only,
                is_password,
                wraps,
                max_length,
                revision,
                ..
            } => {
                self.is_read_only = *is_read_only;
                self.is_password = *is_password;
                self.wraps = *wraps;
                self.max_length = *max_length;
                self.revision = *revision;
            }
            Data::Text {
                wraps,
                focus_control,
                ..
            } => {
                self.wraps = *wraps;
                self.focus_control = focus_control.map(|id| id.0);
            }
            Data::List(list) => {
                let rows = list.items.iter().map(|item| RowView {
                    text: item.clone(),
                    enabled: true,
                    ..RowView::default()
                });
                self.rows = rows.collect();
                self.index = index(list.index);
                self.max_length = list.max_length;
                self.revision = list.revision;
                if list.selects_many {
                    let selected = list.selected.iter().copied();
                    self.selected = Some(selected.filter_map(|item| index(Some(item))).collect());
                }
            }
            Data::CheckList {
                list,
                selected,
                shows_lines,
                has_border,
                min_item_height,
                wants_tabs,
            } => {
                self.rows = check_rows(list, *wants_tabs);
                self.index = index(*selected);
                self.shows_lines = *shows_lines;
                self.has_border = *has_border;
                self.row_height = f64::from(*min_item_height) / scale;
            }
            Data::Image(image) => {
                self.image = image.image;
                self.stretches = image.stretches;
                self.is_centered = image.is_centered;
                self.opacity = f64::from(image.opacity) / 255.0;
                self.background = image.back_color.and_then(color);
            }
            Data::Progress {
                minimum,
                maximum,
                position,
                state,
                is_marquee,
            } => {
                let range = f64::from(maximum - minimum).max(1.0);
                self.progress = f64::from(position - minimum) * 100.0 / range;
                self.is_error = *state == ProgressState::Error;
                self.is_paused = *state == ProgressState::Paused;
                self.is_marquee = *is_marquee;
            }
            Data::Folders(folders) => {
                let mut levels: Vec<u32> = Vec::new();
                for folder in &folders.items {
                    let level = folder.parent.map_or(0, |parent| levels[parent] + 1);
                    levels.push(level);
                    self.rows.push(RowView {
                        text: folder.name.clone(),
                        level,
                        enabled: true,
                        can_expand: folder.has_children,
                        is_expanded: folder.is_expanded,
                        parent: index(folder.parent),
                        ..RowView::default()
                    });
                }
                self.index = index(folders.selected);
                // A script may have disabled the tree or its parent in OnChange.
                if self.enabled {
                    self.renamed = index(folders.renamed);
                }
            }
            _ => {}
        }
    }
}

fn check_rows(list: &check_list::CheckList, wants_tabs: bool) -> Vec<RowView> {
    let text =
        |item: &check_list::Item| match wants_tabs && item.kind != check_list::ItemKind::Group {
            true => split_mnemonic(&item.caption),
            false => (item.caption.clone(), None),
        };
    let rows = list.items.iter().map(|item| RowView {
        text: text(item).0,
        mnemonic: text(item).1.map(|letter| letter.to_lowercase().to_string()),
        detail: item.sub_item.clone(),
        level: item.level.into(),
        box_kind: match item.kind {
            check_list::ItemKind::Group => None,
            check_list::ItemKind::Check => Some(Kind::CheckBox),
            check_list::ItemKind::Radio => Some(Kind::Radio),
        },
        mark: match item.state {
            check_list::State::Unchecked => Mark::Off,
            check_list::State::Checked => Mark::On,
            check_list::State::Partial => Mark::Mixed,
        },
        enabled: item.is_enabled,
        ..RowView::default()
    });
    rows.collect()
}

fn kind_of(control: &Control) -> Kind {
    match control.kind {
        setup_forms::Kind::Form | setup_forms::Kind::Panel | setup_forms::Kind::Notebook => {
            Kind::Panel
        }
        setup_forms::Kind::Page => Kind::Page,
        setup_forms::Kind::StaticText => Kind::Label,
        setup_forms::Kind::LinkLabel => Kind::Link,
        setup_forms::Kind::Button => Kind::Button,
        setup_forms::Kind::BitmapButton => Kind::PictureButton,
        setup_forms::Kind::CheckBox => Kind::CheckBox,
        setup_forms::Kind::RadioButton => Kind::Radio,
        setup_forms::Kind::Edit => Kind::Edit,
        setup_forms::Kind::Memo => Kind::Memo,
        setup_forms::Kind::RichText => Kind::RichText,
        setup_forms::Kind::ComboBox => match &control.data {
            Data::List(list) if list.is_editable => Kind::Combo,
            _ => Kind::Select,
        },
        setup_forms::Kind::ListBox => Kind::List,
        setup_forms::Kind::CheckListBox => Kind::CheckList,
        setup_forms::Kind::Image => Kind::Image,
        setup_forms::Kind::ProgressBar => Kind::Progress,
        setup_forms::Kind::Bevel => Kind::Line,
        setup_forms::Kind::FolderTree => Kind::Folders,
        _ => Kind::Panel,
    }
}
