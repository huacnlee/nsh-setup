// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The log of what an installation did, from which the uninstaller undoes it.
//!
//! The file has the format of Inno Setup's `unins000.dat`, so that an installer can update an app that was installed by
//! Inno Setup, and the other way around.

use std::io::{self, Read, Seek, SeekFrom, Write};

mod flags;

pub use flags::{DirFlags, FileFlags, LogFlags, RunFlags};

/// The newest format that this version reads and writes.
pub const FORMAT_VERSION: i32 = 1055;

const HEADER_SIZE: usize = 448;
const BLOCK_SIZE: usize = 4096;
const NAME_SIZE: usize = 128;
const LARGEST_RECORD: u32 = 0x0800_0000;
/// Stands for any checksum.
const UNCHECKED: u32 = 0x1111_1111;

/// Declares the types of records.
macro_rules! kinds {
    ($($(#[$meta:meta])* $name:ident = $value:literal),+ $(,)?) => {
        /// The type of a record.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u16)]
        #[allow(missing_docs, reason = "each variant is what its name says")]
        pub enum Kind { $($(#[$meta])* $name = $value),+ }

        impl Kind {
            /// The type with a number, if there is one.
            pub fn from_number(number: u16) -> Option<Self> {
                match number { $($value => Some(Self::$name),)+ _ => None }
            }
        }
    };
}

kinds!(
    UserDefined = 0x01,
    StartInstall = 0x10,
    EndInstall = 0x11,
    CompiledCode = 0x20,
    Run = 0x80,
    DeleteDirOrFiles = 0x81,
    DeleteFile = 0x82,
    DeleteGroupOrItem = 0x83,
    IniDeleteEntry = 0x84,
    IniDeleteSection = 0x85,
    RegDeleteEntireKey = 0x86,
    RegClearValue = 0x87,
    RegDeleteKeyIfEmpty = 0x88,
    RegDeleteValue = 0x89,
    DecrementSharedCount = 0x8a,
    RefreshFileAssoc = 0x8b,
    MutexCheck = 0x8c,
);

/// The flag of [`Kind::IniDeleteSection`] for a section that stays while it has keys.
pub const INI_ONLY_IF_EMPTY: u32 = 1;
/// The flag of [`Kind::DecrementSharedCount`] for the registry of 64-bit programs.
pub const SHARED_COUNT_64BIT: u32 = 1;
const KEY_64BIT: u32 = 0x0100_0000;
const KEY_ROOT_MASK: u32 = 0x80ff_ffff;

/// Puts the root of a registry key and its view into the number of a record.
pub fn registry_key(root: u32, is_64bit: bool) -> u32 {
    root | if is_64bit { KEY_64BIT } else { 0 }
}

/// Takes the root of a registry key and its view out of the number of a record.
pub fn split_registry_key(extra: u32) -> (u32, bool) {
    (extra & KEY_ROOT_MASK, extra & KEY_64BIT != 0)
}

/// Something that the uninstaller has to do or to know.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    /// The number of its type, which may be one that is not known.
    pub kind: u16,
    /// Its flags, or another number that depends on the type.
    pub extra: u32,
    /// Its texts, encoded.
    data: Vec<u8>,
}

impl Record {
    /// Encodes a record.
    pub fn new(kind: Kind, extra: u32, texts: &[&str]) -> Self {
        let units: Vec<Vec<u16>> = texts
            .iter()
            .map(|text| text.encode_utf16().collect())
            .collect();
        Self::from_wide(kind, extra, &units)
    }

    /// Encodes a record whose texts are not valid Unicode, or not even text.
    pub fn from_wide(kind: Kind, extra: u32, texts: &[Vec<u16>]) -> Self {
        let mut data = Vec::new();
        for text in texts {
            // The length is negative for UTF-16.
            let length = -((text.len() * 2) as i32);
            data.push(0xfe);
            data.extend(length.to_le_bytes());
            data.extend(text.iter().flat_map(|unit| unit.to_le_bytes()));
        }
        data.push(0xff);
        Self {
            kind: kind as u16,
            extra,
            data,
        }
    }

    /// Decodes up to `count` texts. Those that the record does not have are missing at the end.
    pub fn texts_wide(&self, count: usize) -> Vec<Vec<u16>> {
        let mut texts = Vec::new();
        let mut rest = &self.data[..];
        while texts.len() < count {
            let Some(text) = take_text(&mut rest) else {
                break;
            };
            texts.push(text);
        }
        texts
    }

    /// Decodes `N` texts. Those that the record does not have are empty.
    pub fn texts<const N: usize>(&self) -> [String; N] {
        let mut found = self.texts_wide(N).into_iter();
        std::array::from_fn(|_| String::from_utf16_lossy(&found.next().unwrap_or_default()))
    }
}

/// Takes the next text of a record.
fn take_text(rest: &mut &[u8]) -> Option<Vec<u16>> {
    let (&marker, after) = rest.split_first()?;
    let (length, after) = match marker {
        0xff => return None,
        0xfe => {
            let (length, after) = after.split_first_chunk()?;
            (i32::from_le_bytes(*length), after)
        }
        0xfd => {
            let (length, after) = after.split_first_chunk()?;
            (i32::from(u16::from_le_bytes(*length)), after)
        }
        length => (i32::from(length), after),
    };
    let size = length.unsigned_abs() as usize;
    let bytes = after.get(..size)?;
    *rest = &after[size..];
    Some(match length < 0 {
        true => bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect(),
        false => decode_ansi(bytes),
    })
}

#[cfg(windows)]
fn decode_ansi(bytes: &[u8]) -> Vec<u16> {
    setup_win::system::ansi_to_wide(bytes)
}

#[cfg(not(windows))]
fn decode_ansi(bytes: &[u8]) -> Vec<u16> {
    bytes.iter().map(|&byte| byte.into()).collect()
}

/// Why a log cannot be read.
#[derive(Debug)]
pub enum LoadError {
    /// Something in the file is wrong.
    Corrupt,
    /// The file was written by a newer version.
    Unsupported,
    /// Windows could not read the file.
    Io(io::Error),
}

impl From<io::Error> for LoadError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::UnexpectedEof => Self::Corrupt,
            _ => Self::Io(error),
        }
    }
}

/// The start of the file, as it is stored.
struct Header([u8; HEADER_SIZE]);

const APP_ID: usize = 64;
const APP_NAME: usize = APP_ID + NAME_SIZE;
const VERSION: usize = APP_NAME + NAME_SIZE;
const COUNT: usize = VERSION + 4;
const END: usize = COUNT + 4;
const FLAGS: usize = END + 4;
const CHECKSUM: usize = HEADER_SIZE - 4;

/// The text at the start of the file.
fn magic(is_64bit: bool) -> [u8; APP_ID] {
    let text: &[u8] = match is_64bit {
        true => b"Inno Setup Uninstall Log (b) 64-bit",
        false => b"Inno Setup Uninstall Log (b)",
    };
    let mut magic = [0; APP_ID];
    magic[..text.len()].copy_from_slice(text);
    magic
}

/// Encodes a name with a zero at its end: as it is when it is ASCII, or else as UTF-8 after a 1.
pub fn encode_name(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    if !name.bytes().all(|byte| byte <= 126) {
        out.push(1);
    }
    out.extend(name.bytes());
    out.push(0);
    out
}

/// Whether the entire name fits in its field in the header.
#[cfg(any(windows, test))]
pub(crate) fn name_fits(name: &str) -> bool {
    encode_name(name).len() <= NAME_SIZE
}

fn decode_name(field: &[u8]) -> String {
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    match &field[..end] {
        [1, name @ ..] => String::from_utf8_lossy(name).into_owned(),
        name => String::from_utf16_lossy(&decode_ansi(name)),
    }
}

impl Header {
    fn read(input: &mut dyn Read) -> Result<Self, LoadError> {
        let mut header = Self([0; HEADER_SIZE]);
        input.read_exact(&mut header.0)?;
        let checksum = header.number(CHECKSUM);
        if checksum != UNCHECKED && checksum != crc32fast::hash(&header.0[..CHECKSUM])
            || header.is_64bit().is_none()
        {
            return Err(LoadError::Corrupt);
        }
        Ok(header)
    }

    fn number(&self, at: usize) -> u32 {
        let bytes = [0, 1, 2, 3].map(|index| self.0[at + index]);
        u32::from_le_bytes(bytes)
    }

    fn set_number(&mut self, at: usize, number: u32) {
        self.0[at..at + 4].copy_from_slice(&number.to_le_bytes());
    }

    fn is_64bit(&self) -> Option<bool> {
        [false, true]
            .into_iter()
            .find(|&is_64bit| self.0[..APP_ID] == magic(is_64bit))
    }

    fn name(&self, at: usize) -> String {
        decode_name(&self.0[at..at + NAME_SIZE])
    }

    fn set_name(&mut self, at: usize, name: &str) {
        // One byte is for the zero, and one for the mark before UTF-8.
        let mut end = name.len().min(NAME_SIZE - 1);
        if !name.bytes().all(|byte| byte <= 126) {
            end = end.min(NAME_SIZE - 2);
        }
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        let encoded = encode_name(&name[..end]);
        let field = &mut self.0[at..at + NAME_SIZE];
        field.fill(0);
        field[..encoded.len()].copy_from_slice(&encoded);
    }

    fn flags(&self) -> LogFlags {
        LogFlags::from_bits_retain(self.number(FLAGS))
    }
}

/// A log.
#[derive(Clone, Debug, Default)]
pub struct UninstallLog {
    /// Whether the installation was in 64-bit mode.
    pub is_64bit: bool,
    /// The `AppId`.
    pub app_id: String,
    /// The `AppName`.
    pub app_name: String,
    /// What is true of the whole installation.
    pub flags: LogFlags,
    /// What to undo, in the order in which it was done.
    pub records: Vec<Record>,
}

/// Splits records into blocks with checksums.
struct Blocks<'a> {
    out: &'a mut dyn Write,
    block: Vec<u8>,
}

impl Blocks<'_> {
    fn flush(&mut self) -> io::Result<()> {
        if self.block.is_empty() {
            return Ok(());
        }
        let size = self.block.len() as u32;
        self.out.write_all(&size.to_le_bytes())?;
        self.out.write_all(&(!size).to_le_bytes())?;
        self.out
            .write_all(&crc32fast::hash(&self.block).to_le_bytes())?;
        self.out.write_all(&self.block)?;
        self.block.clear();
        Ok(())
    }

    fn write(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let (now, later) = data.split_at(data.len().min(BLOCK_SIZE - self.block.len()));
            self.block.extend(now);
            if self.block.len() == BLOCK_SIZE {
                self.flush()?;
            }
            data = later;
        }
        Ok(())
    }
}

/// Reads the blocks that [`Blocks`] writes.
struct BlockReader<'a> {
    input: &'a mut dyn Read,
    /// How many bytes of the file are left.
    left: u64,
    checks: bool,
    block: Vec<u8>,
    at: usize,
}

impl BlockReader<'_> {
    fn fill(&mut self) -> Result<(), LoadError> {
        while self.at == self.block.len() {
            let mut header = [[0; 4]; 3];
            self.left = self.left.checked_sub(12).ok_or(LoadError::Corrupt)?;
            for number in &mut header {
                self.input.read_exact(number)?;
            }
            let [size, not_size, checksum] = header.map(u32::from_le_bytes);
            if size != !not_size || size as usize > BLOCK_SIZE {
                return Err(LoadError::Corrupt);
            }
            self.left = self
                .left
                .checked_sub(size.into())
                .ok_or(LoadError::Corrupt)?;
            self.block.resize(size as usize, 0);
            self.input.read_exact(&mut self.block)?;
            self.at = 0;
            if self.checks && crc32fast::hash(&self.block) != checksum {
                return Err(LoadError::Corrupt);
            }
        }
        Ok(())
    }

    fn read(&mut self, size: usize) -> Result<Vec<u8>, LoadError> {
        let mut data = Vec::new();
        while data.len() < size {
            self.fill()?;
            let end = self.block.len().min(self.at + size - data.len());
            data.extend(&self.block[self.at..end]);
            self.at = end;
        }
        Ok(data)
    }
}

/// A file that can be read and written.
pub trait LogFile: Read + Write + Seek {
    /// Removes everything behind a position.
    fn truncate(&mut self, size: u64) -> io::Result<()>;

    /// Waits until everything is on the disk.
    fn sync(&mut self) -> io::Result<()>;
}

impl LogFile for std::fs::File {
    fn truncate(&mut self, size: u64) -> io::Result<()> {
        self.set_len(size)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }
}

/// Reads what is true of the installation, without the records.
pub fn read_flags(input: &mut dyn Read) -> Result<LogFlags, LoadError> {
    Header::read(input).map(|header| header.flags())
}

impl UninstallLog {
    /// Adds a record.
    pub fn add(&mut self, kind: Kind, extra: u32, texts: &[&str]) {
        self.records.push(Record::new(kind, extra, texts));
    }

    /// Finds the last record of a type with a number.
    pub fn latest(&self, kind: Kind, extra: u32) -> Option<&Record> {
        self.records
            .iter()
            .rfind(|record| record.kind == kind as u16 && record.extra == extra)
    }

    /// Reads a log.
    pub fn load(input: &mut dyn Read) -> Result<Self, LoadError> {
        let header = Header::read(input)?;
        if header.number(VERSION) as i32 > FORMAT_VERSION {
            return Err(LoadError::Unsupported);
        }
        let flags = header.flags();
        let mut log = Self {
            is_64bit: header.is_64bit().unwrap_or_default(),
            app_id: header.name(APP_ID),
            app_name: header.name(APP_NAME),
            flags,
            records: Vec::new(),
        };
        let mut blocks = BlockReader {
            input,
            left: u64::from(header.number(END)).saturating_sub(HEADER_SIZE as u64),
            checks: !flags.contains(LogFlags::DONT_CHECK_REC_CRCS),
            block: Vec::new(),
            at: 0,
        };
        for _ in 0..header.number(COUNT) as i32 {
            let start = blocks.read(10)?;
            let number = |at: usize| {
                u32::from_le_bytes([start[at], start[at + 1], start[at + 2], start[at + 3]])
            };
            let size = number(6);
            if size > LARGEST_RECORD {
                return Err(LoadError::Corrupt);
            }
            log.records.push(Record {
                kind: u16::from_le_bytes([start[0], start[1]]),
                extra: number(2),
                data: blocks.read(size as usize)?,
            });
        }
        Ok(log)
    }

    /// Returns the flags of a file that this log can be added to: one of the same app in the same mode.
    pub fn can_append_to(&self, input: &mut dyn Read) -> Option<LogFlags> {
        let header = Header::read(input).ok()?;
        (header.is_64bit() == Some(self.is_64bit) && header.name(APP_ID) == self.app_id)
            .then(|| header.flags())
    }

    /// Writes the log to an empty file, or adds it to the one that [`can_append_to`](Self::can_append_to) allows.
    pub fn save(
        &self,
        file: &mut dyn LogFile,
        append: bool,
        update_app_name: bool,
    ) -> io::Result<()> {
        file.seek(SeekFrom::Start(0))?;
        let mut header = Header([0; HEADER_SIZE]);
        if append {
            file.read_exact(&mut header.0)?;
            let end = header.number(END).into();
            // What is behind the end is left from an update that did not finish.
            file.truncate(end)?;
            file.seek(SeekFrom::Start(end))?;
        } else {
            file.write_all(&header.0)?;
        }
        {
            let mut out = io::BufWriter::new(&mut *file);
            let mut blocks = Blocks {
                out: &mut out,
                block: Vec::new(),
            };
            for record in &self.records {
                blocks.write(&record.kind.to_le_bytes())?;
                blocks.write(&record.extra.to_le_bytes())?;
                blocks.write(&(record.data.len() as u32).to_le_bytes())?;
                blocks.write(&record.data)?;
            }
            blocks.flush()?;
            out.flush()?;
        }
        let too_large = |_| io::Error::other("The uninstall log is too large");
        let end = u32::try_from(file.stream_position()?).map_err(too_large)?;
        let added = u32::try_from(self.records.len()).map_err(too_large)?;
        let count = header
            .number(COUNT)
            .checked_add(added)
            .filter(|&count| i32::try_from(count).is_ok())
            .ok_or_else(|| io::Error::other("The uninstall log has too many records"))?;
        header.set_number(COUNT, count);
        header.set_number(END, end);
        header.0[..APP_ID].copy_from_slice(&magic(self.is_64bit));
        header.set_name(APP_ID, &self.app_id);
        if !append || update_app_name {
            header.set_name(APP_NAME, &self.app_name);
        }
        if header.number(VERSION) as i32 <= FORMAT_VERSION {
            header.set_number(VERSION, FORMAT_VERSION as u32);
        }
        let flags = header.flags() - LogFlags::REDIRECTION_GUARD | self.flags;
        header.set_number(FLAGS, flags.bits());
        let checksum = crc32fast::hash(&header.0[..CHECKSUM]);
        header.set_number(CHECKSUM, checksum);
        // The records have to be on the disk before the header says so. If the computer fails in between, the file
        // is as it was before.
        file.sync()?;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header.0)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    impl LogFile for Cursor<Vec<u8>> {
        fn truncate(&mut self, size: u64) -> io::Result<()> {
            self.get_mut().truncate(size as usize);
            Ok(())
        }

        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn log() -> UninstallLog {
        let mut log = UninstallLog {
            is_64bit: true,
            app_id: "Äpp".to_owned(),
            app_name: "My App".to_owned(),
            flags: LogFlags::WIN64 | LogFlags::REDIRECTION_GUARD,
            ..Default::default()
        };
        log.add(Kind::DeleteFile, FileFlags::IS_64BIT.bits(), &[r"C:\ä", ""]);
        log.add(Kind::Run, 0, &[&"x".repeat(10_000)]);
        log
    }

    #[test]
    fn stores_and_appends() {
        let mut file = Cursor::new(Vec::new());
        let mut log = log();
        log.save(&mut file, false, false).unwrap();
        assert_eq!(
            &file.get_ref()[..35],
            b"Inno Setup Uninstall Log (b) 64-bit"
        );
        // What a failed update left is ignored, and then removed.
        file.get_mut().extend(b"garbage");
        file.set_position(0);
        let loaded = UninstallLog::load(&mut file).unwrap();
        assert_eq!(loaded.records, log.records);
        assert_eq!(loaded.app_id, "Äpp");
        let [path, temporary, none] = loaded.records[0].texts();
        assert_eq!([&*path, &temporary, &none], [r"C:\ä", "", ""]);

        file.set_position(0);
        assert_eq!(log.can_append_to(&mut file), Some(log.flags));
        log.app_name = "New".to_owned();
        log.flags = LogFlags::ALWAYS_RESTART;
        log.save(&mut file, true, false).unwrap();
        file.set_position(0);
        let loaded = UninstallLog::load(&mut file).unwrap();
        assert_eq!(loaded.records.len(), 4);
        assert_eq!(loaded.app_name, "My App");
        assert_eq!(loaded.flags, LogFlags::WIN64 | LogFlags::ALWAYS_RESTART);

        log.app_id = "Other".to_owned();
        file.set_position(0);
        assert_eq!(log.can_append_to(&mut file), None);
    }

    #[test]
    fn finds_damage() {
        let mut file = Cursor::new(Vec::new());
        log().save(&mut file, false, false).unwrap();
        for at in [0, 100, HEADER_SIZE, HEADER_SIZE + 20] {
            let mut data = file.get_ref().clone();
            data[at] ^= 1;
            assert!(matches!(
                UninstallLog::load(&mut &data[..]),
                Err(LoadError::Corrupt)
            ));
        }
    }

    #[test]
    fn reads_old_texts() {
        let record = Record {
            kind: 0x80,
            extra: 0,
            data: b"\x02ab\xfd\x01\0c\xfe\xfe\xff\xff\xffd\0\xffrest".to_vec(),
        };
        assert_eq!(record.texts::<4>(), ["ab", "c", "d", ""]);
    }

    #[test]
    fn app_id_fits_up_to_the_last_byte_of_its_field() {
        let mut header = Header([0; HEADER_SIZE]);
        for id in ["a".repeat(126), "a".repeat(127), "中".repeat(42)] {
            assert!(name_fits(&id));
            header.set_name(APP_ID, &id);
            assert_eq!(header.name(APP_ID), id);
        }
        assert!(!name_fits(&"a".repeat(128)));
        assert!(!name_fits(&format!("{}a", "中".repeat(42))));
    }

    #[test]
    fn cuts_long_names_between_characters() {
        let mut header = Header([0; HEADER_SIZE]);
        header.set_name(APP_ID, &"ä".repeat(100));
        assert_eq!(header.name(APP_ID), "ä".repeat(63));
        header.set_name(APP_ID, &"a".repeat(200));
        assert_eq!(header.name(APP_ID), "a".repeat(127));
    }
}
