// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! 7-Zip archives, extracted without a library of 7-Zip.
//!
//! As in the original, archives with a password and those with the methods Deflate, BZip2, Zstandard or PPMd are not
//! supported.

use std::{
    fs,
    io::{self, Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
};

use setup_win::{Code, files};
use sevenz_rust2::{ArchiveEntry, ArchiveReader, Error as DecoderError, Password};

use super::{OnExtraction, make_writable};
use crate::{
    Error, Result,
    app::{Cx, yes_no},
    path,
};

const SHARE_READ: u32 = 1;

/// Why the extraction stopped.
enum Failure {
    /// The one who hears of the progress wants it.
    Aborted,
    /// Windows failed to do something with a file of the destination.
    Windows(&'static str, Code),
    Decoder(DecoderError),
}

/// Whether an archive ends before its header, which is at the end, does.
fn is_cut(archive: &mut fs::File) -> io::Result<bool> {
    let mut start = [0; 32];
    let length = archive.metadata()?.len();
    let mut read = 0;
    while let count @ 1.. = archive.read(&mut start[read..])? {
        read += count;
    }
    archive.rewind()?;
    if read < start.len() {
        return Ok(read == 0 || start.starts_with(b"7z\xbc\xaf\x27\x1c"));
    }
    let number = |at: usize| {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(&start[at..at + 8]);
        u64::from_le_bytes(bytes)
    };
    let end = 32u64.saturating_add(number(12)).saturating_add(number(20));
    Ok(start.starts_with(b"7z\xbc\xaf\x27\x1c") && end > length)
}

fn code_of(error: &io::Error) -> Code {
    Code(error.raw_os_error().unwrap_or_default() as u32)
}

/// The text for the log and the message for an error of the decoder.
fn describe(error: &DecoderError) -> (&'static str, &'static str) {
    const CORRUPTED: &str = "ArchiveIsCorrupted";
    const UNSUPPORTED: &str = "ArchiveUnsupportedFormat";
    match error {
        DecoderError::BadSignature(_) => ("not an archive", UNSUPPORTED),
        DecoderError::UnsupportedVersion { .. }
        | DecoderError::ExternalUnsupported
        | DecoderError::UnsupportedCompressionMethod(_)
        | DecoderError::Unsupported(_)
        | DecoderError::PasswordRequired => ("decoder doesn't support this archive", UNSUPPORTED),
        DecoderError::ChecksumVerificationFailed | DecoderError::NextHeaderCrcMismatch => {
            ("CRC error", CORRUPTED)
        }
        DecoderError::Io(error, _) => match error.get_ref().map(ToString::to_string) {
            Some(text) if text.to_lowercase().contains("checksum") => ("CRC error", CORRUPTED),
            _ if error.kind() == io::ErrorKind::UnexpectedEof => {
                ("Unexpected end of archive", CORRUPTED)
            }
            _ => ("Data error", CORRUPTED),
        },
        _ => ("archive corrupt", CORRUPTED),
    }
}

/// Where the files go.
struct Extraction<'a, 'b> {
    cx: &'a mut Cx<'b>,
    archive_name: &'a str,
    /// With a backslash at the end.
    dest: String,
    full_paths: bool,
    on_progress: &'a mut OnExtraction<'a>,
    progress: u64,
    maximum: u64,
}

impl Extraction<'_, '_> {
    fn report(&mut self, name: &str) -> std::result::Result<(), Failure> {
        let numbers = [self.progress, self.maximum];
        let [progress, maximum] = numbers.map(|number| i64::try_from(number).unwrap_or(i64::MAX));
        let goes_on = (self.on_progress)(self.cx, self.archive_name, name, progress, maximum);
        // As in the original, an error stops the extraction as well.
        if !goes_on.unwrap_or_default() {
            return Err(Failure::Aborted);
        }
        if self.cx.processes_messages {
            self.cx.ui.process();
        }
        Ok(())
    }

    fn create_dir(&self, name: &str) {
        if let Some(dir) = path::combine_safely(&self.dest, name) {
            // When this fails, so do the files in it.
            let _ = files::create_dir(&dir);
        }
    }

    fn extract(
        &mut self,
        entry: &ArchiveEntry,
        data: &mut dyn Read,
    ) -> std::result::Result<(), Failure> {
        let is_dir = entry.is_directory();
        if is_dir && !self.full_paths {
            return Ok(());
        }
        let name = entry.name();
        let mut shown = name.replace(['\r', '\n'], "_");
        if shown.is_empty() {
            shown.push('_');
        }
        let end = if is_dir && !shown.ends_with('/') {
            "/"
        } else {
            ""
        };
        self.cx.log(format!("- {shown}{end}"));
        if !is_dir {
            self.report(name)?;
        }
        let place = match self.full_paths {
            true => {
                for (at, _) in name.match_indices('/') {
                    self.create_dir(&name[..at].replace('/', "\\"));
                }
                name.replace('/', "\\")
            }
            false => name.rsplit('/').next().unwrap_or_default().to_owned(),
        };
        if is_dir {
            self.create_dir(&place);
            return Ok(());
        }
        let open_failed = |code| Failure::Windows("cannot open output file", code);
        let place = path::combine_safely(&self.dest, &place).ok_or_else(|| open_failed(Code(5)))?;
        make_writable(&place);
        let mut file = fs::File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(SHARE_READ)
            .open(&place)
            .map_err(|error| open_failed(code_of(&error)))?;
        if let Err(error) = copy(data, &mut file) {
            drop(file);
            // What is there is not the file.
            let _ = files::delete(&place);
            return Err(error);
        }
        files::set_times(
            &file,
            entry
                .has_creation_date
                .then(|| u64::from(entry.creation_date())),
            entry
                .has_last_modified_date
                .then(|| u64::from(entry.last_modified_date())),
        );
        drop(file);
        if entry.has_windows_attributes {
            // The upper half can have the mode of another system.
            let attributes = match entry.windows_attributes() {
                bits if bits & 0xf000_0000 != 0 => bits & 0x7fff,
                bits => bits,
            };
            // As in the original, a failure is of no consequence.
            let _ = files::set_attributes(&place, files::Attributes(attributes));
        }
        self.progress += entry.size;
        if self.progress == self.maximum {
            self.report(name)?;
        }
        Ok(())
    }

    fn extract_all(&mut self, mut archive: fs::File) -> std::result::Result<(), Failure> {
        if is_cut(&mut archive).map_err(|error| Failure::Decoder(error.into()))? {
            let error = io::Error::from(io::ErrorKind::UnexpectedEof);
            return Err(Failure::Decoder(error.into()));
        }
        let mut reader =
            ArchiveReader::new(archive, Password::empty()).map_err(Failure::Decoder)?;
        let entries = reader.archive().files.clone();
        self.maximum = entries
            .iter()
            .filter(|entry| !entry.is_directory())
            .map(|entry| entry.size)
            .sum();
        // The decoder leaves those without data for the end, but they keep their place here.
        let mut left = entries.iter().peekable();
        let mut failure = None;
        let result = reader.for_each_entries(|entry, data| {
            if !entry.has_stream {
                return Ok(true);
            }
            let result = (|| {
                while let Some(empty) = left.next_if(|entry| !entry.has_stream) {
                    self.extract(empty, &mut io::empty())?;
                }
                left.next();
                self.extract(entry, data)
            })();
            result.map(|()| true).map_err(|error| {
                failure = Some(error);
                DecoderError::Other("stopped".into())
            })
        });
        if let Some(failure) = failure {
            return Err(failure);
        }
        result.map_err(Failure::Decoder)?;
        left.try_for_each(|entry| self.extract(entry, &mut io::empty()))
    }
}

fn copy(data: &mut dyn Read, file: &mut fs::File) -> std::result::Result<(), Failure> {
    let mut buffer = vec![0; 1 << 16];
    loop {
        match data.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(length) => file
                .write_all(&buffer[..length])
                .map_err(|error| Failure::Windows("cannot write output file", code_of(&error)))?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(Failure::Decoder(error.into())),
        }
    }
}

impl Cx<'_> {
    fn log_basic_error(&mut self, what: &str, code: Code) {
        self.log(format!("ERROR: {what}"));
        self.log(format!(
            "System error code: {} : {}.",
            code.0,
            code.describe()
        ));
    }

    /// Extracts a 7-Zip archive without the library.
    pub fn extract_basic_archive(
        &mut self,
        archive: &str,
        dest: &str,
        password: &str,
        full_paths: bool,
        on_progress: &mut OnExtraction<'_>,
    ) -> Result<()> {
        self.log_archive_mode();
        let wrong = match () {
            () if archive.is_empty() => "ArchiveFileName",
            () if dest.is_empty() => "DestDir",
            () if !password.is_empty() => "Password",
            () => "",
        };
        if !wrong.is_empty() {
            return Err(self.internal_error(format!("Extract7ZipArchive: Invalid {wrong} value")));
        }
        self.log(format!(
            "Extracting 7-Zip archive {archive} to {}. Full paths? {}",
            path::remove_backslash_unless_root(dest),
            yes_no(full_paths)
        ));
        if crate::files::force_directories(dest).is_err() {
            self.log("ERROR: Failed to create destination directory");
            return Err(self.messages.error("ErrorCreatingDir", &[dest]));
        }
        let super_archive = self.super_path(archive, "Extract7ZipArchive")?;
        let super_dest = self.super_path(dest, "Extract7ZipArchive")?;
        let file = fs::File::options()
            .read(true)
            .share_mode(SHARE_READ)
            .open(&super_archive)
            .map_err(|error| {
                let code = code_of(&error);
                self.log_basic_error("cannot open input file", code);
                self.windows_error("Extract", code)
            })?;
        let result = Extraction {
            cx: self,
            archive_name: path::name(archive),
            dest: path::add_backslash(&super_dest),
            full_paths,
            on_progress: &mut |cx, archive, file, progress, maximum| {
                on_progress(cx, archive, file, progress, maximum)
            },
            progress: 0,
            maximum: 0,
        }
        .extract_all(file);
        match result {
            Ok(()) => {
                self.log("Everything is Ok");
                Ok(())
            }
            Err(Failure::Aborted) => {
                self.log("ERROR: break from progress callback");
                Err(Error::Abort)
            }
            Err(Failure::Windows(what, code)) => {
                self.log_basic_error(what, code);
                // The number of 7-Zip for any failure.
                self.log("ERROR: 11");
                Err(self.windows_error("Extract", code))
            }
            Err(Failure::Decoder(error)) => {
                let (text, message) = describe(&error);
                self.log(format!("ERROR: {text}"));
                Err(self.messages.get(message).into())
            }
        }
    }
}
