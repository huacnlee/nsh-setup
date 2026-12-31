// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The program that installs an app. A copy of it uninstalls the app, and another one registers files after a restart.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod screen;
#[cfg(all(windows, feature = "testing"))]
mod scripted;
#[cfg(windows)]
mod start;
#[cfg(all(windows, feature = "testing"))]
mod steps;

#[cfg(windows)]
fn main() {
    std::process::exit(start::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Setup runs on Windows only.");
    std::process::exit(1);
}
