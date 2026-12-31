// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Shows the windows of the engine with NSH.
//!
//! The engine works on a thread of its own, as NSH needs the first one. NSH starts when there is a window to show, so
//! an installation without one does not need it.

use std::{
    process::ExitCode,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

use nsh_base::parts;
use nsh_platform_windows::{AppOptions, AppSource, Bundle, run_app, set_ui_sets};
use setup_engine::forms::Screen;
use setup_forms::{Input, Kind, Tree};
use setup_native::{Appearance, Remote};
use setup_win::system;

/// The TSX in `src`, compiled for the version of NSH that this program has.
static BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundle.nshc"));

/// Tells the first thread that there is a window.
struct Start;

/// The windows, as the engine sees them.
struct Windows {
    remote: Remote,
    start: Sender<Start>,
    is_started: bool,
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
        let has_window = tree.forms().iter().any(|form| tree[*form].is_visible);
        if !self.is_started && !has_window {
            return;
        }
        self.remote
            .show(tree, dpi.unsigned_abs(), appearance, &decode);
        if !self.is_started {
            self.is_started = true;
            // The first thread waits for it.
            let _ = self.start.send(Start);
        }
    }

    fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        self.remote.wait(time)
    }

    fn set_image(&mut self, number: u32, png: &[u8]) {
        self.remote.set_image(number, "image/png", png);
    }

    fn set_theme(&mut self, theme: &str) {
        self.remote.set_theme(theme);
    }

    fn tells(&self, kind: Kind, event: &str) -> bool {
        setup_native::tells(kind, event)
    }
}

/// Runs the engine, and shows its windows. `work` returns the exit code of the program.
pub(crate) fn run(work: impl FnOnce(Box<dyn Screen>) -> i32 + Send + 'static) -> ! {
    // The stack of the first thread of the original.
    const STACK_SIZE: usize = 0x0040_0000;
    let (start, started): (_, Receiver<Start>) = channel();
    let remote = Remote::new();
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

fn show() -> ExitCode {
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
