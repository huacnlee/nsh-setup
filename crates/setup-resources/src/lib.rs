//! Resources for the Windows programs in this workspace, for use in their build scripts.
//!
//! It writes the `.res` format itself, so that the programs can be linked on any system.

use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_RCDATA: u16 = 10;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;

/// Icons, as resources in a `.res` file.
#[derive(Clone, Copy, Debug)]
pub struct Icons(&'static [u8]);

/// The icon of an installer: `MAINICON`.
pub const MAIN_ICON: Icons = Icons(include_bytes!("../assets/Setup.icon.res"));
/// The icon of an installer in dark mode: `MAINICON_DARK`.
pub const MAIN_ICON_DARK: Icons = Icons(include_bytes!("../assets/Setup.icon.dark.res"));
/// The icons of the wizard's pages: `Z_GROUPICON` and `Z_UNINSTALLICON`.
pub const PAGE_ICONS: Icons = Icons(include_bytes!("../assets/Setup.images.res"));
/// The icons of the wizard's pages in dark mode, whose names end with `_DARK`.
pub const PAGE_ICONS_DARK: Icons = Icons(include_bytes!("../assets/Setup.images.dark.res"));

#[derive(Clone, Debug, Eq, PartialEq)]
enum Id {
    Number(u16),
    Name(Vec<u16>),
}

/// The resources of a program.
#[derive(Clone, Debug, Default)]
pub struct Resources {
    out: Vec<u8>,
    icons: u16,
}

impl Resources {
    /// Starts without resources.
    #[must_use]
    pub fn new() -> Self {
        let mut resources = Self::default();
        // The file starts with an empty resource, which tells it from the format of 16-bit Windows.
        resources.add(&Id::Number(0), &Id::Number(0), 0, &[]);
        resources
    }

    fn add(&mut self, type_id: &Id, name: &Id, language: u16, data: &[u8]) {
        let mut ids = Vec::new();
        for id in [type_id, name] {
            match id {
                Id::Number(number) => ids.extend([0xffff, *number]),
                Id::Name(units) => ids.extend(units.iter().copied().chain([0])),
            }
        }
        let mut header: Vec<u8> = ids.into_iter().flat_map(u16::to_le_bytes).collect();
        header.resize(header.len().next_multiple_of(4), 0);
        // The version of the data, memory flags, the language, a version and characteristics.
        header.extend([0; 6]);
        header.extend(language.to_le_bytes());
        header.extend([0; 8]);
        self.out.extend((data.len() as u32).to_le_bytes());
        self.out.extend((header.len() as u32 + 8).to_le_bytes());
        self.out.extend(header);
        self.out.extend(data);
        self.out.resize(self.out.len().next_multiple_of(4), 0);
    }

    /// Adds icons. Their images get numbers that are not in use yet.
    #[must_use]
    pub fn icons(mut self, icons: Icons) -> Self {
        let first = self.icons;
        for (type_id, name, language, data) in read(icons.0) {
            match (type_id, name) {
                (Id::Number(RT_ICON), Id::Number(number)) => {
                    self.icons = self.icons.max(first + number);
                    self.add(
                        &Id::Number(RT_ICON),
                        &Id::Number(first + number),
                        language,
                        data,
                    );
                }
                (Id::Number(RT_GROUP_ICON), name) => {
                    let mut group = data.to_vec();
                    for entry in group[6..].as_chunks_mut::<14>().0 {
                        let number = first + u16::from_le_bytes([entry[12], entry[13]]);
                        entry[12..].copy_from_slice(&number.to_le_bytes());
                    }
                    self.add(&Id::Number(RT_GROUP_ICON), &name, language, &group);
                }
                _ => {}
            }
        }
        self
    }

    /// Adds data that the program finds by its number.
    #[must_use]
    pub fn data(mut self, number: u16, data: &[u8]) -> Self {
        self.add(&Id::Number(RT_RCDATA), &Id::Number(number), 0, data);
        self
    }

    /// Adds the version of the program. The compiler replaces the rest of what it says.
    #[must_use]
    pub fn version(self, version: [u16; 4]) -> Self {
        self.version_with_texts(version, &[])
    }

    /// Adds the version of the program, and texts such as its `ProductName`.
    #[must_use]
    pub fn version_with_texts(mut self, version: [u16; 4], texts: &[(&str, &str)]) -> Self {
        let mut fixed = Vec::new();
        fixed.extend([0xfeef_04bd_u32, 0x0001_0000]);
        let [major, minor, build, revision] = version.map(u32::from);
        fixed.extend([
            major << 16 | minor,
            build << 16 | revision,
            0,
            0,
            0x3f,
            0,
            0x0004_0004,
            1,
            0,
            0,
            0,
        ]);
        let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
        let mut children = Vec::new();
        if !texts.is_empty() {
            let texts: Vec<Vec<u8>> = texts
                .iter()
                .map(|(name, text)| {
                    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    let bytes: Vec<u8> = units.iter().copied().flat_map(u16::to_le_bytes).collect();
                    version_block(name, units.len() as u16, true, &bytes, &[])
                })
                .collect();
            // American English, in Unicode.
            let table = version_block("040904b0", 0, true, &[], &texts);
            children.push(version_block("StringFileInfo", 0, true, &[], &[table]));
            let translation =
                version_block("Translation", 4, false, &[0x09, 0x04, 0xb0, 0x04], &[]);
            children.push(version_block("VarFileInfo", 0, true, &[], &[translation]));
        }
        let data = version_block(
            "VS_VERSION_INFO",
            fixed.len() as u16,
            false,
            &fixed,
            &children,
        );
        self.add(&Id::Number(RT_VERSION), &Id::Number(1), 0, &data);
        self
    }

    /// Adds a manifest.
    #[must_use]
    pub fn manifest(mut self, manifest: &str) -> Self {
        self.add(
            &Id::Number(RT_MANIFEST),
            &Id::Number(1),
            1033,
            manifest.as_bytes(),
        );
        self
    }

    /// Links the resources into the programs of the package whose build script calls this, when the target is Windows.
    ///
    /// # Panics
    ///
    /// Panics outside of a build script.
    pub fn link(self) {
        self.link_into("bins");
    }

    /// Links the resources into the DLL of the package whose build script calls this, when the target is Windows.
    ///
    /// # Panics
    ///
    /// Panics outside of a build script.
    pub fn link_library(self) {
        self.link_into("cdylib");
    }

    fn link_into(self, kind: &str) {
        if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
            return;
        }
        let file = PathBuf::from(env::var("OUT_DIR").expect("a build script")).join("program.res");
        fs::write(&file, self.out).expect("the output directory is writable");
        println!("cargo::rustc-link-arg-{kind}={}", file.display());
        println!("cargo::rustc-link-arg-{kind}=/MANIFEST:NO");
        println!("cargo::rerun-if-changed=build.rs");
    }
}

/// Builds a block of version information: its lengths, its name, its value, and the blocks in it.
fn version_block(
    name: &str,
    value_len: u16,
    is_text: bool,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut data = vec![0; 2];
    data.extend(value_len.to_le_bytes());
    data.extend(u16::from(is_text).to_le_bytes());
    data.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    data.resize(data.len().next_multiple_of(4), 0);
    data.extend(value);
    for child in children {
        data.resize(data.len().next_multiple_of(4), 0);
        data.extend(child);
    }
    let len = data.len() as u16;
    data[..2].copy_from_slice(&len.to_le_bytes());
    data
}

/// Reads a `.res` file that comes with this package.
fn read(data: &'static [u8]) -> Vec<(Id, Id, u16, &'static [u8])> {
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let u32_at = |at: usize| {
        u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize
    };
    let id = |at: &mut usize| {
        if u16_at(*at) == 0xffff {
            *at += 4;
            return Id::Number(u16_at(*at - 2));
        }
        let mut units = Vec::new();
        while u16_at(*at) != 0 {
            units.push(u16_at(*at));
            *at += 2;
        }
        *at += 2;
        Id::Name(units)
    };
    let mut entries = Vec::new();
    let mut start = 0;
    while start + 8 <= data.len() {
        let (size, header) = (u32_at(start), u32_at(start + 4));
        let mut at = start + 8;
        let (type_id, name) = (id(&mut at), id(&mut at));
        at = at.next_multiple_of(4);
        let content = &data[start + header..][..size];
        if size > 0 {
            entries.push((type_id, name, u16_at(at + 6), content));
        }
        start = (start + header + size).next_multiple_of(4);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_icons() {
        let resources = Resources::new().icons(PAGE_ICONS).icons(PAGE_ICONS_DARK);
        let found = read(Box::leak(resources.out.into_boxed_slice()));
        let numbers: Vec<u16> = found
            .iter()
            .filter_map(|(type_id, name, ..)| match (type_id, name) {
                (Id::Number(RT_ICON), Id::Number(number)) => Some(*number),
                _ => None,
            })
            .collect();
        assert_eq!(numbers, (1..=12).collect::<Vec<_>>());
        let name = |name: &str| Id::Name(name.encode_utf16().collect());
        let group = found
            .iter()
            .find(|(_, found, ..)| *found == name("Z_UNINSTALLICON_DARK"))
            .unwrap();
        assert_eq!(group.3[6 + 12], 10);
    }

    #[test]
    fn sizes_the_version() {
        let resources = Resources::new().version([1, 2, 3, 4]);
        let found = read(Box::leak(resources.out.into_boxed_slice()));
        assert_eq!(found[0].3.len(), 92);
    }
}
