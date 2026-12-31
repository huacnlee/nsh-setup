// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Where the .NET Framework is.

use setup_win::registry::{Access, Key, Root, View, key_exists};

use crate::{Result, app::App, messages::Messages, path};

const FRAMEWORK: &str = r"SOFTWARE\Microsoft\.NETFramework";
const VERSIONS: [(&str, &str); 3] = [
    ("4.0", "v4.0.30319"),
    ("2.0", "v2.0.50727"),
    ("1.1", "v1.1.4322"),
];

/// The directory with all versions.
pub fn directory(view: View, messages: &Messages) -> Result<String> {
    Key::open(view, Root::LOCAL_MACHINE, FRAMEWORK, Access::Read)
        .ok()
        .and_then(|key| key.string("InstallRoot"))
        .filter(|directory| !directory.is_empty())
        .ok_or_else(|| messages.internal_error(".NET Framework not found"))
}

/// The directory of a version, or of the newest one.
pub fn version_directory(view: View, version: Option<&str>, messages: &Messages) -> Result<String> {
    let root = directory(view, messages)?;
    VERSIONS
        .iter()
        .filter(|(name, _)| version.is_none_or(|version| version == *name))
        .find(|(name, _)| {
            let policy = format!(r"{FRAMEWORK}\Policy\v{name}");
            key_exists(view, Root::LOCAL_MACHINE, &policy)
        })
        .map(|(_, directory)| path::combine(&root, directory))
        .ok_or_else(|| {
            messages.internal_error(&match version {
                Some(version) => format!(".NET Framework version {version} not found"),
                None => ".NET Framework not found".to_owned(),
            })
        })
}

impl App {
    /// Puts an assembly into the global assembly cache.
    pub fn install_assembly(&mut self, path: &str) -> Result<()> {
        let _ = path;
        Err("Installing assemblies into the .NET global assembly cache is not implemented".into())
    }

    /// Takes an assembly out of the global assembly cache.
    pub fn uninstall_assembly(&mut self, name: &str) -> Result<()> {
        let _ = name;
        Err("Uninstalling assemblies from the .NET global assembly cache is not implemented".into())
    }
}
