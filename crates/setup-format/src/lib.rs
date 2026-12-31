// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What the compiler writes into an installer, and the installer reads.
//!
//! The format is internal: an installer only reads data that the compiler of the same version wrote. It is not the
//! format of Inno Setup.

pub mod chunk;
pub mod crypto;
pub mod data;
pub mod issig;
pub mod language;
pub mod model;
pub mod program;
