// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The texts that an uninstaller has with it.
//!
//! They are at the end of its program, or in a file next to it when the program is signed.

use std::io::{self, Read, Seek, SeekFrom, Write};

use setup_format::model::{Header, HeaderOptions, Setup};

const TAIL_ID: [u8; 8] = *b"nshUnMsg";

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Takes from a script what its uninstaller needs: one language, and how the wizard looks.
fn for_uninstaller(setup: &Setup, language: usize) -> Setup {
    let header = &setup.header;
    let appearance = HeaderOptions::WIZARD_MODERN
        | HeaderOptions::WIZARD_BORDER_STYLED
        | HeaderOptions::WIZARD_KEEP_ASPECT_RATIO
        | HeaderOptions::WIZARD_BEVELS_HIDDEN;
    let mut language = setup.languages.get(language).cloned().unwrap_or_default();
    language.license_text = Vec::new();
    language.info_before_text = Vec::new();
    language.info_after_text = Vec::new();
    Setup {
        header: Header {
            wizard_size_percent_x: header.wizard_size_percent_x,
            wizard_size_percent_y: header.wizard_size_percent_y,
            wizard_dark_style: header.wizard_dark_style,
            wizard_theme: header.wizard_theme.clone(),
            wizard_back_color: header.wizard_back_color,
            wizard_back_color_dynamic_dark: header.wizard_back_color_dynamic_dark,
            wizard_light_control_styling: header.wizard_light_control_styling,
            options: header.options & appearance,
            ..Header::default()
        },
        languages: vec![language],
        ..Setup::default()
    }
}

/// Encodes the texts, as the file next to a signed uninstaller has them.
pub fn encode(setup: &Setup, language: usize) -> io::Result<Vec<u8>> {
    postcard::to_stdvec(&for_uninstaller(setup, language)).map_err(io::Error::other)
}

/// Decodes the texts of the file next to a signed uninstaller.
pub fn decode(data: &[u8]) -> io::Result<Setup> {
    postcard::from_bytes(data)
        .ok()
        .filter(|setup: &Setup| setup.languages.len() == 1)
        .ok_or_else(|| invalid("the messages of the uninstaller are damaged"))
}

/// Appends the texts to a program. `unique` makes the program differ from those of other apps.
pub fn append(program: &mut (impl Write + Seek), unique: &[u8], data: &[u8]) -> io::Result<()> {
    program.seek(SeekFrom::End(0))?;
    program.write_all(unique)?;
    program.write_all(data)?;
    program.write_all(&(data.len() as u64).to_le_bytes())?;
    program.write_all(&TAIL_ID)
}

/// Reads the texts at the end of a program.
pub fn read(program: &mut (impl Read + Seek)) -> io::Result<Setup> {
    const TAIL: u64 = 16;
    let missing = || invalid("the program has no messages of an uninstaller");
    let size = program.seek(SeekFrom::End(0))?;
    let end = size.checked_sub(TAIL).ok_or_else(missing)?;
    program.seek(SeekFrom::Start(end))?;
    let mut length = [0; 8];
    let mut id = [0; 8];
    program.read_exact(&mut length)?;
    program.read_exact(&mut id)?;
    let length = u64::from_le_bytes(length);
    let start = end
        .checked_sub(length)
        .filter(|_| id == TAIL_ID)
        .ok_or_else(missing)?;
    program.seek(SeekFrom::Start(start))?;
    let mut data = vec![0; length as usize];
    program.read_exact(&mut data)?;
    decode(&data)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use setup_format::model::Language;

    use super::*;

    #[test]
    fn keeps_one_language() -> io::Result<()> {
        let language = |name: &str| Language {
            name: name.to_owned(),
            messages: vec![format!("Hello from {name}")],
            license_text: vec![1, 2, 3],
            ..Language::default()
        };
        let setup = Setup {
            languages: vec![language("en"), language("nl")],
            ..Setup::default()
        };
        let mut program = Cursor::new(b"MZ program".to_vec());
        append(&mut program, b"unique", &encode(&setup, 1)?)?;
        let read = read(&mut program)?;
        assert_eq!(read.languages.len(), 1);
        assert_eq!(read.languages[0].messages, ["Hello from nl"]);
        assert!(read.languages[0].license_text.is_empty());
        Ok(())
    }

    #[test]
    fn refuses_other_files() {
        assert!(read(&mut Cursor::new(b"MZ".to_vec())).is_err());
        let mut damaged = vec![0xff; 40];
        damaged.extend(u64::MAX.to_le_bytes());
        damaged.extend(TAIL_ID);
        assert!(read(&mut Cursor::new(damaged)).is_err());
    }
}
