// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The stateless parts of the Inno Setup script language.
//!
//! The compiler and the installer share these: how text and constants are scanned, how `Check`, `Components` and
//! similar expressions are evaluated, how numbers and Windows versions are written, and the texts of messages.

pub mod color;
pub mod constants;
pub mod expression;
pub mod format;
pub mod message_ids;
pub mod messages;
pub mod number;
pub mod params;
pub mod text;
pub mod version;
