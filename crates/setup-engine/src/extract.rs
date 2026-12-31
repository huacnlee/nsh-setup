// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Taking the files of an app out of the installer.

use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    rc::Rc,
};

use setup_format::{
    chunk::{ChunkReader, OpenSlice, SliceOpener},
    model::{Location, LocationFlags},
};
use sha2::{Digest, Sha256};

use crate::{Error, Result, app::Cx, path};

const SHARE_READ: u32 = 1;

/// The chunk that is being read. The files of a solid chunk are read one after the other.
#[derive(Default)]
pub struct Reader {
    chunk: Option<(u32, u64, ChunkReader<'static>)>,
    /// The directory in which the user found the last disk.
    last_dir: Rc<RefCell<String>>,
}

/// The name of the file with a slice.
fn slice_name(installer: &str, slice: u32, per_disk: u32) -> String {
    let name = path::change_extension(path::name(installer), "");
    let (disk, letter) = (slice / per_disk + 1, slice % per_disk);
    match per_disk {
        1 => format!("{name}-{disk}.bin"),
        _ => format!(
            "{name}-{disk}{}.bin",
            char::from(b'a' + (letter % 26) as u8)
        ),
    }
}

fn open_shared(path: &str) -> io::Result<File> {
    File::options().read(true).share_mode(SHARE_READ).open(path)
}

impl Cx<'_> {
    /// Finds the slices of the installer.
    fn slices(&self) -> SliceOpener<'static> {
        let installer = self.original_exe.clone();
        let base = self
            .parameters
            .loader
            .as_ref()
            .map_or(0, |loader| loader.files);
        if base != 0 {
            return Box::new(move |_| {
                Ok(OpenSlice {
                    file: Box::new(open_shared(&installer)?),
                    base,
                    standalone: false,
                })
            });
        }
        let per_disk = self.setup.header.slices_per_disk.max(1);
        let last_dir = Rc::clone(&self.reader.last_dir);
        let (ui, messages) = (self.ui.clone(), self.messages.clone());
        Box::new(move |slice| {
            let name = slice_name(&installer, slice, per_disk);
            let own_dir = path::dir(&installer);
            let last = last_dir.borrow().clone();
            let found = [last.as_str(), own_dir]
                .into_iter()
                .filter(|dir| !dir.is_empty())
                .map(|dir| path::combine(dir, &name))
                .find(|file| setup_win::files::file_exists(file));
            let file = match found {
                Some(file) => file,
                None => {
                    let wanted = (slice / per_disk + 1, name.as_str(), own_dir);
                    let dir = crate::browse::select_disk(&ui, &messages, wanted)
                        .ok_or_else(|| io::Error::other(Error::Abort))?;
                    let file = path::combine(&dir, &name);
                    *last_dir.borrow_mut() = dir;
                    file
                }
            };
            Ok(OpenSlice {
                file: Box::new(open_shared(&file)?),
                base: 0,
                standalone: true,
            })
        })
    }

    fn corrupted(&mut self, error: &io::Error) -> Error {
        if let Some(error) = error
            .get_ref()
            .and_then(|error| error.downcast_ref::<Error>())
        {
            return error.clone();
        }
        self.log(format!("Source file corrupted: {error}."));
        self.messages.get("SourceIsCorrupted").into()
    }

    /// Goes to the start of a file.
    fn seek(&mut self, location: &Location) -> Result<ChunkReader<'static>> {
        let id = (location.first_slice, location.start_offset);
        let chunk = self.reader.chunk.take().filter(|(slice, offset, chunk)| {
            (*slice, *offset) == id && chunk.position() <= location.chunk_suboffset
        });
        if let Some((_, _, chunk)) = chunk {
            return Ok(chunk);
        }
        if location.flags.contains(LocationFlags::CHUNK_ENCRYPTED) && self.key.is_none() {
            return Err(
                self.internal_error("Cannot read an encrypted file before the key has been set")
            );
        }
        let slices = self.slices();
        let encryption = self.key.as_ref().map(|key| (&self.encryption, key));
        let method = self.setup.header.compress_method;
        ChunkReader::open(slices, location, method, encryption)
            .map_err(|error| self.corrupted(&error))
    }

    /// Writes a file of the installer to `to`. `progress` gets the size of what was written, which is 0 while the data
    /// of other files is skipped.
    pub fn extract(
        &mut self,
        location: &Location,
        to: &mut File,
        verify: bool,
        progress: &mut dyn FnMut(&mut Self, u64) -> Result<()>,
    ) -> Result<()> {
        // While `progress` runs, there is no chunk to continue, so that a script which extracts another file is safe.
        let mut chunk = self.seek(location)?;
        let mut buffer = vec![0; 1 << 16];
        while chunk.position() < location.chunk_suboffset {
            let next = location
                .chunk_suboffset
                .min(chunk.position() + buffer.len() as u64);
            chunk
                .skip_to(next)
                .map_err(|error| self.corrupted(&error))?;
            progress(self, 0)?;
        }
        let write_error = |cx: &Self, error: &io::Error| {
            let code = setup_win::Code(error.raw_os_error().unwrap_or_default() as u32);
            cx.windows_error("WriteFile", code)
        };
        // All of the room is taken at once, against fragments.
        to.set_len(location.original_size)
            .and_then(|()| to.seek(SeekFrom::Start(0)))
            .map_err(|error| write_error(self, &error))?;
        let mut digest = Sha256::new();
        let mut left = location.original_size;
        while left > 0 {
            let len = left.min(buffer.len() as u64) as usize;
            chunk
                .read_exact(&mut buffer[..len])
                .map_err(|error| self.corrupted(&error))?;
            digest.update(&buffer[..len]);
            to.write_all(&buffer[..len])
                .map_err(|error| write_error(self, &error))?;
            left -= len as u64;
            progress(self, len as u64)?;
        }
        if verify && digest.finalize()[..] != location.sha256 {
            self.log("Source file corrupted: SHA-256 hash mismatch.");
            return Err(self.messages.get("SourceIsCorrupted").into());
        }
        self.reader.chunk = Some((location.first_slice, location.start_offset, chunk));
        Ok(())
    }
}
