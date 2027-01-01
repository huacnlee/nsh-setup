// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Shows the windows of the engine with NSH.
//!
//! The engine works on a thread of its own, as NSH needs the first one. NSH starts when there is a window to show, so
//! an installation without one does not need it.

use std::{
    collections::HashMap,
    process::ExitCode,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use nsh_base::parts;
use nsh_platform_windows::{AppOptions, AppSource, Bundle, run_app, set_ui_sets};
use setup_engine::forms::Screen;
use setup_forms::{Data, Held, Id, Input, Key, Kind, Tree};
use setup_native::{Appearance, Remote};
use setup_win::{
    keys::{self, Heard},
    messages, system,
};

/// The TSX in `src`, compiled for the version of NSH that this program has.
static BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundle.nshc"));

/// Tells the first thread that there is a window.
struct Start;

/// The windows, as the engine sees them.
struct Windows {
    remote: Remote,
    start: Sender<Start>,
    is_started: bool,
    /// The windows that wait for another one, by the form that they wait for.
    held: HashMap<Id, isize>,
}

impl Windows {
    /// NSH holds the window behind a new one that has to be waited for. A window that was there before, as a script had
    /// asked for its handle, does not get that from NSH.
    fn hold_owners(&mut self, tree: &Tree) {
        let shown: Vec<Id> = tree
            .forms()
            .iter()
            .copied()
            .filter(|form| tree[*form].is_visible)
            .collect();
        let waits = |form: &Id| {
            matches!(
                tree[*form].data,
                Data::Form {
                    is_modal: true,
                    keeps_window: true,
                    ..
                }
            )
        };
        self.held.retain(|form, owner| {
            let stays = shown.contains(form) && waits(form);
            if !stays {
                // Before the window goes, so that Windows gives its place to this one.
                messages::release(*owner);
            }
            stays
        });
        for pair in shown.windows(2) {
            let [behind, form] = [pair[0], pair[1]];
            if waits(&form)
                && !self.held.contains_key(&form)
                && let Some(window) = self.remote.handle(form)
                && let Some(owner) = self.remote.handle(behind)
            {
                messages::hold(window, owner);
                self.held.insert(form, owner);
            }
        }
    }
}

impl Windows {
    /// Waits until Windows shows or hides those windows that a script may ask Windows about.
    fn wait_for_windows(&self, tree: &Tree) {
        const LIMIT: Duration = Duration::from_secs(2);
        let start = Instant::now();
        for form in tree.forms() {
            let Data::Form {
                keeps_window: true, ..
            } = tree[*form].data
            else {
                continue;
            };
            // A new window is waited for when the script asks for its handle.
            let Some(window) = self.remote.handle(*form) else {
                continue;
            };
            while messages::is_visible(window) != tree[*form].is_visible && start.elapsed() < LIMIT
            {
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

fn decode(code_page: u32, text: &[u8]) -> String {
    String::from_utf16_lossy(&system::decode(code_page, text))
}

impl Screen for Windows {
    fn show(&mut self, tree: &Tree, dpi: i32, is_dark: bool) {
        let appearance = match is_dark {
            true => Appearance::Dark,
            false => Appearance::Light,
        };
        let has_window = tree.forms().iter().any(|form| tree.has_window(*form));
        if !self.is_started && !has_window {
            return;
        }
        self.hold_owners(tree);
        note_menu_items(tree);
        note_hearers(tree);
        self.remote
            .show(tree, dpi.unsigned_abs(), appearance, &decode);
        if !self.is_started {
            self.is_started = true;
            // The first thread waits for it.
            let _ = self.start.send(Start);
        }
        self.wait_for_windows(tree);
    }

    fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        self.remote.wait(time)
    }

    fn handle(&mut self, form: Id) -> isize {
        // NSH may have to start first.
        const LIMIT: Duration = Duration::from_secs(20);
        let start = Instant::now();
        loop {
            if let Some(handle) = self.remote.handle(form) {
                return handle;
            }
            if start.elapsed() > LIMIT {
                return 0;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn answer_key(&mut self, form: Id, is_taken: bool) {
        if let Some(window) = self.remote.handle(form) {
            keys::answer(window, is_taken);
        }
    }

    fn set_image(&mut self, number: u32, png: &[u8]) {
        self.remote.set_image(number, "image/png", png);
    }

    fn set_theme(&mut self, theme: &str) {
        self.remote.set_theme(theme);
    }

    fn tells(&self, kind: Kind, event: &str) -> bool {
        // The keys are those of Windows, and so for all controls.
        matches!(event, "onkeydown" | "onkeyup" | "onkeypress") || setup_native::tells(kind, event)
    }
}

/// Runs the engine, and shows its windows. `work` returns the exit code of the program.
pub(crate) fn run(work: impl FnOnce(Box<dyn Screen>) -> i32 + Send + 'static) -> ! {
    // The stack of the first thread of the original.
    const STACK_SIZE: usize = 0x0040_0000;
    let (start, started): (_, Receiver<Start>) = channel();
    let remote = Remote::new();
    remote.set_find(find);
    let engine = thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            #[cfg(feature = "testing")]
            if let Some(steps) = crate::steps::Steps::from_environment() {
                std::process::exit(work(Box::new(steps)));
            }
            #[cfg(feature = "testing")]
            if let Some(windows) = crate::scripted::Windows::new() {
                std::process::exit(work(Box::new(windows)));
            }
            let code = work(Box::new(Windows {
                remote,
                start,
                is_started: false,
                held: HashMap::new(),
            }));
            // This also ends the first thread, which knows no end by itself.
            std::process::exit(code)
        });
    if engine.is_err() {
        std::process::exit(1);
    }
    if started.recv().is_ok() {
        // NSH only returns when it cannot start, which it says, or when Windows wants the program to end.
        let _ = show();
        setup_native::close();
    }
    // The engine ends the program.
    loop {
        thread::park();
    }
}

/// Writes what NSH logs to the file that `NSH_SETUP_TRACE` names.
#[cfg(feature = "testing")]
fn trace() {
    let file =
        std::env::var_os("NSH_SETUP_TRACE").and_then(|path| std::fs::File::create(path).ok());
    if let Some(file) = file {
        env_logger::Builder::from_default_env()
            .target(env_logger::Target::Pipe(Box::new(file)))
            .init();
    }
}

/// What the menus of the windows have at their ends.
static MENU_ITEMS: Mutex<Vec<(Id, String)>> = Mutex::new(Vec::new());

fn note_menu_items(tree: &Tree) {
    let item = |form: &Id| match &tree[*form].data {
        Data::Form { menu_item, .. } => menu_item.clone().map(|item| (*form, item)),
        _ => None,
    };
    if let Ok(mut items) = MENU_ITEMS.lock() {
        *items = tree.forms().iter().filter_map(item).collect();
    }
}

/// The forms whose scripts hear of keys.
static HEARERS: Mutex<Vec<Id>> = Mutex::new(Vec::new());

fn note_hearers(tree: &Tree) {
    fn hears(tree: &Tree, id: Id) -> bool {
        let control = &tree[id];
        control.look.hears.keys || control.children.iter().any(|child| hears(tree, *child))
    }
    if let Ok(mut hearers) = HEARERS.lock() {
        let forms = tree.forms().iter().copied();
        *hearers = forms.filter(|form| hears(tree, *form)).collect();
    }
}

/// Whether a control does something with a key before its letter comes, which a script can prevent: the space bar, and
/// the keys from Page Up to the arrows. With Alt they are for the window.
fn can_wait(form: Id, code: u16, held: u8) -> bool {
    (32..=40).contains(&code)
        && held & Held::ALT == 0
        && HEARERS.lock().is_ok_and(|hearers| hearers.contains(&form))
}

/// Finds a new window by its title, and gives it its own.
fn find(form: Id, title: &str, new: &str) -> Option<isize> {
    let window = messages::rename_window(title, new)?;
    if let Ok(items) = MENU_ITEMS.lock()
        && let Some((_, item)) = items.iter().find(|(own, _)| *own == form)
    {
        messages::add_menu_item(window, item);
    }
    // All windows belong to one thread, which is not this one of the program.
    keys::listen(window, hear);
    Some(window)
}

/// Tells the engine of a key, or of the item in the menu.
fn hear(window: isize, event: keys::Event) -> Heard {
    let mut waits = false;
    let is_ours = setup_native::press(window, |form| match event {
        keys::Event::Down(code, held) => {
            waits = can_wait(form, code, held);
            let key = Key {
                waits,
                ..key(code, held)
            };
            Input::KeyDown(form, key)
        }
        keys::Event::Up(code, held) => Input::KeyUp(form, key(code, held)),
        keys::Event::Menu => Input::Menu(form),
        keys::Event::Letter(unit) => Input::Type(form, String::from_utf16_lossy(&[unit])),
    });
    match is_ours {
        true if waits => Heard::Waits,
        true => Heard::Event,
        false => Heard::Nothing,
    }
}

fn key(code: u16, held: u8) -> Key {
    Key {
        code,
        held: Held(held),
        waits: false,
    }
}

fn show() -> ExitCode {
    setup_native::hear_all_keys();
    #[cfg(feature = "testing")]
    trace();
    // The controls that `src/ui` is made of.
    let base = [parts::core, parts::select, parts::tree];
    set_ui_sets(vec![
        nsh_base::registry_of(base),
        crate::controls::registry(),
        setup_native::registry(),
    ]);
    // SAFETY: the build script made the code, for the version of NSH that this program is linked with.
    let bundle = unsafe { Bundle::bytecode(BUNDLE.to_vec()) };
    let options = AppOptions {
        title: "Setup".to_owned(),
        app_id: "dev.nsh.setup".to_owned(),
        ..AppOptions::default()
    };
    run_app(AppSource::Bundle(bundle), options)
}
