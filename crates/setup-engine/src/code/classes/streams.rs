// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! `TStream`: files, handles and strings that a script reads and writes.

use std::{
    fs::File,
    io::{self, Cursor, ErrorKind, Read, Seek, SeekFrom, Write},
    mem::ManuallyDrop,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
};

use pascal_script::vm::{self, ObjectRef, Value};
use sha2::{Digest, Sha256};

use super::{Body, object_at};
use crate::{
    Error, Result,
    app::App,
    code::{call::Call, system_text},
};

const SHARE_READ: u32 = 1;
const SHARE_WRITE: u32 = 2;

/// Something with bytes and a position.
#[derive(Debug)]
pub(in crate::code) enum Stream {
    File(File),
    /// A file that belongs to the script.
    Handle(ManuallyDrop<File>),
    Text(Cursor<Vec<u8>>),
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.read(buffer),
            Self::Handle(file) => file.read(buffer),
            Self::Text(text) => text.read(buffer),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.write(buffer),
            Self::Handle(file) => file.write(buffer),
            Self::Text(text) => text.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Stream {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        match self {
            Self::File(file) => file.seek(position),
            Self::Handle(file) => file.seek(position),
            Self::Text(text) => text.seek(position),
        }
    }
}

impl Stream {
    fn size(&mut self) -> io::Result<u64> {
        let position = self.stream_position()?;
        let size = self.seek(SeekFrom::End(0))?;
        self.seek(SeekFrom::Start(position))?;
        Ok(size)
    }

    fn set_size(&mut self, size: u64) -> io::Result<()> {
        match self {
            Self::File(file) => file.set_len(size)?,
            Self::Handle(file) => file.set_len(size)?,
            Self::Text(text) => {
                text.get_mut().resize(size as usize, 0);
                if text.position() <= size {
                    return Ok(());
                }
            }
        }
        self.seek(SeekFrom::Start(size)).map(drop)
    }

    fn read_up_to(&mut self, count: usize) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.take(count as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// The bytes from the position to the end.
    pub(super) fn rest(&mut self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.read_to_end(&mut bytes).map_err(read_error)?;
        Ok(bytes)
    }

    /// Moves back, as after more was read than needed.
    pub(super) fn go_back(&mut self, count: usize) -> Result<()> {
        self.seek_relative(-(count as i64)).map_err(read_error)
    }

    pub(super) fn put(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_all(bytes).map_err(write_error)
    }
}

fn read_error(_: io::Error) -> Error {
    "Stream read error".into()
}

fn write_error(_: io::Error) -> Error {
    "Stream write error".into()
}

/// Opens a file with a mode of Delphi.
fn open(path: &str, mode: u32) -> Result<File> {
    let creates = mode & 0xFFFF == 0xFFFF;
    let mut options = File::options();
    if creates {
        options.read(true).write(true).create(true).truncate(true);
    } else {
        let access = mode & 3;
        options.read(access != 1).write(access != 0);
    }
    options.share_mode(match (creates, mode & 0xF0) {
        (false, 0x20) => SHARE_READ,
        (false, 0x30) => SHARE_WRITE,
        (false, 0x40) => SHARE_READ | SHARE_WRITE,
        _ => 0,
    });
    options.open(path).map_err(|error| {
        let action = if creates { "create" } else { "open" };
        let full = crate::path::expand_or_empty(path);
        format!("Cannot {action} file \"{full}\". {}", system_text(&error)).into()
    })
}

/// Reads a whole file.
pub(super) fn read_file(path: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open(path, 0x20)?
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    Ok(bytes)
}

/// Writes a whole file.
pub(super) fn write_file(path: &str, bytes: &[u8]) -> Result<()> {
    open(path, 0xFFFF)?.write_all(bytes).map_err(write_error)
}

pub(super) fn create(call: &mut Call<'_>, class: &str) -> Result<Option<Stream>> {
    Ok(Some(match class {
        "TFileStream" => Stream::File(open(&call.text(0), call.number(1))?),
        "THandleStream" => {
            let handle = call.long(0) as isize as *mut core::ffi::c_void;
            // SAFETY: the script says that this is a file it has open. It is never closed here.
            Stream::Handle(ManuallyDrop::new(unsafe { File::from_raw_handle(handle) }))
        }
        "TStringStream" => {
            Stream::Text(Cursor::new(setup_win::system::wide_to_ansi(&call.units(0))))
        }
        _ => return Ok(None),
    }))
}

impl App {
    pub(super) fn stream(&mut self, object: ObjectRef) -> Result<&mut Stream> {
        self.object(object)?;
        let error = self.internal_error("The object is not a stream");
        match &mut self.object_mut(object)?.body {
            Body::Stream(stream) => Ok(stream),
            _ => Err(error),
        }
    }

    /// Adds an open file as an object.
    pub(in crate::code) fn add_file_stream(&mut self, file: File) -> ObjectRef {
        let stream = Body::Stream(Stream::File(file));
        self.code.objects.add("TFileStream", stream)
    }
}

/// The hash of all that is in a stream.
pub(in crate::code) fn digest_of_stream(app: &mut App, object: ObjectRef) -> Result<[u8; 32]> {
    let stream = app.stream(object)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match stream.read(&mut buffer).map_err(read_error)? {
            0 => return Ok(digest.finalize().into()),
            length => digest.update(&buffer[..length]),
        }
    }
}

/// The bytes of a string of either kind, as they lie in memory.
fn raw(value: &Value) -> Vec<u8> {
    match value {
        Value::Ansi(bytes) => bytes.to_vec(),
        Value::Wide(units) => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
        _ => Vec::new(),
    }
}

/// Puts bytes at the start of a string.
fn fill(value: &mut Value, bytes: &[u8]) {
    let mut own = raw(value);
    own[..bytes.len()].copy_from_slice(bytes);
    match value {
        Value::Ansi(text) => *text = own.into(),
        Value::Wide(text) => {
            let units = own.chunks_exact(2);
            *text = units
                .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
                .collect::<Vec<_>>()
                .into();
        }
        _ => {}
    }
}

/// The count of bytes that a script wants to move, which its string must have room for.
fn counted(call: &Call<'_>) -> Result<usize> {
    let count = usize::try_from(call.long(1)).unwrap_or_default();
    match count <= raw(&call.args[0]).len() {
        true => Ok(count),
        false => Err(call.internal_error(format!(
            "The buffer of \"{}\" is shorter than its Count",
            call.name
        ))),
    }
}

pub(super) fn method(
    call: &mut Call<'_>,
    object: ObjectRef,
    key: &str,
) -> std::result::Result<Option<Value>, vm::Error> {
    Ok(Some(match key {
        "read" | "readbuffer" => {
            let count = counted(call)?;
            // Reading may fail like at the end, as Windows does.
            let bytes = call.stream(object)?.read_up_to(count).unwrap_or_default();
            fill(&mut call.args[0], &bytes);
            if key == "read" {
                return Ok(Some(Value::from(bytes.len() as i64)));
            }
            if bytes.len() != count {
                return Err(read_error(ErrorKind::UnexpectedEof.into()).into());
            }
            Value::None
        }
        "write" | "writebuffer" => {
            let count = counted(call)?;
            let bytes = raw(&call.args[0]);
            let result = call.stream(object)?.write_all(&bytes[..count]);
            if key == "write" {
                return Ok(Some(Value::from(result.map_or(0, |()| count as i64))));
            }
            result.map_err(write_error)?;
            Value::None
        }
        "seek" => {
            let offset = call.long(0);
            let target = match call.long(1) {
                0 => SeekFrom::Start(offset.max(0) as u64),
                1 => SeekFrom::Current(offset),
                _ => SeekFrom::End(offset),
            };
            Value::from(call.stream(object)?.seek(target).map_or(-1, |at| at as i64))
        }
        "copyfrom" => {
            let (source, count) = (object_at(call, 0), call.long(1));
            let from = call.stream(source)?;
            let bytes = if count <= 0 {
                if count == 0 {
                    from.rewind().map_err(read_error)?;
                }
                from.rest()?
            } else {
                let bytes = from.read_up_to(count as usize).map_err(read_error)?;
                if bytes.len() as i64 != count {
                    return Err(read_error(ErrorKind::UnexpectedEof.into()).into());
                }
                bytes
            };
            call.stream(object)?.put(&bytes)?;
            Value::from(bytes.len() as i64)
        }
        _ => return Ok(None),
    }))
}

pub(super) fn get(
    call: &mut Call<'_>,
    object: ObjectRef,
    key: &str,
) -> std::result::Result<Option<Value>, vm::Error> {
    let stream = call.stream(object)?;
    Ok(Some(match key {
        "position" => Value::from(stream.stream_position().map_or(-1, |at| at as i64)),
        "size" => Value::from(stream.size().map_or(-1, |size| size as i64)),
        "handle" => match stream {
            Stream::File(file) => Value::from(file.as_raw_handle() as i64),
            Stream::Handle(file) => Value::from(file.as_raw_handle() as i64),
            Stream::Text(_) => return Ok(None),
        },
        _ => return Ok(None),
    }))
}

pub(super) fn set(
    call: &mut Call<'_>,
    object: ObjectRef,
    key: &str,
) -> std::result::Result<bool, vm::Error> {
    let value = u64::try_from(call.long(0)).unwrap_or_default();
    let stream = call.stream(object)?;
    match key {
        "position" => {
            // As in Delphi, a failure only shows with the next access.
            let _ = stream.seek(SeekFrom::Start(value));
        }
        "size" => stream.set_size(value).map_err(write_error)?,
        _ => return Ok(false),
    }
    Ok(true)
}
