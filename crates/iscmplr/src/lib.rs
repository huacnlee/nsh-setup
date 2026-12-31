// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The compiler as `ISCmplr.dll`, for programs that call the compiler of Inno Setup directly.
//!
//! The DLL exports `ISDllCompileScriptW`, `ISDllCompileScript` and `ISDllGetVersion`. On other systems than Windows,
//! only the types in [`abi`] are available.

#![allow(non_snake_case, reason = "the file has to be named ISCmplr.dll")]

pub mod abi;
#[cfg(windows)]
mod compile;
#[cfg(windows)]
mod exports;
#[cfg(windows)]
pub use exports::{ISDllCompileScript, ISDllCompileScriptW, ISDllGetVersion};
