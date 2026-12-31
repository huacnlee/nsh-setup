// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The data of files, in compressed chunks that may span several disk slices.
//!
//! A chunk holds the files that are compressed together: one, or all of them with `SolidCompression`.

#[cfg(feature = "compress")]
use std::io::Write;
use std::io::{self, Read, Seek, SeekFrom};

use lzma_rust2::Lzma2Reader;
#[cfg(feature = "compress")]
use lzma_rust2::{EncodeMode, LzmaOptions, MfType};

use crate::{
    crypto::{Cipher, EncryptionHeader, Key, Stream},
    model::{CompressMethod, Location, LocationFlags},
};

/// Starts every chunk.
const CHUNK_ID: [u8; 4] = *b"nsc\x1a";
/// Starts every slice that is a file of its own, followed by the size of the file.
const SLICE_ID: [u8; 8] = *b"nshdsk1\x1a";
const SLICE_HEADER_SIZE: u64 = 16;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// A file that a slice is written to.
#[cfg(feature = "compress")]
pub trait SliceFile: Write + Seek {}

#[cfg(feature = "compress")]
impl<T: Write + Seek> SliceFile for T {}

/// Room for the data of files.
#[cfg(feature = "compress")]
pub struct Slice<'a> {
    /// Where to write, positioned at the start of the room.
    pub file: Box<dyn SliceFile + 'a>,
    /// How many bytes there is room for.
    pub capacity: u64,
    /// Whether the slice is a `.bin` file of its own, rather than a part of the installer.
    pub standalone: bool,
}

/// Provides the slices, by their number from 0. An error ends the compile, for example when one slice is not enough and
/// `DiskSpanning` is off.
#[cfg(feature = "compress")]
pub type SliceProvider<'a> = Box<dyn FnMut(u32) -> io::Result<Slice<'a>> + 'a>;

/// Writes across slices.
#[cfg(feature = "compress")]
struct Slices<'a> {
    provider: SliceProvider<'a>,
    current: Slice<'a>,
    index: u32,
    position: u64,
}

#[cfg(feature = "compress")]
impl<'a> Slices<'a> {
    fn new(mut provider: SliceProvider<'a>) -> io::Result<Self> {
        let current = provider(0)?;
        let mut slices = Self {
            provider,
            current,
            index: 0,
            position: 0,
        };
        slices.start()?;
        Ok(slices)
    }

    fn start(&mut self) -> io::Result<()> {
        self.position = 0;
        if self.current.standalone {
            self.current.file.write_all(&SLICE_ID)?;
            self.current.file.write_all(&[0; 8])?;
            self.position = SLICE_HEADER_SIZE;
        }
        Ok(())
    }

    fn end(&mut self) -> io::Result<()> {
        if self.current.standalone {
            self.current
                .file
                .seek(SeekFrom::Start(SLICE_ID.len() as u64))?;
            self.current.file.write_all(&self.position.to_le_bytes())?;
        }
        self.current.file.flush()
    }

    fn left(&self) -> u64 {
        self.current.capacity.saturating_sub(self.position)
    }

    fn advance(&mut self) -> io::Result<()> {
        self.end()?;
        self.index += 1;
        self.current = (self.provider)(self.index)?;
        self.start()?;
        if self.left() == 0 {
            Err(invalid("a disk slice has no room"))
        } else {
            Ok(())
        }
    }

    fn write_all(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            if self.left() == 0 {
                self.advance()?;
            }
            let len = usize::try_from(self.left())
                .unwrap_or(usize::MAX)
                .min(data.len());
            self.current.file.write_all(&data[..len])?;
            self.position += len as u64;
            data = &data[len..];
        }
        Ok(())
    }
}

/// Encrypts and counts what a compressor writes.
#[cfg(feature = "compress")]
struct Sink<'a> {
    slices: Slices<'a>,
    cipher: Option<Cipher>,
    written: u64,
}

#[cfg(feature = "compress")]
impl Write for Sink<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match &mut self.cipher {
            Some(cipher) => {
                let mut data = data.to_vec();
                cipher.apply(&mut data);
                self.slices.write_all(&data)?;
            }
            None => self.slices.write_all(data)?,
        }
        self.written += data.len() as u64;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// How chunks are compressed.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Compression {
    /// The method. [`CompressMethod::Lzma`] and [`CompressMethod::Lzma2`] are stored alike.
    pub method: CompressMethod,
    /// The level, in the method's own scale. For LZMA it is the preset, 0 to 9.
    pub level: i32,
    /// The size of the LZMA dictionary in bytes, or `None` for that of the level.
    pub dict_size: Option<u32>,
    /// How long a match is that LZMA settles for: 5 to 273, or `None` for that of the level.
    pub fast_bytes: Option<u32>,
    /// Whether LZMA uses its fast algorithm, or `None` for that of the level.
    pub fast_algorithm: Option<bool>,
    /// Whether LZMA finds matches with a binary tree rather than a hash chain, or `None` for the way of the level.
    pub binary_tree: Option<bool>,
    /// How many threads LZMA and Zstandard may use. With LZMA, more than one splits the data into blocks, which costs some compression.
    pub threads: u32,
    /// The size of these blocks, or `None` for four times that of the dictionary.
    pub block_size: Option<u32>,
}

impl Compression {
    /// Compression with a method and level, on one thread.
    #[must_use]
    pub fn new(method: CompressMethod, level: i32) -> Self {
        Self {
            method,
            level,
            dict_size: None,
            fast_bytes: None,
            fast_algorithm: None,
            binary_tree: None,
            threads: 1,
            block_size: None,
        }
    }
}

#[cfg(feature = "compress")]
enum Encoder<'a> {
    Stored(Sink<'a>),
    Zip(flate2::write::DeflateEncoder<Sink<'a>>),
    Bzip(bzip2::write::BzEncoder<Sink<'a>>),
    Lzma(Box<lzma_rust2::Lzma2Writer<Sink<'a>>>),
    LzmaMt(Box<lzma_rust2::Lzma2WriterMt<Sink<'a>>>),
    Zstd(zstd::Encoder<'static, Sink<'a>>),
}

#[cfg(feature = "compress")]
impl<'a> Encoder<'a> {
    fn new(mut sink: Sink<'a>, compression: &Compression) -> io::Result<Self> {
        let level = u32::try_from(compression.level).unwrap_or(0);
        Ok(match compression.method {
            CompressMethod::Stored => Self::Stored(sink),
            CompressMethod::Zip => {
                let level = flate2::Compression::new(level.min(9));
                Self::Zip(flate2::write::DeflateEncoder::new(sink, level))
            }
            CompressMethod::Bzip => {
                let level = bzip2::Compression::new(level.clamp(1, 9));
                Self::Bzip(bzip2::write::BzEncoder::new(sink, level))
            }
            CompressMethod::Lzma | CompressMethod::Lzma2 => {
                let mut options = lzma_rust2::Lzma2Options::with_preset(level.min(9));
                if let Some(size) = compression.dict_size {
                    options.lzma_options.dict_size = size.max(4096);
                }
                let lzma = &mut options.lzma_options;
                if let Some(len) = compression.fast_bytes {
                    lzma.nice_len = len.clamp(LzmaOptions::NICE_LEN_MIN, LzmaOptions::NICE_LEN_MAX);
                }
                if let Some(fast) = compression.fast_algorithm {
                    lzma.mode = if fast {
                        EncodeMode::Fast
                    } else {
                        EncodeMode::Normal
                    };
                }
                if let Some(tree) = compression.binary_tree {
                    lzma.mf = if tree { MfType::Bt4 } else { MfType::Hc4 };
                }
                let dict_size = lzma.dict_size;
                sink.write_all(&dict_size.to_le_bytes())?;
                if compression.threads > 1 {
                    let block = compression
                        .block_size
                        .map_or(u64::from(dict_size) * 4, u64::from)
                        .max(1 << 20);
                    options.set_chunk_size(std::num::NonZeroU64::new(block));
                    let writer =
                        lzma_rust2::Lzma2WriterMt::new(sink, options, compression.threads)?;
                    Self::LzmaMt(Box::new(writer))
                } else {
                    Self::Lzma(Box::new(lzma_rust2::Lzma2Writer::new(sink, options)))
                }
            }
            CompressMethod::Zstd => {
                let mut encoder = zstd::Encoder::new(sink, compression.level)?;
                if compression.threads > 1 {
                    encoder.multithread(compression.threads)?;
                }
                Self::Zstd(encoder)
            }
        })
    }

    fn writer(&mut self) -> &mut (dyn Write + '_) {
        match self {
            Self::Stored(w) => w,
            Self::Zip(w) => w,
            Self::Bzip(w) => w,
            Self::Lzma(w) => w,
            Self::LzmaMt(w) => w,
            Self::Zstd(w) => w,
        }
    }

    fn finish(self) -> io::Result<Sink<'a>> {
        match self {
            Self::Stored(sink) => Ok(sink),
            Self::Zip(w) => w.finish(),
            Self::Bzip(w) => w.finish(),
            Self::Lzma(w) => w.finish(),
            Self::LzmaMt(w) => w.finish(),
            Self::Zstd(w) => w.finish(),
        }
    }
}

/// Where a finished chunk is stored. It completes the locations of its files.
#[cfg(feature = "compress")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChunkInfo {
    /// The slice in which the chunk starts.
    pub first_slice: u32,
    /// The slice in which the chunk ends.
    pub last_slice: u32,
    /// Where the chunk starts in its first slice.
    pub start_offset: u64,
    /// The size of the chunk as it is stored.
    pub compressed_size: u64,
}

/// Writes chunks, one after the other.
#[cfg(feature = "compress")]
pub struct ChunkWriter<'a> {
    slices: Slices<'a>,
}

#[cfg(feature = "compress")]
impl<'a> ChunkWriter<'a> {
    /// Starts writing to the first slice.
    ///
    /// # Errors
    ///
    /// Returns an error when the slice cannot be written.
    pub fn new(provider: SliceProvider<'a>) -> io::Result<Self> {
        Ok(Self {
            slices: Slices::new(provider)?,
        })
    }

    /// Starts a chunk, encrypted when a key is given.
    ///
    /// # Errors
    ///
    /// Returns an error when writing fails.
    pub fn start(
        mut self,
        compression: &Compression,
        encryption: Option<(&EncryptionHeader, &Key)>,
    ) -> io::Result<OpenChunk<'a>> {
        // The first byte of a chunk's data is in the slice in which the chunk starts.
        if self.slices.left() <= CHUNK_ID.len() as u64 {
            self.slices.advance()?;
        }
        let first_slice = self.slices.index;
        let start_offset = self.slices.position;
        self.slices.write_all(&CHUNK_ID)?;
        let cipher = encryption.map(|(header, key)| {
            header.cipher(
                key,
                Stream::Chunk {
                    first_slice,
                    start_offset,
                },
            )
        });
        let sink = Sink {
            slices: self.slices,
            cipher,
            written: 0,
        };
        Ok(OpenChunk {
            encoder: Encoder::new(sink, compression)?,
            first_slice,
            start_offset,
            read: 0,
        })
    }

    /// Completes the last slice.
    ///
    /// # Errors
    ///
    /// Returns an error when writing fails.
    pub fn finish(mut self) -> io::Result<()> {
        self.slices.end()
    }
}

/// A chunk that files are added to.
#[cfg(feature = "compress")]
pub struct OpenChunk<'a> {
    encoder: Encoder<'a>,
    first_slice: u32,
    start_offset: u64,
    read: u64,
}

#[cfg(feature = "compress")]
impl<'a> OpenChunk<'a> {
    /// How many bytes have been added so far, which is where the next file starts.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.read
    }

    /// Whether nothing has been added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read == 0
    }

    /// Adds data.
    ///
    /// # Errors
    ///
    /// Returns an error when writing fails.
    pub fn add(&mut self, data: &[u8]) -> io::Result<()> {
        self.encoder.writer().write_all(data)?;
        self.read += data.len() as u64;
        Ok(())
    }

    /// Ends the chunk.
    ///
    /// # Errors
    ///
    /// Returns an error when writing fails.
    pub fn finish(self) -> io::Result<(ChunkWriter<'a>, ChunkInfo)> {
        let sink = self.encoder.finish()?;
        let info = ChunkInfo {
            first_slice: self.first_slice,
            last_slice: sink.slices.index,
            start_offset: self.start_offset,
            compressed_size: sink.written,
        };
        Ok((
            ChunkWriter {
                slices: sink.slices,
            },
            info,
        ))
    }
}

/// A file that a slice is read from.
pub trait SliceInput: Read + Seek {}

impl<T: Read + Seek> SliceInput for T {}

/// A slice that is being read.
pub struct OpenSlice<'a> {
    /// The file.
    pub file: Box<dyn SliceInput + 'a>,
    /// Where the slice starts in the file: 0 for a `.bin` file.
    pub base: u64,
    /// Whether the slice is a `.bin` file of its own.
    pub standalone: bool,
}

/// Opens the slices by their number. It may ask the user for the disk that has it.
pub type SliceOpener<'a> = Box<dyn FnMut(u32) -> io::Result<OpenSlice<'a>> + 'a>;

/// Reads the stored bytes of a chunk, across slices, and decrypts them.
struct Source<'a> {
    opener: SliceOpener<'a>,
    file: Box<dyn SliceInput + 'a>,
    index: u32,
    last: u32,
    slice_left: u64,
    chunk_left: u64,
    cipher: Option<Cipher>,
}

impl<'a> Source<'a> {
    fn open(
        opener: &mut SliceOpener<'a>,
        index: u32,
        offset: u64,
    ) -> io::Result<(Box<dyn SliceInput + 'a>, u64)> {
        let mut slice = opener(index)?;
        let size = if slice.standalone {
            let mut header = [0; SLICE_HEADER_SIZE as usize];
            slice.file.seek(SeekFrom::Start(slice.base))?;
            slice.file.read_exact(&mut header)?;
            let (id, size) = header.split_at(SLICE_ID.len());
            if id != SLICE_ID {
                return Err(invalid("a disk slice is damaged"));
            }
            u64::from_le_bytes(size.try_into().unwrap_or_default())
        } else {
            u64::MAX
        };
        let left = size
            .checked_sub(offset)
            .ok_or_else(|| invalid("a disk slice is damaged"))?;
        slice.file.seek(SeekFrom::Start(slice.base + offset))?;
        Ok((slice.file, left))
    }
}

impl Read for Source<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.chunk_left == 0 || buf.is_empty() {
            return Ok(0);
        }
        if self.slice_left == 0 {
            if self.index == self.last {
                return Err(invalid("a chunk is longer than its slices"));
            }
            self.index += 1;
            (self.file, self.slice_left) =
                Self::open(&mut self.opener, self.index, SLICE_HEADER_SIZE)?;
        }
        let len = usize::try_from(self.slice_left.min(self.chunk_left))
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let len = self.file.read(&mut buf[..len])?;
        if len == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if let Some(cipher) = &mut self.cipher {
            cipher.apply(&mut buf[..len]);
        }
        self.slice_left -= len as u64;
        self.chunk_left -= len as u64;
        Ok(len)
    }
}

/// Reads the uncompressed data of a chunk.
///
/// The files of a solid chunk are read in their order: the next one starts where
/// [`Location::chunk_suboffset`] says, and [`skip_to`](Self::skip_to) goes there.
pub struct ChunkReader<'a> {
    decoder: Box<dyn Read + 'a>,
    position: u64,
}

impl<'a> ChunkReader<'a> {
    /// Opens the chunk that a file is in.
    ///
    /// # Errors
    ///
    /// Returns an error when the chunk cannot be read, or is encrypted and `encryption` is missing.
    pub fn open(
        mut opener: SliceOpener<'a>,
        location: &Location,
        method: CompressMethod,
        encryption: Option<(&EncryptionHeader, &Key)>,
    ) -> io::Result<Self> {
        let (first_slice, start_offset) = (location.first_slice, location.start_offset);
        let cipher = if location.flags.contains(LocationFlags::CHUNK_ENCRYPTED) {
            let (header, key) = encryption.ok_or_else(|| invalid("the file is encrypted"))?;
            Some(header.cipher(
                key,
                Stream::Chunk {
                    first_slice,
                    start_offset,
                },
            ))
        } else {
            None
        };
        let (mut file, slice_left) = Source::open(&mut opener, first_slice, start_offset)?;
        let mut id = [0; CHUNK_ID.len()];
        file.read_exact(&mut id)?;
        let slice_left = slice_left.checked_sub(CHUNK_ID.len() as u64);
        let (CHUNK_ID, Some(slice_left)) = (id, slice_left) else {
            return Err(invalid("a chunk is damaged"));
        };
        let mut source = Source {
            opener,
            file,
            index: first_slice,
            last: location.last_slice,
            slice_left,
            chunk_left: location.chunk_compressed_size,
            cipher,
        };
        let method = if location.flags.contains(LocationFlags::CHUNK_COMPRESSED) {
            method
        } else {
            CompressMethod::Stored
        };
        let decoder: Box<dyn Read + 'a> = match method {
            CompressMethod::Stored => Box::new(source),
            CompressMethod::Zip => Box::new(flate2::read::DeflateDecoder::new(source)),
            CompressMethod::Bzip => Box::new(bzip2::read::BzDecoder::new(source)),
            CompressMethod::Lzma | CompressMethod::Lzma2 => {
                let mut dict_size = [0; 4];
                source.read_exact(&mut dict_size)?;
                let source = io::BufReader::with_capacity(1 << 16, source);
                Box::new(Lzma2Reader::new(
                    source,
                    u32::from_le_bytes(dict_size),
                    None,
                ))
            }
            CompressMethod::Zstd => {
                Box::new(ruzstd::decoding::StreamingDecoder::new(source).map_err(io::Error::other)?)
            }
        };
        Ok(Self {
            decoder,
            position: 0,
        })
    }

    /// How much of the chunk has been read.
    #[must_use]
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Skips the data before a position of the chunk.
    ///
    /// # Errors
    ///
    /// Returns an error when the position has been passed, or when the chunk ends before it.
    pub fn skip_to(&mut self, position: u64) -> io::Result<()> {
        let count = position
            .checked_sub(self.position)
            .ok_or_else(|| invalid("the position has been passed"))?;
        let skipped = io::copy(&mut self.by_ref().take(count), &mut io::sink())?;
        if skipped == count {
            Ok(())
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }
}

impl Read for ChunkReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self.decoder.read(buf)?;
        self.position += len as u64;
        Ok(len)
    }
}

#[cfg(all(test, feature = "compress"))]
mod tests {
    use std::{cell::RefCell, io::Cursor, rc::Rc};

    use super::*;
    use crate::crypto::EncryptionUse;

    const METHODS: [CompressMethod; 6] = [
        CompressMethod::Stored,
        CompressMethod::Zip,
        CompressMethod::Bzip,
        CompressMethod::Lzma,
        CompressMethod::Lzma2,
        CompressMethod::Zstd,
    ];

    type Files = Rc<RefCell<Vec<Vec<u8>>>>;

    /// Writes into one of several shared files.
    struct Shared {
        files: Files,
        index: usize,
        cursor: Cursor<Vec<u8>>,
    }

    impl Write for Shared {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let len = self.cursor.write(data)?;
            self.files.borrow_mut()[self.index].clone_from(self.cursor.get_ref());
            Ok(len)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Shared {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.cursor.seek(to)
        }
    }

    fn provider(files: &Files, capacity: u64, standalone: bool) -> SliceProvider<'static> {
        let files = Rc::clone(files);
        Box::new(move |index| {
            let index = index as usize;
            assert_eq!(files.borrow().len(), index);
            files.borrow_mut().push(Vec::new());
            let file = Shared {
                files: Rc::clone(&files),
                index,
                cursor: Cursor::default(),
            };
            Ok(Slice {
                file: Box::new(file),
                capacity,
                standalone,
            })
        })
    }

    fn opener(files: &Files, standalone: bool) -> SliceOpener<'static> {
        let files = Rc::clone(files);
        Box::new(move |index| {
            let data = files.borrow()[index as usize].clone();
            Ok(OpenSlice {
                file: Box::new(Cursor::new(data)),
                base: 0,
                standalone,
            })
        })
    }

    /// Data that compresses a little, and differs along its length.
    fn sample(len: usize) -> Vec<u8> {
        let mut state = 1_u32;
        let mut next = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 24) as u8 & 0x1f
        };
        (0..len).map(|_| next()).collect()
    }

    fn location(info: ChunkInfo, method: CompressMethod, encrypted: bool) -> Location {
        let mut flags = LocationFlags::empty();
        flags.set(
            LocationFlags::CHUNK_COMPRESSED,
            method != CompressMethod::Stored,
        );
        flags.set(LocationFlags::CHUNK_ENCRYPTED, encrypted);
        Location {
            first_slice: info.first_slice,
            last_slice: info.last_slice,
            start_offset: info.start_offset,
            chunk_compressed_size: info.compressed_size,
            flags,
            ..Location::default()
        }
    }

    #[test]
    fn round_trips_every_method() {
        let (header, key) = EncryptionHeader::create(EncryptionUse::Files, "p", 3).unwrap();
        let encryption = Some((&header, &key));
        let data = sample(200_000);
        for method in METHODS {
            for (capacity, standalone) in [(u64::MAX, false), (30_000, true)] {
                for encryption in [None, encryption] {
                    let files = Files::default();
                    let writer = ChunkWriter::new(provider(&files, capacity, standalone)).unwrap();
                    let mut infos = Vec::new();
                    let mut writer = Some(writer);
                    for part in data.chunks(120_000) {
                        let compression = Compression::new(method, 3);
                        let mut chunk = writer
                            .take()
                            .unwrap()
                            .start(&compression, encryption)
                            .unwrap();
                        part.chunks(7_000).for_each(|p| chunk.add(p).unwrap());
                        assert_eq!(chunk.len(), part.len() as u64);
                        let (w, info) = chunk.finish().unwrap();
                        infos.push(info);
                        writer = Some(w);
                    }
                    writer.unwrap().finish().unwrap();
                    assert_eq!(files.borrow().len() > 1, standalone, "{method:?}");
                    assert!(files.borrow().iter().all(|f| f.len() as u64 <= capacity));

                    for (part, info) in data.chunks(120_000).zip(infos) {
                        let location = location(info, method, encryption.is_some());
                        let open = || {
                            ChunkReader::open(
                                opener(&files, standalone),
                                &location,
                                method,
                                encryption,
                            )
                        };
                        let mut read = Vec::new();
                        open().unwrap().read_to_end(&mut read).unwrap();
                        assert!(read == part, "{method:?} {capacity}");

                        let mut reader = open().unwrap();
                        reader.skip_to(50_000).unwrap();
                        let mut byte = [0];
                        reader.read_exact(&mut byte).unwrap();
                        assert_eq!(byte[0], part[50_000]);
                        assert!(reader.skip_to(0).is_err());
                    }
                }
            }
        }
    }

    #[test]
    fn compresses_on_several_threads() {
        let data = sample(3 << 20);
        let files = Files::default();
        let compression = Compression {
            dict_size: Some(1 << 16),
            threads: 4,
            ..Compression::new(CompressMethod::Lzma2, 1)
        };
        let writer = ChunkWriter::new(provider(&files, u64::MAX, false)).unwrap();
        let mut chunk = writer.start(&compression, None).unwrap();
        chunk.add(&data).unwrap();
        let (writer, info) = chunk.finish().unwrap();
        writer.finish().unwrap();
        assert!(info.compressed_size < data.len() as u64);
        let location = location(info, CompressMethod::Lzma2, false);
        let mut read = Vec::new();
        let mut reader = ChunkReader::open(
            opener(&files, false),
            &location,
            CompressMethod::Lzma2,
            None,
        )
        .unwrap();
        reader.read_to_end(&mut read).unwrap();
        assert!(read == data);
    }

    #[test]
    fn reports_a_missing_key_and_missing_data() {
        let (header, key) = EncryptionHeader::create(EncryptionUse::Files, "p", 3).unwrap();
        let files = Files::default();
        let writer = ChunkWriter::new(provider(&files, u64::MAX, false)).unwrap();
        let mut chunk = writer
            .start(
                &Compression::new(CompressMethod::Stored, 0),
                Some((&header, &key)),
            )
            .unwrap();
        chunk.add(b"hello").unwrap();
        let (writer, info) = chunk.finish().unwrap();
        writer.finish().unwrap();
        let location = location(info, CompressMethod::Stored, true);
        assert!(
            ChunkReader::open(
                opener(&files, false),
                &location,
                CompressMethod::Stored,
                None
            )
            .is_err()
        );
        files.borrow_mut()[0].truncate(6);
        let mut reader = ChunkReader::open(
            opener(&files, false),
            &location,
            CompressMethod::Stored,
            Some((&header, &key)),
        )
        .unwrap();
        assert!(reader.read_to_end(&mut Vec::new()).is_err());
    }
}
