// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What an installer and an uninstaller do, without how they look.

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod applications;
#[cfg(windows)]
pub mod archive;
pub mod archive_formats;
#[cfg(windows)]
mod browse;
#[cfg(windows)]
pub mod code;
pub mod command_line;
#[cfg(windows)]
pub mod conditions;
#[cfg(windows)]
pub mod constants;
pub mod delphi;
#[cfg(windows)]
pub mod dotnet;
#[cfg(windows)]
pub mod download;
#[cfg(windows)]
mod drag;
pub mod error;
#[cfg(windows)]
mod events;
#[cfg(windows)]
pub mod extract;
#[cfg(windows)]
pub mod files;
#[cfg(windows)]
pub mod forms;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod log;
pub mod memo_lines;
pub mod messages;
pub mod path;
pub mod redirect;
#[cfg(windows)]
pub mod register_servers;
#[cfg(windows)]
pub mod run;
#[cfg(windows)]
pub mod setup;
pub mod string_list;
#[cfg(windows)]
pub mod system;
pub mod throttle;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod undo;
#[cfg(windows)]
pub mod uninstall;
pub mod uninstall_log;
pub mod uninstall_messages;
pub mod url;
#[cfg(windows)]
pub mod wizard;

pub use error::{Error, Result};
pub use setup_forms::check_list;

/// Whether this process has 64 bits.
pub const IS_64BIT: bool = cfg!(target_pointer_width = "64");

/// The version of Inno Setup whose installers this version writes and runs.
pub const VERSION: &str = "7.2.0";
