// Portions ported from Inno Setup (Shared.VerInfoFunc.pas, ISPP.Funcs.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Checks of PE images and parsing of version resources in pure Rust, in place of `GetFileVersionInfo` and
//! `VerQueryValue` of Win32.

use std::io::{self, Read, Seek, SeekFrom};

/// A file that can be read at any position.
pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// Version resource of a PE file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionInfo {
    /// The four parts of the file version in `VS_FIXEDFILEINFO`.
    pub file_version: Option<[u16; 4]>,
    /// `\VarFileInfo\Translation`: the low 16 bits are the language, the high 16 bits the code page.
    pub translations: Vec<u32>,
    /// The language blocks of `\StringFileInfo`: a name of 8 hexadecimal digits, with its keys and values.
    pub strings: Vec<(String, Vec<(String, String)>)>,
}

impl VersionInfo {
    /// Looks up a string by language (low 16 bits: language, high 16 bits: code page).
    pub fn string(&self, lang: u32, name: &str) -> Option<&str> {
        let block = format!("{:04X}{:04X}", lang & 0xFFFF, lang >> 16);
        let (_, items) = self
            .strings
            .iter()
            .find(|(b, _)| b.eq_ignore_ascii_case(&block))?;
        items
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Reads up to `len` bytes; fewer if the file ends before.
fn read_at(f: &mut dyn ReadSeek, off: u64, len: usize) -> io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut v = Vec::new();
    f.take(len as u64).read_to_end(&mut v)?;
    Ok(v)
}

fn pe_offset(f: &mut dyn ReadSeek) -> io::Result<Option<u64>> {
    let dos = read_at(f, 0, 64)?;
    Ok((dos.len() == 64 && dos.starts_with(b"MZ"))
        .then(|| u32_at(&dos, 60))
        .flatten()
        .filter(|&o| o != 0)
        .map(u64::from))
}

/// Whether it is a PE image that is not 32-bit (`Is64BitPEImage`).
pub(crate) fn is_64bit_pe(f: &mut dyn ReadSeek) -> io::Result<bool> {
    let Some(off) = pe_offset(f)? else {
        return Ok(false);
    };
    let h = read_at(f, off, 26)?;
    Ok(h.len() == 26 && h.starts_with(b"PE\0\0") && u16_at(&h, 24) != Some(0x10B))
}

/// Reads the version resource. `None` if the file is not a PE file or has no version resource.
pub fn read_version_info(f: &mut dyn ReadSeek) -> io::Result<Option<VersionInfo>> {
    Ok(find_version_resource(f)?
        .as_deref()
        .and_then(parse_version_info))
}

fn find_version_resource(f: &mut dyn ReadSeek) -> io::Result<Option<Vec<u8>>> {
    let Some(pe) = pe_offset(f)? else {
        return Ok(None);
    };
    let head = read_at(f, pe, 24)?;
    if head.len() != 24 || !head.starts_with(b"PE\0\0") {
        return Ok(None);
    }
    let sections = u16_at(&head, 6).unwrap_or(0) as usize;
    let opt_size = u16_at(&head, 20).unwrap_or(0) as usize;
    let opt = read_at(f, pe + 24, opt_size)?;
    let dirs = match u16_at(&opt, 0) {
        Some(0x10B) => 96,
        Some(0x20B) => 112,
        _ => return Ok(None),
    };
    let count = u32_at(&opt, dirs - 4).unwrap_or(0);
    let Some(rsrc) = u32_at(&opt, dirs + 16).filter(|&r| count > 2 && r != 0) else {
        return Ok(None);
    };
    let table = read_at(f, pe + 24 + opt_size as u64, sections * 40)?;
    let offset = |rva: u32| {
        table.as_chunks::<40>().0.iter().find_map(|s| {
            let va = u32_at(s, 12)?;
            let size = u32_at(s, 8)?.max(u32_at(s, 16)?);
            (rva >= va && rva - va < size)
                .then_some(u64::from(rva - va) + u64::from(u32_at(s, 20)?))
        })
    };
    let Some(base) = offset(rsrc) else {
        return Ok(None);
    };

    // Three levels of directories: type 16 (RT_VERSION), name 1, language (neutral, English, others)
    let mut at = 0u32;
    for wanted in [&[16u32][..], &[1], &[0, 0x409]] {
        let h = read_at(f, base + u64::from(at), 16)?;
        let (Some(named), Some(ids)) = (u16_at(&h, 12), u16_at(&h, 14)) else {
            return Ok(None);
        };
        let n = named as usize + ids as usize;
        let raw = read_at(f, base + u64::from(at) + 16, n * 8)?;
        let entries: Vec<(u32, u32)> = raw
            .as_chunks::<8>()
            .0
            .iter()
            .filter_map(|e| Some((u32_at(e, 0)?, u32_at(e, 4)?)))
            .collect();
        let hit = wanted
            .iter()
            .find_map(|w| entries.iter().find(|e| e.0 == *w));
        // Only the language level may fall back to the first entry
        let hit = if wanted.len() > 1 {
            hit.or(entries.first())
        } else {
            hit
        };
        let Some(&(_, next)) = hit else {
            return Ok(None);
        };
        at = next & 0x7FFF_FFFF;
    }
    let d = read_at(f, base + u64::from(at), 8)?;
    let (Some(rva), Some(size)) = (u32_at(&d, 0), u32_at(&d, 4)) else {
        return Ok(None);
    };
    let Some(off) = offset(rva) else {
        return Ok(None);
    };
    // wLength has 16 bits, so the resource cannot be larger
    read_at(f, off, size.min(0x1_0000) as usize).map(Some)
}

struct Node<'a> {
    key: String,
    value_len: usize,
    value: &'a [u8],
    children: &'a [u8],
    len: usize,
}

fn node(b: &[u8]) -> Option<Node<'_>> {
    let len = u16_at(b, 0)? as usize;
    let value_len = u16_at(b, 2)? as usize;
    let text = u16_at(b, 4)? == 1;
    let b = b.get(..len).filter(|_| len >= 6)?;
    let mut i = 6;
    let mut key = Vec::new();
    loop {
        let c = u16_at(b, i)?;
        i += 2;
        if c == 0 {
            break;
        }
        key.push(c);
    }
    let start = i.next_multiple_of(4).min(b.len());
    let bytes = if text { value_len * 2 } else { value_len };
    let end = (start + bytes).min(b.len());
    let children = b.get(end.next_multiple_of(4)..).unwrap_or(&[]);
    Some(Node {
        key: String::from_utf16_lossy(&key),
        value_len,
        value: &b[start..end],
        children,
        len,
    })
}

fn nodes(mut b: &[u8]) -> impl Iterator<Item = Node<'_>> {
    std::iter::from_fn(move || {
        let n = node(b)?;
        b = b.get(n.len.next_multiple_of(4)..).unwrap_or(&[]);
        Some(n)
    })
}

fn parse_version_info(data: &[u8]) -> Option<VersionInfo> {
    let root = node(data).filter(|n| n.key == "VS_VERSION_INFO")?;
    let mut info = VersionInfo::default();
    if root.value.len() >= 52 && u32_at(root.value, 0) == Some(0xFEEF_04BD) {
        let (ms, ls) = (u32_at(root.value, 8)?, u32_at(root.value, 12)?);
        info.file_version = Some([(ms >> 16) as u16, ms as u16, (ls >> 16) as u16, ls as u16]);
    }
    for n in nodes(root.children) {
        if n.key.eq_ignore_ascii_case("StringFileInfo") {
            for table in nodes(n.children) {
                let items = nodes(table.children)
                    .filter(|s| s.value_len > 0)
                    .map(|s| {
                        let w: Vec<u16> = s
                            .value
                            .as_chunks()
                            .0
                            .iter()
                            .map(|&c| u16::from_le_bytes(c))
                            .collect();
                        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
                        (s.key, String::from_utf16_lossy(&w[..end]))
                    })
                    .collect();
                info.strings.push((table.key, items));
            }
        } else if n.key.eq_ignore_ascii_case("VarFileInfo") {
            for var in nodes(n.children).filter(|v| v.key.eq_ignore_ascii_case("Translation")) {
                info.translations.extend(
                    var.value
                        .as_chunks()
                        .0
                        .iter()
                        .map(|&c| u32::from_le_bytes(c)),
                );
            }
        }
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn not_a_pe() {
        for data in [&b""[..], b"MZ", &[0u8; 200]] {
            assert_eq!(read_version_info(&mut Cursor::new(data)).unwrap(), None);
            assert!(!is_64bit_pe(&mut Cursor::new(data)).unwrap());
        }
    }

    #[test]
    fn truncated_images_do_not_panic() {
        let exe = include_bytes!("../tests/fixtures/version32.exe");
        for n in (0..exe.len()).step_by(7) {
            let _ = read_version_info(&mut Cursor::new(&exe[..n]));
        }
    }
}
