// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Compiles Inno Setup scripts into installers.

mod compile;
mod compiler;
mod compress;
mod encoding;
mod entries;
mod error;
mod files;
mod images;
mod languages;
mod output;
mod path;
mod pe;
mod script;
mod settings;
mod setup_section;
mod sign;
mod style;
mod theme;

pub use compile::{Options, Outcome, compile};
pub use compiler::{Host, IncludedFile, Progress};
pub use encoding::decode_script_file;
pub use error::{CompileError, Position};
pub use settings::SignTool;
