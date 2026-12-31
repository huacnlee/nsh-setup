// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Reading and writing the settings and entries.

#[cfg(feature = "compress")]
use std::io::Write;
use std::io::{self, Read};

use lzma_rust2::Lzma2Reader;

use crate::{
    crypto::{EncryptionHeader, EncryptionUse, Key, Stream},
    model::Setup,
};

/// Identifies the format. It changes whenever the data model does.
const ID: &[u8; 16] = b"nsh-setup data 1";
#[cfg(feature = "compress")]
const PRESET: u32 = 6;
const DICT_SIZE: u32 = 8 << 20;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Writes a compiled script. `key` is needed when the header asks for full encryption.
///
/// # Errors
///
/// Returns an error when writing fails, or when a key is needed and missing.
#[cfg(feature = "compress")]
pub fn write(
    out: &mut dyn Write,
    setup: &Setup,
    encryption: &EncryptionHeader,
    key: Option<&Key>,
) -> io::Result<()> {
    let header = postcard::to_stdvec(encryption).map_err(io::Error::other)?;
    let body = postcard::to_stdvec(setup).map_err(io::Error::other)?;

    let mut options = lzma_rust2::Lzma2Options::with_preset(PRESET);
    options.lzma_options.dict_size = DICT_SIZE;
    let mut writer = lzma_rust2::Lzma2Writer::new(Vec::new(), options);
    writer.write_all(&body)?;
    let mut stored = writer.finish()?;
    if encryption.usage == EncryptionUse::Full {
        let key = key.ok_or_else(|| invalid("full encryption needs a key"))?;
        encryption.cipher(key, Stream::Data).apply(&mut stored);
    }

    out.write_all(ID)?;
    write_block(out, &header)?;
    write_block(out, &stored)
}

#[cfg(feature = "compress")]
fn write_block(out: &mut dyn Write, data: &[u8]) -> io::Result<()> {
    let len = u32::try_from(data.len()).map_err(|_| invalid("the setup data is too large"))?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(&crc32fast::hash(data).to_le_bytes())?;
    out.write_all(data)
}

fn read_block(input: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    let mut crc = [0; 4];
    input.read_exact(&mut len)?;
    input.read_exact(&mut crc)?;
    let len = u32::from_le_bytes(len);
    // `take` keeps a damaged length from allocating memory for data that is not there.
    let mut data = Vec::new();
    input.take(u64::from(len)).read_to_end(&mut data)?;
    if data.len() as u64 != u64::from(len) || crc32fast::hash(&data) != u32::from_le_bytes(crc) {
        return Err(invalid("the setup data is damaged"));
    }
    Ok(data)
}

/// The data of an installer whose settings may still be encrypted.
pub struct Sealed {
    /// How the installer is encrypted.
    pub encryption: EncryptionHeader,
    body: Vec<u8>,
}

impl Sealed {
    /// Reads the data that [`write`] wrote.
    ///
    /// # Errors
    ///
    /// Returns an error when reading fails, or when the data is damaged or of another version.
    pub fn read(input: &mut dyn Read) -> io::Result<Self> {
        let mut id = [0; ID.len()];
        input.read_exact(&mut id)?;
        if id != *ID {
            return Err(invalid("the setup data is not of this version"));
        }
        let encryption = postcard::from_bytes(&read_block(input)?)
            .map_err(|_| invalid("invalid encryption header"))?;
        Ok(Self {
            encryption,
            body: read_block(input)?,
        })
    }

    /// Whether [`open`](Self::open) needs a key.
    #[must_use]
    pub fn needs_key(&self) -> bool {
        self.encryption.usage == EncryptionUse::Full
    }

    /// Returns the compiled script.
    ///
    /// # Errors
    ///
    /// Returns an error when a key is needed and missing, or when the data is damaged.
    pub fn open(mut self, key: Option<&Key>) -> io::Result<Setup> {
        if self.needs_key() {
            let key = key.ok_or_else(|| invalid("the setup data is encrypted"))?;
            self.encryption
                .cipher(key, Stream::Data)
                .apply(&mut self.body);
        }
        let mut data = Vec::new();
        Lzma2Reader::new(self.body.as_slice(), DICT_SIZE, None).read_to_end(&mut data)?;
        postcard::from_bytes(&data).map_err(|_| invalid("invalid setup data"))
    }
}

#[cfg(all(test, feature = "compress"))]
mod tests {
    use super::*;
    use crate::model::{File, FileOptions, HeaderOptions, Task};

    fn sample() -> Setup {
        let mut setup = Setup::default();
        setup.header.app_name = "Größe 应用".to_owned();
        setup.header.options = HeaderOptions::CREATE_APP_DIR | HeaderOptions::WIZARD_BEVELS_HIDDEN;
        setup.files.push(File {
            dest_name: "{app}\\a.exe".to_owned(),
            location: Some(0),
            options: FileOptions::IGNORE_VERSION | FileOptions::EXTRACT_ARCHIVE,
            ..File::default()
        });
        setup.tasks.push(Task {
            name: "desktopicon".to_owned(),
            ..Task::default()
        });
        setup
    }

    #[test]
    fn round_trips() {
        let mut data = Vec::new();
        write(&mut data, &sample(), &EncryptionHeader::default(), None).unwrap();
        let sealed = Sealed::read(&mut data.as_slice()).unwrap();
        assert!(!sealed.needs_key());
        assert_eq!(sealed.open(None).unwrap(), sample());
    }

    #[test]
    fn encrypts_the_settings() {
        let (header, key) = EncryptionHeader::create(EncryptionUse::Full, "p", 5).unwrap();
        let mut data = Vec::new();
        write(&mut data, &sample(), &header, Some(&key)).unwrap();
        assert!(
            Sealed::read(&mut data.as_slice())
                .unwrap()
                .open(None)
                .is_err()
        );
        let sealed = Sealed::read(&mut data.as_slice()).unwrap();
        let key = sealed.encryption.unlock("p").unwrap();
        assert_eq!(sealed.open(Some(&key)).unwrap(), sample());
    }

    #[test]
    fn detects_damage() {
        let mut data = Vec::new();
        write(&mut data, &sample(), &EncryptionHeader::default(), None).unwrap();
        for at in 0..data.len() {
            let mut damaged = data.clone();
            damaged[at] ^= 0x40;
            assert!(Sealed::read(&mut damaged.as_slice()).is_err(), "byte {at}");
            assert!(Sealed::read(&mut &data[..at]).is_err(), "cut at {at}");
        }
    }
}
