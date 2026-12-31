// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The formats of archives that the libraries of 7-Zip know.

use std::collections::HashMap;

/// The formats by the extensions of their files.
#[derive(Clone, Debug)]
pub struct Formats(HashMap<String, u8>);

impl Default for Formats {
    fn default() -> Self {
        let formats = [
            (".7z", 0x07),
            (".zip", 0x01),
            (".gz", 0xef),
            (".bz2", 0x02),
            (".xz", 0x0c),
            (".zst", 0x0e),
            (".tar", 0xee),
            (".rar", 0x03),
            (".iso", 0xe7),
            (".msi", 0xe5),
            (".cab", 0x08),
            (".rpm", 0xeb),
            (".vhd", 0xdc),
            (".vhdx", 0xc4),
            (".vdi", 0xc9),
            (".vmdk", 0xc8),
            (".wim", 0xe6),
            (".dmg", 0xe4),
            (".001", 0xea),
        ];
        Self(
            formats
                .into_iter()
                .map(|(extension, format)| (extension.to_owned(), format))
                .collect(),
        )
    }
}

impl Formats {
    /// The number that 7-Zip has for the format of files with an extension, which starts with a period.
    pub fn get(&self, extension: &str) -> Option<u8> {
        self.0.get(&extension.to_lowercase()).copied()
    }

    /// Lets files with one extension have the format of those with another one. The error is the name of the wrong one.
    pub fn map(&mut self, extension: &str, like: &str) -> Result<(), &'static str> {
        if extension.chars().count() < 2 || !extension.starts_with('.') {
            return Err("DestExt");
        }
        let format = self.get(like).ok_or("SourceExt")?;
        self.0.insert(extension.to_lowercase(), format);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_extensions() {
        let mut formats = Formats::default();
        assert_eq!(formats.get(".ZIP"), Some(1));
        assert_eq!(formats.get(""), None);
        assert_eq!(formats.map(".Jar", ".zip"), Ok(()));
        assert_eq!(formats.get(".jar"), Some(1));
        assert_eq!(formats.map(".", ".zip"), Err("DestExt"));
        assert_eq!(formats.map("jar", ".zip"), Err("DestExt"));
        assert_eq!(formats.map(".x", ".y"), Err("SourceExt"));
    }
}
