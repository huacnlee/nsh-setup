// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Changes to Windows programs: their resources, and the fields of their headers.

use std::collections::BTreeMap;

pub(crate) const RT_ICON: Id = Id::Number(3);
pub(crate) const RT_RCDATA: Id = Id::Number(10);
pub(crate) const RT_GROUP_ICON: Id = Id::Number(14);
pub(crate) const RT_VERSION: Id = Id::Number(16);

/// US English, which icons are stored in.
const EN_US: u16 = 1033;

const RESOURCE_TABLE: usize = 2;
const CERTIFICATE_TABLE: usize = 4;
const RELOCATION_TABLE: usize = 5;

const MALFORMED: &str = "The program is not a valid Windows executable";

/// A resource type or name. Names come before numbers, in the order that Windows requires.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Id {
    /// A name, in upper case.
    Name(Vec<u16>),
    Number(u16),
}

impl Id {
    pub(crate) fn name(name: &str) -> Self {
        Self::Name(name.to_ascii_uppercase().encode_utf16().collect())
    }
}

/// The resources of a program, by type, name and language.
pub(crate) type Resources = BTreeMap<(Id, Id, u16), Vec<u8>>;

/// Little-endian fields at checked offsets.
trait Bytes {
    fn bytes(&self, at: usize, len: usize) -> Option<&[u8]>;

    fn u16_at(&self, at: usize) -> Option<u16> {
        self.bytes(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        self.bytes(at, 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

impl Bytes for [u8] {
    fn bytes(&self, at: usize, len: usize) -> Option<&[u8]> {
        self.get(at..at.checked_add(len)?)
    }
}

fn put16(data: &mut [u8], at: usize, value: u16) {
    data[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy, Debug)]
struct Section {
    /// Where the header of the section is.
    header: usize,
    virtual_size: u32,
    address: u32,
    raw_size: u32,
    raw_offset: u32,
}

/// Where the parts of a program are. Every offset is within the file.
struct Layout {
    optional: usize,
    /// Where the data directories start.
    directories: usize,
    directory_count: usize,
    section_alignment: u32,
    file_alignment: u32,
    machine: u16,
    sections: Vec<Section>,
}

impl Layout {
    fn read(data: &[u8]) -> Option<Self> {
        if !data.starts_with(b"MZ") {
            return None;
        }
        let pe = data.u32_at(0x3c)? as usize;
        if data.bytes(pe, 4)? != b"PE\0\0" {
            return None;
        }
        let optional = pe + 24;
        let optional_size = usize::from(data.u16_at(pe + 20)?);
        let directories = match data.u16_at(optional)? {
            0x10b => optional + 96,
            0x20b => optional + 112,
            _ => return None,
        };
        let directory_count = data.u32_at(directories - 4)? as usize;
        data.bytes(directories, directory_count.checked_mul(8)?)?;
        let sections = (0..usize::from(data.u16_at(pe + 6)?)).map(|index| {
            let header = optional + optional_size + index * 40;
            data.bytes(header, 40)?;
            let section = Section {
                header,
                virtual_size: data.u32_at(header + 8)?,
                address: data.u32_at(header + 12)?,
                raw_size: data.u32_at(header + 16)?,
                raw_offset: data.u32_at(header + 20)?,
            };
            data.bytes(section.raw_offset as usize, section.raw_size as usize)?;
            Some(section)
        });
        let layout = Self {
            optional,
            directories,
            directory_count,
            section_alignment: data.u32_at(optional + 32)?,
            file_alignment: data.u32_at(optional + 36)?,
            machine: data.u16_at(pe + 4)?,
            sections: sections.collect::<Option<_>>()?,
        };
        let aligned =
            layout.section_alignment.is_power_of_two() && layout.file_alignment.is_power_of_two();
        aligned.then_some(layout)
    }

    /// The address and size of a data directory.
    fn directory(&self, data: &[u8], index: usize) -> Option<(u32, u32)> {
        if index >= self.directory_count {
            return None;
        }
        let at = self.directories + index * 8;
        Some((data.u32_at(at)?, data.u32_at(at + 4)?))
    }

    fn resource_section(&self, data: &[u8]) -> Option<usize> {
        let (address, _) = self.directory(data, RESOURCE_TABLE)?;
        self.sections
            .iter()
            .position(|section| section.address == address && address != 0)
    }
}

fn align(value: u32, alignment: u32) -> Option<u32> {
    value.checked_next_multiple_of(alignment)
}

/// An entry of a resource directory.
enum Child {
    Directory(usize),
    Leaf(usize),
}

impl Child {
    fn directory(self) -> Option<usize> {
        match self {
            Self::Directory(at) => Some(at),
            Self::Leaf(_) => None,
        }
    }
}

/// Reads a resource directory.
fn entries(tree: &[u8], directory: usize) -> Option<Vec<(Id, Child)>> {
    const HIGH_BIT: u32 = 1 << 31;
    let count =
        usize::from(tree.u16_at(directory + 12)?) + usize::from(tree.u16_at(directory + 14)?);
    let entry = |index: usize| {
        let at = directory + 16 + index * 8;
        let (id, child) = (tree.u32_at(at)?, tree.u32_at(at + 4)?);
        let id = if id & HIGH_BIT == 0 {
            Id::Number(u16::try_from(id).ok()?)
        } else {
            let at = (id & !HIGH_BIT) as usize;
            let len = usize::from(tree.u16_at(at)?);
            let units = (0..len).map(|index| tree.u16_at(at + 2 + index * 2));
            Id::Name(units.collect::<Option<_>>()?)
        };
        let at = (child & !HIGH_BIT) as usize;
        Some((
            id,
            if child & HIGH_BIT == 0 {
                Child::Leaf(at)
            } else {
                Child::Directory(at)
            },
        ))
    };
    (0..count).map(entry).collect()
}

/// Calls `handle` with each resource: its type, name and language, and where its data is in the file.
fn for_each_resource(
    data: &[u8],
    mut handle: impl FnMut(Id, Id, u16, std::ops::Range<usize>),
) -> Option<()> {
    let layout = Layout::read(data)?;
    let section = layout.sections[layout.resource_section(data)?];
    let start = section.raw_offset as usize;
    let tree = data.bytes(start, section.raw_size as usize)?;
    for (type_id, child) in entries(tree, 0)? {
        for (name, child) in entries(tree, child.directory()?)? {
            for (language, child) in entries(tree, child.directory()?)? {
                let (Id::Number(language), Child::Leaf(leaf)) = (language, child) else {
                    return None;
                };
                let at = tree.u32_at(leaf)?.checked_sub(section.address)? as usize;
                let len = tree.u32_at(leaf + 4)? as usize;
                tree.bytes(at, len)?;
                handle(
                    type_id.clone(),
                    name.clone(),
                    language,
                    start + at..start + at + len,
                );
            }
        }
    }
    Some(())
}

/// Reads the resources of a program.
pub(crate) fn resources(data: &[u8]) -> Result<Resources, &'static str> {
    let mut resources = Resources::new();
    for_each_resource(data, |type_id, name, language, range| {
        resources.insert((type_id, name, language), data[range].to_vec());
    })
    .ok_or(MALFORMED)?;
    Ok(resources)
}

/// Where the data of a resource is in the file.
pub(crate) fn resource_offset(data: &[u8], type_id: &Id, name: &Id) -> Option<usize> {
    let mut found = None;
    for_each_resource(data, |known_type, known_name, _, range| {
        if (&known_type, &known_name) == (type_id, name) {
            found = Some(range.start);
        }
    })?;
    found
}

/// Replaces the resources of a program that is not signed.
pub(crate) fn set_resources(data: &[u8], resources: &Resources) -> Result<Vec<u8>, &'static str> {
    replace_resources(data, resources).ok_or(MALFORMED)
}

fn replace_resources(data: &[u8], resources: &Resources) -> Option<Vec<u8>> {
    let layout = Layout::read(data)?;
    let index = layout.resource_section(data)?;
    let old = layout.sections[index];
    let content = resource_section(resources, old.address)?;

    // The sections that follow move. Only that of the relocations can, as nothing refers to its address.
    let following = &layout.sections[index + 1..];
    let relocations = layout
        .directory(data, RELOCATION_TABLE)
        .map_or(0, |(address, _)| address);
    if following
        .iter()
        .any(|section| section.address != relocations)
    {
        return None;
    }
    let mut result = data[..old.raw_offset as usize].to_vec();
    let mut address = old.address;
    let mut end = 0;
    let mut place = |result: &mut Vec<u8>, header: usize, content: &[u8]| {
        let size = u32::try_from(content.len()).ok()?;
        let raw_offset = u32::try_from(result.len()).ok()?;
        result.extend_from_slice(content);
        result.resize(
            align(u32::try_from(result.len()).ok()?, layout.file_alignment)? as usize,
            0,
        );
        put32(result, header + 8, size);
        put32(result, header + 12, address);
        let raw_size = u32::try_from(result.len()).ok()? - raw_offset;
        put32(result, header + 16, raw_size);
        put32(result, header + 20, raw_offset);
        let placed = address;
        address = align(address.checked_add(size)?, layout.section_alignment)?;
        end = address;
        Some(placed)
    };
    place(&mut result, old.header, &content)?;
    for section in following {
        let len = section.virtual_size.min(section.raw_size) as usize;
        let content = data.bytes(section.raw_offset as usize, len)?;
        let placed = place(&mut result, section.header, content)?;
        put32(
            &mut result,
            layout.directories + RELOCATION_TABLE * 8,
            placed,
        );
    }
    put32(
        &mut result,
        layout.directories + RESOURCE_TABLE * 8 + 4,
        u32::try_from(content.len()).ok()?,
    );
    // The sizes of the initialized data and of the image.
    let initialized = result.u32_at(layout.optional + 8)?;
    let grown = i64::try_from(result.len()).ok()? - i64::try_from(data.len()).ok()?;
    put32(
        &mut result,
        layout.optional + 8,
        u32::try_from(i64::from(initialized) + grown).ok()?,
    );
    put32(&mut result, layout.optional + 56, end);
    // The checksum is optional, and no longer right.
    put32(&mut result, layout.optional + 64, 0);
    Some(result)
}

/// Lays out resources for a section at an address: the directories, the names, the data entries and the data.
fn resource_section(resources: &Resources, address: u32) -> Option<Vec<u8>> {
    type Tree<'a> = BTreeMap<&'a Id, BTreeMap<&'a Id, BTreeMap<u16, &'a [u8]>>>;
    let mut tree = Tree::new();
    for ((type_id, name, language), data) in resources {
        tree.entry(type_id)
            .or_default()
            .entry(name)
            .or_default()
            .insert(*language, data);
    }

    let directory_size = |count: usize| 16 + count * 8;
    let names = tree.values().flat_map(BTreeMap::values);
    let directories = directory_size(tree.len())
        + tree
            .values()
            .map(|names| directory_size(names.len()))
            .sum::<usize>()
        + names
            .clone()
            .map(|languages| directory_size(languages.len()))
            .sum::<usize>();
    let texts = tree.keys().chain(tree.values().flat_map(BTreeMap::keys));
    let texts: usize = texts
        .map(|id| {
            if let Id::Name(units) = id {
                2 + units.len() * 2
            } else {
                0
            }
        })
        .sum();
    let leaves_at = (directories + texts).next_multiple_of(4);
    let data_at = (leaves_at + resources.len() * 16).next_multiple_of(8);

    /// Writes directories front to back, and the parts that they refer to in regions of their own.
    struct Writer {
        out: Vec<u8>,
        next_directory: usize,
        next_text: usize,
        next_leaf: usize,
    }
    impl Writer {
        /// Starts a directory, and returns where its entries go.
        fn directory(&mut self, ids: impl Iterator<Item = bool> + Clone) -> usize {
            let at = self.next_directory;
            let named = ids.clone().filter(|is_name| *is_name).count();
            let count = ids.count();
            put16(&mut self.out, at + 12, named as u16);
            put16(&mut self.out, at + 14, (count - named) as u16);
            self.next_directory += 16 + count * 8;
            at + 16
        }

        fn id(&mut self, at: usize, id: &Id) {
            let value = match id {
                Id::Number(number) => u32::from(*number),
                Id::Name(units) => {
                    let text = self.next_text;
                    put16(&mut self.out, text, units.len() as u16);
                    for (index, unit) in units.iter().enumerate() {
                        put16(&mut self.out, text + 2 + index * 2, *unit);
                    }
                    self.next_text += 2 + units.len() * 2;
                    text as u32 | 1 << 31
                }
            };
            put32(&mut self.out, at, value);
        }
    }
    let is_name = |id: &Id| matches!(id, Id::Name(_));
    let mut writer = Writer {
        out: vec![0; data_at],
        next_directory: 0,
        next_text: directories,
        next_leaf: leaves_at,
    };
    // Each level is written whole before the next, so the directory of a child is known once it is reached.
    let mut type_entry = writer.directory(tree.keys().map(|id| is_name(id)));
    let mut name_entries = Vec::new();
    for (type_id, names) in &tree {
        let directory = writer.next_directory;
        writer.id(type_entry, type_id);
        put32(&mut writer.out, type_entry + 4, directory as u32 | 1 << 31);
        type_entry += 8;
        name_entries.push(writer.directory(names.keys().map(|id| is_name(id))));
    }
    for (names, mut name_entry) in tree.values().zip(name_entries) {
        for (name, languages) in names {
            let directory = writer.next_directory;
            writer.id(name_entry, name);
            put32(&mut writer.out, name_entry + 4, directory as u32 | 1 << 31);
            name_entry += 8;
            let mut language_entry = writer.directory(languages.keys().map(|_| false));
            for (language, data) in languages {
                let leaf = writer.next_leaf;
                writer.next_leaf += 16;
                put32(&mut writer.out, language_entry, u32::from(*language));
                put32(&mut writer.out, language_entry + 4, leaf as u32);
                language_entry += 8;
                let at = u32::try_from(writer.out.len()).ok()?;
                put32(&mut writer.out, leaf, address.checked_add(at)?);
                put32(&mut writer.out, leaf + 4, u32::try_from(data.len()).ok()?);
                writer.out.extend_from_slice(data);
                writer.out.resize(writer.out.len().next_multiple_of(8), 0);
            }
        }
    }
    Some(writer.out)
}

/// Sets the flags that say what a program is compatible with.
pub(crate) fn set_compatibility(
    data: &mut [u8],
    terminal_services: bool,
    dep: bool,
    aslr: bool,
) -> Result<(), &'static str> {
    const HIGH_ENTROPY: u16 = 0x20;
    const DYNAMIC_BASE: u16 = 0x40;
    const NX_COMPATIBLE: u16 = 0x100;
    const TERMINAL_SERVER_AWARE: u16 = 0x8000;
    const MACHINE_X64: u16 = 0x8664;
    let layout = Layout::read(data).ok_or(MALFORMED)?;
    let at = layout.optional + 70;
    let aslr_flags = if layout.machine == MACHINE_X64 {
        DYNAMIC_BASE | HIGH_ENTROPY
    } else {
        DYNAMIC_BASE
    };
    let mut flags = data.u16_at(at).ok_or(MALFORMED)?;
    for (flag, set) in [
        (TERMINAL_SERVER_AWARE, terminal_services),
        (NX_COMPATIBLE, dep),
        (aslr_flags, aslr),
    ] {
        flags = if set { flags | flag } else { flags & !flag };
    }
    put16(data, at, flags);
    Ok(())
}

/// The offset and size of a program's signature, which are 0 when it has none.
pub(crate) fn signature(data: &[u8]) -> Option<(u32, u32)> {
    Layout::read(data)?.directory(data, CERTIFICATE_TABLE)
}

/// Takes the signature off a copy of a program, as well as the checksum that signing changes.
pub(crate) fn without_signature(data: &[u8]) -> Option<Vec<u8>> {
    let layout = Layout::read(data)?;
    let (offset, _) = layout.directory(data, CERTIFICATE_TABLE)?;
    let mut unsigned = if offset == 0 {
        data.to_vec()
    } else {
        data.get(..offset as usize)?.to_vec()
    };
    let at = layout.directories + CERTIFICATE_TABLE * 8;
    unsigned.get_mut(at..at + 8)?.fill(0);
    put32(&mut unsigned, layout.optional + 64, 0);
    Some(unsigned)
}

/// The version resource of a program.
#[derive(Clone, Debug, Default)]
pub(crate) struct Version<'a> {
    pub file: u64,
    pub product: u64,
    /// Names such as `CompanyName`, with their values.
    pub strings: Vec<(&'a str, &'a str)>,
}

impl Version<'_> {
    /// The bytes of the resource, with texts in Unicode and no particular language.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        fn block(
            key: &str,
            value: &[u8],
            value_len: usize,
            is_text: bool,
            children: &[Vec<u8>],
        ) -> Vec<u8> {
            let mut out = vec![0; 6];
            out.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            out.resize(out.len().next_multiple_of(4), 0);
            out.extend_from_slice(value);
            for child in children {
                out.resize(out.len().next_multiple_of(4), 0);
                out.extend_from_slice(child);
            }
            let len = out.len() as u16;
            put16(&mut out, 0, len);
            put16(&mut out, 2, value_len as u16);
            put16(&mut out, 4, u16::from(is_text));
            out
        }
        let split = |version: u64| [(version >> 32) as u32, version as u32];
        let [file_high, file_low] = split(self.file);
        let [product_high, product_low] = split(self.product);
        // The signature, the version of the structure, the numbers, the flags' mask, no flags, Windows NT, a program.
        let fixed = [
            0xfeef_04bd,
            0x0001_0000,
            file_high,
            file_low,
            product_high,
            product_low,
            0x3f,
            0,
            0x0004_0004,
            1,
            0,
            0,
            0,
        ];
        let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
        let strings: Vec<_> = self
            .strings
            .iter()
            .map(|(name, value)| {
                // The length of a resource, and so of each part, is a 16-bit number.
                let units: Vec<u16> = value.encode_utf16().take(4000).chain([0]).collect();
                let bytes: Vec<u8> = units.iter().copied().flat_map(u16::to_le_bytes).collect();
                block(name, &bytes, units.len(), true, &[])
            })
            .collect();
        let strings = block(
            "StringFileInfo",
            &[],
            0,
            true,
            &[block("000004b0", &[], 0, true, &strings)],
        );
        let translation = block("Translation", &[0, 0, 0xb0, 0x04], 4, false, &[]);
        let variables = block("VarFileInfo", &[], 0, true, &[translation]);
        block(
            "VS_VERSION_INFO",
            &fixed,
            fixed.len(),
            false,
            &[strings, variables],
        )
    }
}

/// Replaces the version resource.
pub(crate) fn set_version(resources: &mut Resources, version: &Version<'_>) {
    resources.retain(|(type_id, ..), _| *type_id != RT_VERSION);
    resources.insert((RT_VERSION, Id::Number(1), 0), version.to_bytes());
}

/// Removes an icon and its images. Returns whether it was there.
pub(crate) fn remove_icon(resources: &mut Resources, name: &str) -> bool {
    let name = Id::name(name);
    let is_group = |key: &(Id, Id, u16)| key.0 == RT_GROUP_ICON && key.1 == name;
    let groups: Vec<_> = resources
        .iter()
        .filter(|(key, _)| is_group(key))
        .map(|(_, group)| group.clone())
        .collect();
    for group in &groups {
        for entry in group.get(6..).unwrap_or_default().as_chunks::<14>().0 {
            let id = Id::Number(u16::from_le_bytes([entry[12], entry[13]]));
            resources.retain(|(type_id, name, _), _| !(*type_id == RT_ICON && *name == id));
        }
    }
    resources.retain(|key, _| !is_group(key));
    !groups.is_empty()
}

/// Gives an icon the name of another, which it replaces.
pub(crate) fn rename_icon(resources: &mut Resources, from: &str, to: &str) {
    let old = Id::name(from);
    let groups: Vec<_> = resources
        .iter()
        .filter(|((t, n, _), _)| *t == RT_GROUP_ICON && *n == old)
        .map(|(k, v)| (k.2, v.clone()))
        .collect();
    if groups.is_empty() {
        return;
    }
    remove_icon(resources, to);
    resources.retain(|(t, n, _), _| !(*t == RT_GROUP_ICON && *n == old));
    for (language, group) in groups {
        resources.insert((RT_GROUP_ICON, Id::name(to), language), group);
    }
}

/// Adds the content of an `.ico` file, and returns whether it is valid.
pub(crate) fn add_icon(resources: &mut Resources, name: &str, file: &[u8]) -> bool {
    let Some(count) = file.u16_at(4).filter(|_| file.starts_with(&[0, 0, 1, 0])) else {
        return false;
    };
    let mut used: Vec<u16> = resources
        .keys()
        .filter(|(type_id, ..)| *type_id == RT_ICON)
        .filter_map(|(_, name, _)| {
            if let Id::Number(id) = name {
                Some(*id)
            } else {
                None
            }
        })
        .collect();
    let mut group = file[..6].to_vec();
    let mut images = Vec::new();
    for index in 0..usize::from(count) {
        let Some(entry) = file.bytes(6 + index * 16, 16) else {
            return false;
        };
        let (Some(size), Some(offset)) = (entry.u32_at(8), entry.u32_at(12)) else {
            return false;
        };
        let Some(image) = file.bytes(offset as usize, size as usize) else {
            return false;
        };
        let Some(id) = (1..=u16::MAX).find(|id| !used.contains(id)) else {
            return false;
        };
        used.push(id);
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
        images.push((id, image));
    }
    for (id, image) in images {
        resources.insert((RT_ICON, Id::Number(id), EN_US), image.to_vec());
    }
    resources.insert((RT_GROUP_ICON, Id::name(name), EN_US), group);
    count > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICON: &[u8] = b"\0\0\x01\0\x01\0\x10\x10\0\0\x01\0\x20\0\x04\0\0\0\x16\0\0\0DATA";

    /// A program with a section of code, one of resources and one of relocations.
    fn program(is_64bit: bool) -> Vec<u8> {
        let mut data = vec![0; 0x800];
        data[..2].copy_from_slice(b"MZ");
        put32(&mut data, 0x3c, 0x40);
        data[0x40..0x44].copy_from_slice(b"PE\0\0");
        put16(&mut data, 0x44, if is_64bit { 0x8664 } else { 0x14c });
        put16(&mut data, 0x46, 3);
        let optional = 0x58;
        let directories = optional + if is_64bit { 112 } else { 96 };
        let sections = directories + 128;
        put16(&mut data, 0x54, (sections - optional) as u16);
        put16(&mut data, optional, if is_64bit { 0x20b } else { 0x10b });
        put32(&mut data, optional + 32, 0x1000);
        put32(&mut data, optional + 36, 0x200);
        put32(&mut data, directories - 4, 16);
        put32(&mut data, directories + 16, 0x2000);
        put32(&mut data, directories + 20, 16);
        put32(&mut data, directories + 40, 0x3000);
        put32(&mut data, directories + 44, 4);
        for (index, size) in [0x10, 0x10, 4].into_iter().enumerate() {
            let header = sections + index * 40;
            put32(&mut data, header + 8, size);
            put32(&mut data, header + 12, 0x1000 * (index as u32 + 1));
            put32(&mut data, header + 16, 0x200);
            put32(&mut data, header + 20, 0x200 * (index as u32 + 1));
        }
        data[0x600..0x604].copy_from_slice(b"RELO");
        data
    }

    #[test]
    fn replaces_resources() {
        for is_64bit in [false, true] {
            let program = program(is_64bit);
            let mut wanted = resources(&program).unwrap();
            assert!(wanted.is_empty());
            wanted.insert((Id::name("Style"), Id::name("Dark"), 0), vec![1; 5000]);
            wanted.insert((RT_RCDATA, Id::Number(11111), 0), b"table".to_vec());
            wanted.insert((RT_RCDATA, Id::name("Z"), 7), b"z".to_vec());
            wanted.insert((RT_RCDATA, Id::name("Z"), 9), Vec::new());
            let changed = set_resources(&program, &wanted).unwrap();
            assert_eq!(resources(&changed).unwrap(), wanted);
            let at = resource_offset(&changed, &RT_RCDATA, &Id::Number(11111)).unwrap();
            assert_eq!(&changed[at..at + 5], b"table");
            // The relocations have moved behind the resources.
            let layout = Layout::read(&changed).unwrap();
            let (address, size) = layout.directory(&changed, RELOCATION_TABLE).unwrap();
            let relocations = layout.sections[2];
            assert_eq!(
                (relocations.address, relocations.virtual_size),
                (address, size)
            );
            assert_eq!(address, 0x4000);
            assert_eq!(&changed[relocations.raw_offset as usize..][..4], b"RELO");
            assert_eq!(set_resources(&changed, &wanted).unwrap(), changed);
        }
        assert_eq!(resources(b"MZ"), Err(MALFORMED));
    }

    #[test]
    fn writes_version_resources() {
        let mut found = Resources::new();
        let strings = vec![("CompanyName", "Größe"), ("FileVersion", "1.2")];
        set_version(
            &mut found,
            &Version {
                file: 0x0001_0002_0003_0004,
                product: 5,
                strings,
            },
        );
        let program = set_resources(&program(true), &found).unwrap();
        let version = ispp::read_version_info(&mut std::io::Cursor::new(program))
            .unwrap()
            .unwrap();
        assert_eq!(version.file_version, Some([1, 2, 3, 4]));
        assert_eq!(
            version.string(version.translations[0], "CompanyName"),
            Some("Größe")
        );
        assert_eq!(
            version.string(version.translations[0], "FileVersion"),
            Some("1.2")
        );
    }

    #[test]
    fn edits_icons() {
        let mut resources = Resources::new();
        assert!(add_icon(&mut resources, "MainIcon", ICON));
        assert!(add_icon(&mut resources, "MainIcon_Dark", ICON));
        assert_eq!(resources.len(), 4);
        assert_eq!(resources[&(RT_ICON, Id::Number(2), EN_US)], b"DATA");
        rename_icon(&mut resources, "MAINICON_DARK", "MAINICON");
        assert_eq!(resources.len(), 2);
        assert!(remove_icon(&mut resources, "MAINICON"));
        assert!(resources.is_empty());
        assert!(!add_icon(&mut resources, "MAINICON", &ICON[..20]));
    }

    #[test]
    fn sets_compatibility() {
        let mut data = program(true);
        set_compatibility(&mut data, true, true, false).unwrap();
        assert_eq!(data.u16_at(0x58 + 70), Some(0x8100));
        set_compatibility(&mut data, false, true, true).unwrap();
        assert_eq!(data.u16_at(0x58 + 70), Some(0x0160));
    }

    #[test]
    fn takes_signatures_off() {
        let program = program(false);
        let mut signed = program.clone();
        signed.extend_from_slice(b"signature");
        put32(&mut signed, 0x58 + 96 + 32, 0x800);
        put32(&mut signed, 0x58 + 96 + 36, 9);
        assert_eq!(signature(&signed), Some((0x800, 9)));
        assert_eq!(without_signature(&signed), Some(program));
    }
}
