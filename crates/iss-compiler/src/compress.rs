// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The compression of the files that an installer has in it.

use std::{
    fs::File,
    io::{self, BufWriter, Read, Seek, SeekFrom},
    path::PathBuf,
    time::SystemTime,
};

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use setup_format::{
    chunk::{ChunkInfo, ChunkWriter, Compression, OpenChunk, Slice, SliceProvider},
    crypto::{EncryptionHeader, Key},
    issig::{self, PublicKey, VerifyError},
    model::{CompressMethod, LocationFlags, VerificationKind},
};
use sha2::{Digest, Sha256};

use crate::{
    compiler::{Compiler, Progress},
    error::{Failure, Result, abort, message},
    files::{Sign, TimeStamp},
    path, pe,
    settings::{Level, LzmaLevel, Settings, Touch},
};

/// From 1601, where a `FILETIME` starts, to 1970.
const UNIX_EPOCH_SECONDS: i64 = 11_644_473_600;
const TICKS_PER_SECOND: i64 = 10_000_000;

/// How installers are encrypted, with the key for it.
#[derive(Default)]
pub(crate) struct Encryption {
    pub header: EncryptionHeader,
    pub key: Option<Key>,
}

/// Where the compressed files go.
pub(crate) enum Destination<'a> {
    /// Into the installer, from its end.
    Program(&'a mut File),
    /// Into `.bin` files, the first of which leaves room for others on its disk.
    Slices { reserve: u64 },
}

/// The name of a `.bin` file.
fn slice_name(base: &str, slice: u32, per_disk: u32) -> String {
    format!("{base}-{}.bin", slice_label(slice, per_disk))
}

/// The number of the disk, with a letter for the slice where a disk has several.
pub(crate) fn slice_label(slice: u32, per_disk: u32) -> String {
    let disk = slice / per_disk + 1;
    if per_disk == 1 {
        return disk.to_string();
    }
    let letter = u8::try_from(slice % per_disk)
        .unwrap_or(0)
        .saturating_add(b'a');
    format!("{disk}{}", char::from(letter))
}

/// The compression that the directives ask for.
fn compression(settings: &Settings) -> Compression {
    let mut compression = match settings.level {
        Level::Number(level) => Compression::new(settings.method, level),
        Level::Lzma(level) => {
            let mut compression = Compression::new(settings.method, 6);
            let (dict_size, fast_bytes) = match level {
                LzmaLevel::Fast => (32 << 10, 32),
                LzmaLevel::Normal => (2 << 20, 32),
                LzmaLevel::Max => (8 << 20, 64),
                LzmaLevel::Ultra => (32 << 20, 64),
                LzmaLevel::Ultra64 => (64 << 20, 64),
            };
            compression.dict_size = Some(dict_size);
            compression.fast_bytes = Some(fast_bytes);
            compression.fast_algorithm = Some(level == LzmaLevel::Fast);
            compression.binary_tree = Some(level != LzmaLevel::Fast);
            compression
        }
    };
    match settings.method {
        CompressMethod::Lzma | CompressMethod::Lzma2 => {
            let lzma = &settings.lzma;
            compression.dict_size = lzma.dictionary_size.or(compression.dict_size);
            compression.fast_bytes = lzma.fast_bytes.or(compression.fast_bytes);
            compression.fast_algorithm = lzma.fast_algorithm.or(compression.fast_algorithm);
            compression.binary_tree = lzma.binary_tree.or(compression.binary_tree);
            compression.block_size = lzma.block_size;
            // LZMA in its first version has no blocks.
            if settings.method == CompressMethod::Lzma2 && !settings.single_thread {
                compression.threads = lzma.block_threads.unwrap_or(1);
            }
        }
        CompressMethod::Zstd => compression.threads = settings.zstd_threads,
        _ => {}
    }
    compression
}

/// Changes a time stamp as the `Touch...` directives say. Both times are in the same time zone.
fn touch(time: NaiveDateTime, now: NaiveDateTime, settings: &Settings) -> Option<NaiveDateTime> {
    let date = match settings.touch_date {
        Touch::None => time.date(),
        Touch::Current => now.date(),
        Touch::Explicit(year, month, day) => {
            NaiveDate::from_ymd_opt(year.into(), month.into(), day.into())?
        }
    };
    let time = match settings.touch_time {
        Touch::None => time.time(),
        // The time has milliseconds in Windows, and nothing below.
        Touch::Current => now
            .time()
            .with_nanosecond(now.nanosecond() / 1_000_000 * 1_000_000)?,
        Touch::Explicit(hour, minute, second) => {
            NaiveTime::from_hms_opt(hour.into(), minute.into(), second.into())?
        }
    };
    Some(date.and_time(time))
}

/// The time stamp that a file is stored with, as a `FILETIME`.
fn time_stamp(
    modified: SystemTime,
    now: SystemTime,
    touched: bool,
    settings: &Settings,
) -> Option<u64> {
    let naive = |time: SystemTime| {
        if settings.time_stamps_in_utc {
            DateTime::<Utc>::from(time).naive_utc()
        } else {
            DateTime::<Local>::from(time).naive_local()
        }
    };
    let mut time = naive(modified);
    if touched {
        time = touch(time, naive(now), settings)?;
    }
    let utc = time.and_utc();
    let ticks = (utc.timestamp() + UNIX_EPOCH_SECONDS) * TICKS_PER_SECOND
        + i64::from(utc.timestamp_subsec_nanos() / 100);
    let rounding = i64::from(settings.time_stamp_rounding) * TICKS_PER_SECOND;
    let ticks = if rounding > 0 {
        ticks - ticks % rounding
    } else {
        ticks
    };
    u64::try_from(ticks).ok()
}

/// A `FILETIME` as the manifest has it.
pub(crate) fn time_stamp_text(time_stamp: u64, in_utc: bool) -> String {
    let suffix = if in_utc { " UTC" } else { "" };
    if time_stamp == 0 {
        return format!("(not stored){suffix}");
    }
    let ticks = i64::try_from(time_stamp).unwrap_or(i64::MAX);
    let nanos = (ticks % TICKS_PER_SECOND * 100) as u32;
    match DateTime::from_timestamp(ticks / TICKS_PER_SECOND - UNIX_EPOCH_SECONDS, nanos) {
        Some(time) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}{suffix}",
            time.year(),
            time.month(),
            time.day(),
            time.hour(),
            time.minute(),
            time.second(),
            time.timestamp_subsec_millis(),
        ),
        None => format!("(invalid){suffix}"),
    }
}

fn failed(error: io::Error) -> Failure {
    ispp::system_message(&error).into()
}

/// Between chunks, or in one.
enum State<'a> {
    Between(ChunkWriter<'a>),
    In {
        chunk: OpenChunk<'a>,
        /// The first file of the chunk.
        first: usize,
        /// Whether the chunk is compressed and encrypted.
        flags: LocationFlags,
    },
}

impl Compiler<'_> {
    /// Compresses the source files, and records where each is.
    pub(crate) fn compress_files(
        &mut self,
        encryption: &Encryption,
        destination: Destination<'_>,
    ) -> Result<()> {
        let provider = self.slices(destination)?;
        let result = self.compress_into(provider, encryption);
        self.host.progress(Progress::default());
        result
    }

    fn slices<'a>(&self, destination: Destination<'a>) -> Result<SliceProvider<'a>> {
        let s = &self.settings;
        let slice_size = s.disk_slice_size;
        let (dir, base) = (path::on_disk(&s.output_dir), s.output_base_filename.clone());
        let (spanning, per_disk) = (s.disk_spanning, s.slices_per_disk);
        let (mut program, reserve) = match destination {
            Destination::Program(file) => (Some(file), 0),
            Destination::Slices { reserve } => (None, reserve),
        };
        if spanning && reserve >= slice_size {
            abort!(NOT_ENOUGH_SPACE_ON_FIRST_DISK);
        }
        Ok(Box::new(move |slice| {
            if slice > 0 && !spanning {
                return Err(io::Error::other(message!(
                    MUST_USE_DISK_SPANNING,
                    slice_size
                )));
            }
            if let Some(file) = program.take() {
                let start = file.seek(SeekFrom::End(0))?;
                let capacity = slice_size.saturating_sub(start);
                return Ok(Slice {
                    file: Box::new(BufWriter::new(file)),
                    capacity,
                    standalone: false,
                });
            }
            let name: PathBuf = dir.join(slice_name(&base, slice, per_disk));
            let file = BufWriter::new(File::create(name)?);
            let capacity = if slice == 0 {
                slice_size - reserve
            } else {
                slice_size
            };
            Ok(Slice {
                file: Box::new(file),
                capacity,
                standalone: true,
            })
        }))
    }

    fn compress_into(
        &mut self,
        provider: SliceProvider<'_>,
        encryption: &Encryption,
    ) -> Result<()> {
        const CHUNK_FLAGS: LocationFlags =
            LocationFlags::CHUNK_COMPRESSED.union(LocationFlags::CHUNK_ENCRYPTED);
        let keys = self
            .setup
            .issig_keys
            .iter()
            .map(|key| PublicKey::new(&key.public_x, &key.public_y));
        let keys: Vec<PublicKey> = keys.collect::<std::result::Result<_, _>>()?;
        let method = compression(&self.settings);
        let now = SystemTime::now();
        let mut progress = Progress {
            done: 0,
            total: self.sources.iter().map(|source| source.size).sum(),
        };

        let mut state = State::Between(ChunkWriter::new(provider).map_err(failed)?);
        for index in 0..self.sources.len() {
            let source = self.sources[index].clone();
            self.sign_source(&source.path, source.sign)?;
            self.report_source(index)?;

            let on_disk = path::on_disk(&source.path);
            let mut file = File::open(&on_disk).map_err(failed)?;
            let metadata = file.metadata().map_err(failed)?;
            let expected = match source.verification.kind {
                VerificationKind::None => None,
                VerificationKind::Hash => Some(source.verification.hash),
                VerificationKind::IsSig => {
                    let allowed = &source.verification.allowed_keys;
                    let allowed: Vec<PublicKey> = if allowed.is_empty() {
                        keys.clone()
                    } else {
                        allowed
                            .iter()
                            .filter_map(|index| keys.get(*index as usize).cloned())
                            .collect()
                    };
                    Some(self.verify_signature(index, &source.path, metadata.len(), &allowed)?)
                }
            };

            let flags = self.setup.locations[index].flags & CHUNK_FLAGS;
            let (mut chunk, first) = match state {
                State::In {
                    chunk,
                    first,
                    flags: open,
                } if self.settings.solid && !source.solid_break && open == flags => (chunk, first),
                state => {
                    let writer = self.end_chunk(state, index)?;
                    let method = if flags.contains(LocationFlags::CHUNK_COMPRESSED) {
                        method
                    } else {
                        Compression::new(CompressMethod::Stored, 0)
                    };
                    let key = encryption
                        .key
                        .as_ref()
                        .filter(|_| flags.contains(LocationFlags::CHUNK_ENCRYPTED));
                    let chunk = writer.start(&method, key.map(|key| (&encryption.header, key)));
                    (chunk.map_err(failed)?, index)
                }
            };

            let location = &mut self.setup.locations[index];
            location.chunk_suboffset = chunk.len();
            location.original_size = metadata.len();
            location.time_stamp = 0;
            if source.time_stamp != TimeStamp::None {
                let touched = source.time_stamp == TimeStamp::Touch;
                location.time_stamp = metadata
                    .modified()
                    .ok()
                    .and_then(|modified| time_stamp(modified, now, touched, &self.settings))
                    .ok_or_else(|| format!("The time stamp of \"{}\" is invalid", source.path))?;
                location.flags.set(
                    LocationFlags::TIME_STAMP_IN_UTC,
                    self.settings.time_stamps_in_utc,
                );
            }

            let mut hash = Sha256::new();
            let mut left = metadata.len();
            let mut buffer = vec![0; 1 << 16];
            while left > 0 {
                let len = usize::try_from(left)
                    .unwrap_or(usize::MAX)
                    .min(buffer.len());
                file.read_exact(&mut buffer[..len]).map_err(failed)?;
                hash.update(&buffer[..len]);
                chunk.add(&buffer[..len]).map_err(failed)?;
                left -= len as u64;
                progress.done += len as u64;
                if !self.host.progress(progress) {
                    return Err(Failure::Aborted);
                }
            }
            let hash: [u8; 32] = hash.finalize().into();
            self.setup.locations[index].sha256 = hash;
            if let Some(expected) = expected {
                if hash != expected {
                    return Err(verification_failed(
                        &source.path,
                        message!(VERIFICATION_FILE_HASH_INCORRECT),
                    ));
                }
                self.status(&message!(STATUS_VERIFIED))?;
            }
            state = State::In {
                chunk,
                first,
                flags,
            };
        }
        let writer = self.end_chunk(state, self.sources.len())?;
        writer.finish().map_err(failed)
    }

    /// Ends a chunk, and records where it is for the files in it, which end before `end`.
    fn end_chunk<'a>(&mut self, state: State<'a>, end: usize) -> Result<ChunkWriter<'a>> {
        let (chunk, first) = match state {
            State::Between(writer) => return Ok(writer),
            State::In { chunk, first, .. } => (chunk, first),
        };
        let (writer, info) = chunk.finish().map_err(failed)?;
        let ChunkInfo {
            first_slice,
            last_slice,
            start_offset,
            compressed_size,
            ..
        } = info;
        for location in &mut self.setup.locations[first..end] {
            location.first_slice = first_slice;
            location.last_slice = last_slice;
            location.start_offset = start_offset;
            location.chunk_compressed_size = compressed_size;
        }
        Ok(writer)
    }

    fn sign_source(&mut self, source: &str, sign: Sign) -> Result<()> {
        if sign == Sign::None || (sign == Sign::Check && self.settings.no_sign_check) {
            return Ok(());
        }
        let on_disk = path::on_disk(source);
        let is_signed = sign != Sign::Yes
            && pe::signature(&std::fs::read(&on_disk).map_err(failed)?)
                .is_some_and(|(_, size)| size != 0);
        match sign {
            Sign::Check if !is_signed => abort!(SOURCE_FILE_NOT_SIGNED, source),
            Sign::Once if is_signed => {
                self.status(&message!(STATUS_SOURCE_FILE_ALREADY_SIGNED, source))
            }
            Sign::Yes | Sign::Once => {
                self.status(&message!(STATUS_SIGNING_SOURCE_FILE, source))?;
                self.sign(&on_disk)
            }
            _ => Ok(()),
        }
    }

    fn report_source(&mut self, index: usize) -> Result<()> {
        let (source, location) = (&self.sources[index].path, &self.setup.locations[index]);
        let compressed = location.flags.contains(LocationFlags::CHUNK_COMPRESSED);
        let status = if location.flags.contains(LocationFlags::VERSION_INFO_VALID) {
            let part = |shift: u32| (location.file_version >> shift) as u16;
            let (major, minor, build, revision) = (part(48), part(32), part(16), part(0));
            if compressed {
                message!(
                    STATUS_FILES_COMPRESSING_VERSION,
                    source,
                    major,
                    minor,
                    build,
                    revision
                )
            } else {
                message!(
                    STATUS_FILES_STORING_VERSION,
                    source,
                    major,
                    minor,
                    build,
                    revision
                )
            }
        } else if compressed {
            message!(STATUS_FILES_COMPRESSING, source)
        } else {
            message!(STATUS_FILES_STORING, source)
        };
        self.status(&status)
    }

    /// Verifies the signature file of a source, and returns the digest that the source must have.
    fn verify_signature(
        &mut self,
        index: usize,
        source: &str,
        size: u64,
        allowed: &[PublicKey],
    ) -> Result<[u8; 32]> {
        let signature = format!("{source}.issig");
        let name = path::name(&signature);
        let Ok(text) = std::fs::read(path::on_disk(&signature)) else {
            return Err(verification_failed(
                source,
                message!(VERIFICATION_SIGNATURE_DOESNT_EXIST, name),
            ));
        };
        let signed = issig::verify(issig::decode(&text), allowed).map_err(|error| {
            let reason = match error {
                VerifyError::KeyNotFound => message!(VERIFICATION_KEY_NOT_FOUND, name),
                VerifyError::Bad => message!(VERIFICATION_SIGNATURE_BAD, name),
                _ => message!(VERIFICATION_SIGNATURE_MALFORMED, name),
            };
            verification_failed(source, reason)
        })?;
        if !signed.file_name.is_empty() && !path::same(path::name(source), &signed.file_name) {
            return Err(verification_failed(
                source,
                message!(VERIFICATION_FILE_NAME_INCORRECT),
            ));
        }
        if signed.size != size {
            return Err(verification_failed(
                source,
                message!(VERIFICATION_FILE_SIZE_INCORRECT),
            ));
        }
        self.sources[index].key_id = signed.key_id;
        Ok(signed.hash)
    }
}

fn verification_failed(source: &str, reason: String) -> Failure {
    message!(SOURCE_FILE_VERIFICATION_FAILED, source, reason).into()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn names_slices() {
        assert_eq!(slice_name("setup", 2, 1), "setup-3.bin");
        assert_eq!(slice_name("setup", 3, 2), "setup-2b.bin");
    }

    #[test]
    fn rounds_and_touches_time_stamps() {
        let mut settings = Settings::default();
        // 2026-07-08 09:10:11.5 UTC.
        let modified = SystemTime::UNIX_EPOCH + Duration::from_millis(1_783_501_811_500);
        let text = |settings: &Settings, touched| {
            time_stamp_text(
                time_stamp(modified, modified, touched, settings).unwrap(),
                true,
            )
        };
        assert_eq!(text(&settings, true), "2026-07-08 09:10:10.000 UTC");
        settings.time_stamp_rounding = 0;
        settings.touch_time = Touch::Explicit(1, 2, 3);
        assert_eq!(text(&settings, false), "2026-07-08 09:10:11.500 UTC");
        assert_eq!(text(&settings, true), "2026-07-08 01:02:03.000 UTC");
        settings.touch_date = Touch::Explicit(2000, 1, 31);
        settings.touch_time = Touch::Current;
        assert_eq!(text(&settings, true), "2000-01-31 09:10:11.500 UTC");
        assert_eq!(time_stamp_text(0, true), "(not stored) UTC");
    }
}
