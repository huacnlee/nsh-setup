// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The parts of Windows that the programs in an installer use, with safe functions.
//!
//! The crate is empty on other systems.

#![cfg(windows)]

pub mod dialogs;
pub mod error;
pub mod files;
pub mod fonts;
pub mod icons;
pub mod ini;
pub mod messages;
pub mod phases;
pub mod process;
pub mod registry;
pub mod restart_manager;
pub mod security;
pub mod shell;
pub mod system;
pub mod temp;
pub mod text;

pub use error::{Code, Result};
