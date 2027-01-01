// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The parts of Windows that the programs in an installer use, with safe functions.
//!
//! The crate is empty on other systems.

#![cfg(windows)]

pub mod assembly;
pub mod browse;
pub mod canvas;
pub mod control_windows;
pub mod dialogs;
pub mod error;
pub mod files;
pub mod fonts;
pub mod http;
pub mod icons;
pub mod ini;
pub mod installer;
pub mod keys;
pub mod library;
pub mod messages;
pub mod mouse;
pub mod ole;
pub mod phases;
pub mod process;
pub mod registry;
pub mod restart_manager;
pub mod security;
pub mod seven_zip;
pub mod shell;
pub mod spawn;
pub mod system;
pub mod temp;
pub mod text;
pub mod timers;
pub mod window_procedures;

pub use error::{Code, Result};

/// The path of a library of Windows, so that none in another directory is loaded.
fn path_in_system(name: &str) -> String {
    format!(
        r"{}\{name}",
        system::system_directory().trim_end_matches('\\')
    )
}
