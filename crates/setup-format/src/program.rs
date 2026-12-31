// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! How a single file holds the loader, the installer program and its data.
//!
//! The loader has a resource with a [`Table`], which says where the parts are that follow it in the file.

#[cfg(feature = "compress")]
use std::io::Write;
use std::io::{self, Read};

use lzma_rust2::{Lzma2Reader, filter::bcj::BcjReader};

/// The type of the loader's resource with the table: `RT_RCDATA`.
pub const TABLE_RESOURCE_TYPE: u16 = 10;
/// The name of the loader's resource with the table.
pub const TABLE_RESOURCE_NAME: u16 = 11111;
/// The size of the table.
pub const TABLE_SIZE: usize = 56;

const TABLE_ID: [u8; 12] = *b"nshStp\xe6\xd6\xfe\x42\x01\0";

/// Where a program has its [`Mode`], in a part of its header that Windows does not use.
pub const MODE_OFFSET: usize = 0x30;

const DICT_SIZE: u32 = 16 << 20;

/// What a copy of the installer program is for, which stands in its header.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// To install.
    #[default]
    Installer,
    /// To uninstall.
    Uninstaller,
    /// To register files after a restart of Windows.
    RegisterServers,
}

impl Mode {
    /// The mode that stands in the bytes from [`MODE_OFFSET`].
    #[must_use]
    pub fn from_bytes(bytes: [u8; 4]) -> Self {
        match u32::from_le_bytes(bytes) {
            0x6e55_6e49 => Self::Uninstaller,
            0x5352_6e49 => Self::RegisterServers,
            _ => Self::Installer,
        }
    }

    /// The bytes that stand for the mode.
    #[must_use]
    pub fn to_bytes(self) -> [u8; 4] {
        match self {
            Self::Installer => 0_u32,
            Self::Uninstaller => 0x6e55_6e49,
            Self::RegisterServers => 0x5352_6e49,
        }
        .to_le_bytes()
    }
}

/// Where the parts of an installer are in its file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Table {
    /// The size of the whole, without a signature. A file that is smaller is incomplete.
    pub total_size: u64,
    /// Where the compressed program starts.
    pub program: u64,
    /// The size of the program.
    pub program_size: u32,
    /// The CRC-32 of the program.
    pub program_crc: u32,
    /// Where the [data](crate::data) starts.
    pub data: u64,
    /// Where the [chunks](crate::chunk) start, or 0 when they are in files of their own.
    pub files: u64,
}

impl Table {
    /// Reads a table, and returns `None` when the bytes are damaged or not of this version.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; TABLE_SIZE] = bytes.try_into().ok()?;
        let u32_at = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let u64_at = |at: usize| u64::from(u32_at(at)) | u64::from(u32_at(at + 4)) << 32;
        if bytes[..12] != TABLE_ID
            || u32_at(TABLE_SIZE - 4) != crc32fast::hash(&bytes[..TABLE_SIZE - 4])
        {
            return None;
        }
        Some(Self {
            total_size: u64_at(12),
            program: u64_at(20),
            program_size: u32_at(28),
            program_crc: u32_at(32),
            data: u64_at(36),
            files: u64_at(44),
        })
    }

    /// The bytes of the table.
    #[must_use]
    pub fn to_bytes(self) -> [u8; TABLE_SIZE] {
        let mut bytes = [0; TABLE_SIZE];
        bytes[..12].copy_from_slice(&TABLE_ID);
        bytes[12..20].copy_from_slice(&self.total_size.to_le_bytes());
        bytes[20..28].copy_from_slice(&self.program.to_le_bytes());
        bytes[28..32].copy_from_slice(&self.program_size.to_le_bytes());
        bytes[32..36].copy_from_slice(&self.program_crc.to_le_bytes());
        bytes[36..44].copy_from_slice(&self.data.to_le_bytes());
        bytes[44..52].copy_from_slice(&self.files.to_le_bytes());
        let crc = crc32fast::hash(&bytes[..TABLE_SIZE - 4]);
        bytes[TABLE_SIZE - 4..].copy_from_slice(&crc.to_le_bytes());
        bytes
    }
}

/// Compresses a program with an LZMA preset, 0 to 9.
///
/// # Errors
///
/// Returns an error when writing fails.
#[cfg(feature = "compress")]
pub fn write_program(out: &mut dyn Write, program: &[u8], preset: u32) -> io::Result<()> {
    let mut options = lzma_rust2::Lzma2Options::with_preset(preset);
    options.lzma_options.dict_size = DICT_SIZE;
    let lzma = lzma_rust2::Lzma2Writer::new(out, options);
    let mut filter = lzma_rust2::filter::bcj::BcjWriter::new_x86(lzma, 0);
    filter.write_all(program)?;
    filter.finish()?.finish()?;
    Ok(())
}

/// Reads the program that [`write_program`] wrote.
///
/// # Errors
///
/// Returns an error when reading fails, or when the program is not the one that the table describes.
pub fn read_program(input: &mut dyn Read, table: &Table) -> io::Result<Vec<u8>> {
    let mut program = Vec::new();
    let lzma = Lzma2Reader::new(input, DICT_SIZE, None);
    BcjReader::new_x86(lzma, 0)
        .take(u64::from(table.program_size))
        .read_to_end(&mut program)?;
    if program.len() as u64 == u64::from(table.program_size)
        && crc32fast::hash(&program) == table.program_crc
    {
        Ok(program)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the installer program is damaged",
        ))
    }
}

#[cfg(all(test, feature = "compress"))]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let program: Vec<u8> = (0..200_000_u32)
            .flat_map(|n| [0xe8, n as u8, (n >> 8) as u8, 0, 0, 0x90])
            .collect();
        let mut table = Table {
            total_size: 1 << 40,
            program: 2,
            program_size: program.len() as u32,
            program_crc: crc32fast::hash(&program),
            data: 3,
            files: 4,
        };
        let mut bytes = table.to_bytes();
        assert_eq!(Table::from_bytes(&bytes), Some(table));
        bytes[13] ^= 1;
        assert_eq!(Table::from_bytes(&bytes), None);

        let mut compressed = Vec::new();
        write_program(&mut compressed, &program, 6).unwrap();
        assert!(compressed.len() < program.len());
        assert_eq!(
            read_program(&mut compressed.as_slice(), &table).unwrap(),
            program
        );
        table.program_crc ^= 1;
        assert!(read_program(&mut compressed.as_slice(), &table).is_err());
    }

    #[test]
    fn marks_modes() {
        for mode in [Mode::Installer, Mode::Uninstaller, Mode::RegisterServers] {
            assert_eq!(Mode::from_bytes(mode.to_bytes()), mode);
        }
    }
}
