//! What the TSX of NSH Setup imports from Rust: the windows of the installer as they are now, and
//! what the user does in them.
//!
//! The installer runs on a thread of its own. It sends its windows with [`Remote`], and waits
//! there for events.

mod view;

#[cfg(feature = "preview")]
mod preview;

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError, mpsc},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use nsh_core::prelude::*;
use setup_forms::{Data, Held, Input, Key, Mouse, Tree, rich_text};
pub use view::{
    Appearance, Case, Form, Kind, Lines, Mark, ParagraphView, RowView, RunView, Side, Tone,
    ViewNode, Windows,
};

/// A small number of JavaScript.
fn bits(number: u16) -> u8 {
    u8::try_from(number).unwrap_or_default()
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PropEnum)]
pub enum MouseAction {
    /// A button went down.
    Down,
    /// A button came up.
    Up,
    /// It moved.
    Move,
}

/// Whether the windows tell of an event of a control, by its name in lower case. The native fields for text keep their
/// keys for themselves, and only tell of letters.
pub fn tells(kind: setup_forms::Kind, event: &str) -> bool {
    use setup_forms::Kind::{CheckListBox, ComboBox, Edit, ListBox, Memo, StaticText};
    match event {
        "onkeydown" | "onkeyup" => matches!(kind, ListBox | CheckListBox),
        "onkeypress" => matches!(kind, ListBox | CheckListBox | Edit | Memo | ComboBox),
        "onmousedown" | "onmouseup" | "onmousemove" => kind == StaticText,
        "onstartdrag" | "ondragover" | "ondragdrop" | "onenddrag" => kind == StaticText,
        "ondropdown" => kind == ComboBox,
        _ => false,
    }
}

#[derive(Default)]
struct Shared {
    windows: Option<UnboundedReceiver<Windows>>,
    inputs: Option<mpsc::Sender<Input>>,
    images: HashMap<u32, String>,
    documents: HashMap<u32, Vec<ParagraphView>>,
    dpi: u32,
    theme: Option<String>,
    problem: Option<String>,
    find: Option<Find>,
    handles: HashMap<u32, isize>,
    hears_all_keys: bool,
    last_key: u16,
    last_letter: Option<String>,
}

/// Finds the window of the system for a form by its title, and gives it another one.
pub type Find = fn(form: setup_forms::Id, title: &str, new: &str) -> Option<isize>;

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared() -> MutexGuard<'static, Option<Shared>> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The end of the installer: where it shows its windows, and hears what the user does.
#[derive(Debug)]
pub struct Remote {
    windows: UnboundedSender<Windows>,
    inputs: mpsc::Receiver<Input>,
    shown: Option<Windows>,
    revisions: HashMap<u32, u32>,
}

impl Remote {
    /// Connects the installer. Call this before the app starts.
    pub fn new() -> Self {
        let (windows, receiver) = unbounded();
        let (sender, inputs) = mpsc::channel();
        *shared() = Some(Shared {
            windows: Some(receiver),
            inputs: Some(sender),
            ..Shared::default()
        });
        Self {
            windows,
            inputs,
            shown: None,
            revisions: HashMap::new(),
        }
    }

    /// Sets a picture. `mime_type` is that of its bytes, such as `image/png`.
    pub fn set_image(&self, number: u32, mime_type: &str, bytes: &[u8]) {
        let uri = format!("data:{mime_type};base64,{}", STANDARD.encode(bytes));
        if let Some(shared) = shared().as_mut() {
            shared.images.insert(number, uri);
        }
    }

    /// Sets the theme of the author, as JSON. Call this before the first window.
    pub fn set_theme(&self, theme: &str) {
        if let Some(shared) = shared().as_mut() {
            shared.theme = Some(theme.to_owned());
        }
    }

    /// Whether the windows are gone for good, and nothing comes from them any more.
    pub fn is_over(&self) -> bool {
        shared().is_none()
    }

    /// What went wrong with the windows since the last call.
    pub fn take_problem(&self) -> Option<String> {
        shared().as_mut()?.problem.take()
    }

    /// Sets what finds the windows of the system, so that their handles are known.
    pub fn set_find(&self, find: Find) {
        if let Some(shared) = shared().as_mut() {
            shared.find = Some(find);
        }
    }

    /// The handle of the window of a form, once it is there.
    pub fn handle(&self, form: setup_forms::Id) -> Option<isize> {
        shared().as_ref()?.handles.get(&form.0).copied()
    }

    /// Shows the windows as they are now.
    pub fn show(
        &mut self,
        tree: &Tree,
        dpi: u32,
        appearance: Appearance,
        decode: rich_text::Decode<'_>,
    ) {
        if let Some(shared) = shared().as_mut() {
            shared.dpi = dpi;
        }
        self.send_documents(tree, decode);
        let windows = Windows::new(tree, dpi, appearance);
        if self.shown.as_ref() != Some(&windows) {
            self.shown = Some(windows.clone());
            // The app is gone only when the process ends.
            let _ = self.windows.unbounded_send(windows);
        }
    }

    /// Long texts do not travel with each change of the windows.
    fn send_documents(&mut self, tree: &Tree, decode: rich_text::Decode<'_>) {
        for form in tree.forms() {
            let mut rest = vec![*form];
            while let Some(id) = rest.pop() {
                let Some(control) = tree.get(id) else {
                    continue;
                };
                rest.extend(&control.children);
                let Data::Edit { rtf, revision, .. } = &control.data else {
                    continue;
                };
                if control.kind != setup_forms::Kind::RichText
                    || self.revisions.insert(id.0, *revision) == Some(*revision)
                {
                    continue;
                }
                let paragraphs = match rtf {
                    Some(document) => rich_text::read_document(document, decode),
                    None => rich_text::read_text(&control.text),
                };
                if let Some(shared) = shared().as_mut() {
                    let paragraphs = paragraphs.into_iter().map(Into::into).collect();
                    shared.documents.insert(id.0, paragraphs);
                }
            }
        }
    }

    /// Waits for what the user does next, or for `time` to pass.
    pub fn wait(&self, time: Option<std::time::Duration>) -> Option<Input> {
        match time {
            Some(time) => self.inputs.recv_timeout(time).ok(),
            None => self.inputs.recv().ok(),
        }
    }
}

/// Tells the installer that there are no windows any more. It hears nothing of the user from now on.
pub fn close() {
    *shared() = None;
}

impl Default for Remote {
    fn default() -> Self {
        Self::new()
    }
}

/// Leaves the keys to [`press`]. The windows do not tell of them any more.
pub fn hear_all_keys() {
    if let Some(shared) = shared().as_mut() {
        shared.hears_all_keys = true;
    }
}

/// Tells the installer of a key of a window of the system. `input` makes the event for its form. Returns whether the
/// window is that of a form.
pub fn press(window: isize, input: impl FnOnce(setup_forms::Id) -> Input) -> bool {
    let form = shared().as_ref().and_then(|shared| {
        let mut handles = shared.handles.iter();
        handles
            .find(|(_, handle)| **handle == window)
            .map(|(form, _)| *form)
    });
    if let Some(form) = form {
        let input = input(setup_forms::Id(form));
        if let Some(shared) = shared().as_mut() {
            match &input {
                Input::KeyDown(_, key) => (shared.last_key, shared.last_letter) = (key.code, None),
                Input::Type(_, letter) => shared.last_letter = Some(letter.clone()),
                _ => {}
            }
        }
        send(input);
    }
    form.is_some()
}

/// The exports of `setup-native`.
#[native_module("setup-native")]
pub fn native(registry: &mut Registry) {
    registry.module::<Installer>();
}

/// The installer behind the windows.
#[module]
pub struct Installer;

fn send(input: Input) {
    if let Some(sender) = shared().as_ref().and_then(|shared| shared.inputs.clone()) {
        // The installer no longer listens while it ends.
        let _ = sender.send(input);
    }
}

/// Points as the pixels that the installer counts in.
#[allow(clippy::cast_possible_truncation, reason = "no screen is that large")]
fn pixels(points: f64) -> i32 {
    let dpi = shared().as_ref().map_or(96, |shared| shared.dpi.max(1));
    (points * f64::from(dpi) / 96.0).round() as i32
}

#[module]
impl Installer {
    /// Calls `listener` with the windows now and after each change, until the returned function is
    /// called.
    pub fn watch(#[args(windows)] listener: Callback<Windows>, _cx: &mut ModuleCx) -> Stop {
        #[cfg(feature = "preview")]
        preview::start();
        let receiver = shared().as_mut().and_then(|shared| shared.windows.take());
        let task = spawn(async move {
            let Some(mut receiver) = receiver else {
                return;
            };
            while let Some(windows) = receiver.next().await {
                listener.post(windows);
            }
        });
        Stop::new(move || drop(task))
    }

    /// The address of a picture, or null while there is none.
    pub fn image(number: u32) -> Option<String> {
        shared().as_ref()?.images.get(&number).cloned()
    }

    /// The theme of the installer's author, as JSON, or null while there is none.
    pub fn theme() -> Option<String> {
        shared().as_ref()?.theme.clone()
    }

    /// The windows could not take the theme of the author, and keep their own.
    pub fn refuse_theme(reason: String) {
        if let Some(shared) = shared().as_mut() {
            shared.problem = Some(format!("The theme is not used: {reason}"));
        }
    }

    /// The paragraphs of a long text.
    pub fn document(id: u32) -> Vec<ParagraphView> {
        let shared = shared();
        let documents = shared.as_ref().map(|shared| &shared.documents);
        let document = documents.and_then(|documents| documents.get(&id));
        document.cloned().unwrap_or_default()
    }

    /// A control was pressed.
    pub fn click(id: u32) {
        send(Input::Click(setup_forms::Id(id)));
    }

    /// A control was double-clicked.
    pub fn double_click(id: u32) {
        send(Input::DoubleClick(setup_forms::Id(id)));
    }

    /// The user changed a text.
    pub fn change_text(id: u32, text: String) {
        send(Input::Change(setup_forms::Id(id), text));
    }

    /// The user selected an item.
    pub fn select(id: u32, index: u32) {
        send(Input::Select(setup_forms::Id(id), index as usize));
    }

    /// The user selected some items.
    pub fn select_many(id: u32, indexes: Vec<u32>) {
        let indexes = indexes.into_iter().map(|index| index as usize).collect();
        send(Input::SelectMany(setup_forms::Id(id), indexes));
    }

    /// The user pressed the box of an item.
    pub fn toggle(id: u32, index: u32) {
        send(Input::Toggle(setup_forms::Id(id), index as usize));
    }

    /// The user opened or closed a folder.
    pub fn expand(id: u32, index: u32, is_open: bool) {
        send(Input::Expand(setup_forms::Id(id), index as usize, is_open));
    }

    /// The user started or canceled editing a folder name.
    pub fn edit_folder(id: u32, index: u32, editing: bool) {
        send(Input::EditFolder(
            setup_forms::Id(id),
            index as usize,
            editing,
        ));
    }

    /// The user gave a folder a name.
    pub fn rename(id: u32, index: u32, name: String) {
        send(Input::Rename(setup_forms::Id(id), index as usize, name));
    }

    /// The user pressed a link in a label.
    pub fn open_link(id: u32, link: String) {
        send(Input::Link(setup_forms::Id(id), link));
    }

    /// A control got the keyboard.
    pub fn focused(id: u32) {
        send(Input::Focus(setup_forms::Id(id)));
    }

    /// The user selected letters: the place of the first one, and how many.
    pub fn select_text(id: u32, start: u32, length: u32) {
        send(Input::Selection(
            setup_forms::Id(id),
            start as usize,
            length as usize,
        ));
    }

    /// A key went down in a control, or came up: its number in Windows, and what was held as bits.
    pub fn key(id: u32, is_down: bool, code: u16, held: u16) {
        if shared()
            .as_ref()
            .is_some_and(|shared| shared.hears_all_keys)
        {
            return;
        }
        let held = Held(bits(held));
        let (id, key) = (
            setup_forms::Id(id),
            Key {
                code,
                held,
                waits: false,
            },
        );
        send(match is_down {
            true => Input::KeyDown(id, key),
            false => Input::KeyUp(id, key),
        });
    }

    /// Letters were typed into a control, whose text is about to change. `is_field` tells a field from a list.
    pub fn letters(id: u32, letters: String, is_field: bool) {
        const DELETE: u16 = 46;
        if let Some(shared) = shared().as_mut()
            && shared.hears_all_keys
        {
            // The system told of these already, and before the text changed, which NSH does not do in Windows. What is
            // left are those of an input method. NSH also has a letter for the Delete key, unlike Windows.
            let is_told = shared.last_letter.take().as_ref() == Some(&letters);
            if !is_field || is_told || letters == "\u{8}" && shared.last_key == DELETE {
                return;
            }
        }
        send(Input::Type(setup_forms::Id(id), letters));
    }

    /// A button of the mouse went down or came up above a control, or the mouse moved: the place in points.
    pub fn mouse(id: u32, action: MouseAction, button: u16, held: u16, x: f64, y: f64) {
        let mouse = Mouse {
            button: bits(button),
            held: Held(bits(held)),
            x: pixels(x),
            y: pixels(y),
        };
        let id = setup_forms::Id(id);
        send(match action {
            MouseAction::Down => Input::MouseDown(id, mouse),
            MouseAction::Up => Input::MouseUp(id, mouse),
            MouseAction::Move => Input::MouseMove(id, mouse),
        });
    }

    /// The list of a box opens.
    pub fn opens(id: u32) {
        send(Input::Open(setup_forms::Id(id)));
    }

    /// Looks for the new window of a form by the title that it has until then, and gives it its own. Returns whether the
    /// search is over.
    pub fn opened(form: u32, new_title: String, title: String) -> bool {
        let Some(find) = shared().as_ref().and_then(|shared| shared.find) else {
            return true;
        };
        // Windows may ask the window for its title, so nothing is locked here.
        let handle = find(setup_forms::Id(form), &new_title, &title);
        if let (Some(handle), Some(shared)) = (handle, shared().as_mut()) {
            shared.handles.insert(form, handle);
        }
        handle.is_some()
    }

    /// The window of a form is gone.
    pub fn gone(form: u32) {
        if let Some(shared) = shared().as_mut() {
            shared.handles.remove(&form);
        }
    }

    /// A window came to the front, or something else did.
    pub fn activate(form: u32, is_active: bool) {
        send(Input::Activate(setup_forms::Id(form), is_active));
    }

    /// The user moved a window, to a place on the screen in points.
    pub fn move_to(form: u32, x: f64, y: f64) {
        send(Input::Move(setup_forms::Id(form), pixels(x), pixels(y)));
    }

    /// The user gave a window another size inside, in points.
    pub fn resize(form: u32, width: f64, height: f64) {
        send(Input::Resize(
            setup_forms::Id(form),
            pixels(width),
            pixels(height),
        ));
    }

    /// The user pressed the close button of a window.
    pub fn close(form: u32) {
        send(Input::Close(setup_forms::Id(form)));
    }
}
