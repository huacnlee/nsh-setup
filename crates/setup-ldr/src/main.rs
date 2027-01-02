// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The program in front of an installer: it asks whether to start, unpacks the Setup program into a temporary
//! directory, runs it, and cleans up after it.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod arguments;
#[cfg(windows)]
mod help;
#[cfg(windows)]
mod loader;
#[cfg(windows)]
mod system;

#[cfg(windows)]
fn main() {
    system::find_libraries_in_system_only();
    std::process::exit(loader::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("SetupLdr runs on Windows only.");
    std::process::exit(1);
}
