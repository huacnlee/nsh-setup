// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Archives that a script or an entry of `[Files]` extracts.
//!
//! The compiler puts a library of 7-Zip into installers that need it. The others, and all uninstallers, can only extract
//! simple 7-Zip archives, see [`basic`].

pub mod basic;

use std::{
    fs,
    os::windows::fs::OpenOptionsExt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use setup_win::{
    Code, files,
    seven_zip::{self, Archive, ExtractError, Item, Library, OpenError, Sink, result_of},
};

use crate::{
    Error, Result,
    app::{App, Cx, yes_no},
    archive_formats::Formats,
    path,
};

/// What is known about archives.
#[derive(Default)]
pub struct Archives {
    /// The formats that the library can read.
    pub formats: Formats,
    library: Option<Library>,
    has_logged_mode: bool,
    /// The text about the library, until it is logged.
    banner: Option<String>,
}

impl Archives {
    /// Unloads the library, so that its file can be deleted. No archive may be open.
    pub fn unload_library(&mut self) {
        if let Some(library) = self.library.take() {
            // SAFETY: what uses the library holds a borrow of the app or is gone.
            unsafe { library.unload() };
        }
    }
}

/// Hears of the progress, with the names of the archive and the file. It returns false to stop.
pub type OnExtraction<'a> = dyn FnMut(&mut Cx<'_>, &str, &str, i64, i64) -> Result<bool> + 'a;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name of an archive for files that have none in it.
fn name_without_extension(archive: &str) -> String {
    path::change_extension(path::name(archive), "")
}

fn find_volume(archive: &str, name: &str) -> Option<String> {
    let name = name.replace('/', "\\");
    let name = name.trim_start_matches(".\\");
    path::combine_safely(path::dir_with_slash(archive), name)
}

fn windows_result(code: Code) -> i32 {
    result_of(code)
}

fn io_result(error: &std::io::Error) -> i32 {
    windows_result(Code(error.raw_os_error().unwrap_or_default() as u32))
}

/// Makes a file that can be replaced writable.
fn make_writable(path: &str) {
    if let Ok(attributes) = files::attributes(path)
        && attributes.is_read_only()
    {
        // When this fails, so does what follows.
        let _ = files::set_attributes(path, attributes.writable());
    }
}

/// The file that is being extracted.
#[derive(Default)]
struct Current {
    /// The name for logs.
    name: String,
    path: String,
    item: Item,
}

/// Puts everything into a directory.
struct AllFiles {
    dest: String,
    full_paths: bool,
    default_name: String,
    current: Mutex<Current>,
    /// The names that were not logged yet.
    names: Mutex<Vec<String>>,
}

impl AllFiles {
    fn open(&self, item: Item) -> std::result::Result<(Current, Option<fs::File>), i32> {
        const DENIED: Code = Code(5);
        let name = item
            .path
            .clone()
            .unwrap_or_else(|| self.default_name.clone());
        let place = |name: &str| {
            path::combine_safely(&self.dest, name).ok_or_else(|| windows_result(DENIED))
        };
        let force = |dir: &str| crate::files::force_directories(dir).map_err(windows_result);
        if item.is_dir {
            if !self.full_paths {
                return Ok((Current::default(), None));
            }
            let path = place(&name)?;
            force(&path)?;
            let name = format!("{name}\\");
            return Ok((Current { name, path, item }, None));
        }
        let name = match self.full_paths {
            true => name,
            false => path::name(&name).to_owned(),
        };
        let path = place(&name)?;
        force(path::dir(&path))?;
        make_writable(&path);
        let file = fs::File::options()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&path)
            .map_err(|error| io_result(&error))?;
        if let Some(size) = item.size {
            file.set_len(size).map_err(|error| io_result(&error))?;
        }
        Ok((Current { name, path, item }, Some(file)))
    }
}

impl Sink for AllFiles {
    fn create(&self, archive: &Archive, index: u32) -> std::result::Result<Option<fs::File>, i32> {
        let (current, file) = self.open(archive.item(index)?)?;
        if !current.name.is_empty() {
            lock(&self.names).push(current.name.clone());
        }
        *lock(&self.current) = current;
        Ok(file)
    }

    fn finish(&self, file: Option<fs::File>) {
        let current = lock(&self.current);
        let item = &current.item;
        if let Some(file) = file {
            files::set_times(&file, item.created, item.written);
        }
        if let Some(attributes) = item.attributes {
            // As in the original, a failure is of no consequence.
            let _ = files::set_attributes(&current.path, files::Attributes(attributes));
        }
    }
}

/// Puts one item into a file that is open.
struct OneFile(fs::File);

impl Sink for OneFile {
    fn create(&self, archive: &Archive, index: u32) -> std::result::Result<Option<fs::File>, i32> {
        if let Some(size) = archive.item(index)?.size {
            self.0.set_len(size).map_err(|error| io_result(&error))?;
        }
        self.0
            .try_clone()
            .map(Some)
            .map_err(|error| io_result(&error))
    }

    fn finish(&self, _: Option<fs::File>) {}
}

/// An archive whose files are looked at one by one.
pub struct Search {
    archive: Archive,
    dest: String,
    default_name: String,
    password: String,
    recurses: bool,
    next: u32,
}

/// What a [`Search`] finds.
#[derive(Clone, Debug)]
pub struct Found {
    /// The number in the archive.
    pub index: u32,
    /// The path in the archive.
    pub name: String,
    /// More about it.
    pub item: Item,
}

impl App {
    /// Loads the library of 7-Zip, if the installer has one.
    pub fn load_archive_library(&mut self) -> Result<()> {
        let setup = self.setup.clone();
        let name = &setup.header.seven_zip_library_name;
        if name.is_empty() {
            return Ok(());
        }
        let file = path::combine(&self.temp_dir, r"_isetup\_is7z.dll");
        fs::write(&file, &setup.seven_zip_library)
            .map_err(|error| self.io_error("CreateFile", &error))?;
        // SAFETY: the compiler puts a library of 7-Zip there.
        let library = unsafe { Library::load(&file) }
            .map_err(|_| self.internal_error(format!("Failed to load DLL \"{file}\"")))?;
        self.archives.library = Some(library);
        let version = files::version(&file)
            .map(|version| format!(" {}.{:02}", version >> 48, version >> 32 & 0xffff))
            .unwrap_or_default();
        self.archives.banner = Some(format!("{name} Decoder{version} : Igor Pavlov"));
        Ok(())
    }

    /// Whether the installer has a library of 7-Zip.
    pub fn has_archive_library(&self) -> bool {
        !self.setup.header.seven_zip_library_name.is_empty()
    }

    fn log_archive_mode(&mut self) {
        if !std::mem::replace(&mut self.archives.has_logged_mode, true) {
            let mode = match self.setup.header.seven_zip_library_name.as_str() {
                "" => "Basic".to_owned(),
                name => format!("Using {name}"),
            };
            self.log(format!("Archive extraction mode: {mode}"));
        }
    }

    fn archive_error(&mut self, message: &str, log: &str) -> Error {
        self.log(format!("ERROR: {log}"));
        self.messages.get(message).into()
    }

    fn archive_windows_error(&mut self, function: &str, code: Code) -> Error {
        self.log(format!(
            "ERROR: Function {function} returned error code {}",
            code.0
        ));
        self.windows_error(function, code)
    }

    fn archive_format(&self, archive: &str, function: &str) -> Result<u8> {
        self.archives
            .formats
            .get(path::extension(archive))
            .ok_or_else(|| {
                self.internal_error(format!("{function}: Unknown ArchiveFileName extension"))
            })
    }

    fn log_archive_banner(&mut self) {
        if let Some(banner) = self.archives.banner.take() {
            self.log(banner);
        }
    }

    fn super_path(&self, path: &str, function: &str) -> Result<String> {
        path::to_super(path).ok_or_else(|| {
            self.internal_error(format!("{function}: PathConvertNormalToSuper failed"))
        })
    }

    fn open_archive(&mut self, archive: &str, password: &str, format: u8) -> Result<Archive> {
        let Some(library) = self.archives.library else {
            return Err(self.internal_error("The 7-Zip library is not loaded"));
        };
        let formats = &self.archives.formats;
        let format_of = |name: &str| formats.get(path::extension(name));
        library
            .open(archive, password, format, &format_of, find_volume)
            .map_err(|error| match error {
                OpenError::NoFormat => {
                    self.archive_error("ArchiveUnsupportedFormat", "Cannot get class object")
                }
                OpenError::File(code) => self.archive_windows_error("CreateFile", code),
                OpenError::Read(code) => self.archive_windows_error("Open", code),
                OpenError::NotArchive => {
                    self.archive_error("ArchiveIsCorrupted", "Cannot open file as archive")
                }
                OpenError::NoCount => {
                    self.archive_error("ArchiveIsCorrupted", "Cannot get number of items")
                }
            })
    }

    fn extract_error(&mut self, error: ExtractError) -> Error {
        const CORRUPTED: &str = "ArchiveIsCorrupted";
        let (message, log) = match error {
            ExtractError::Result(result) => {
                let code = seven_zip::windows_code(result).unwrap_or(Code(result as u32));
                return self.archive_windows_error("Extract", code);
            }
            ExtractError::Operation(result) => match result {
                1 => ("ArchiveUnsupportedFormat", "Unsupported method"),
                2 => (CORRUPTED, "Data error"),
                3 => (CORRUPTED, "CRC error"),
                4 => (CORRUPTED, "Unavailable data"),
                5 => (CORRUPTED, "Unexpected end"),
                6 => (CORRUPTED, "Data after end"),
                7 => (CORRUPTED, "Is not an archive"),
                8 => (CORRUPTED, "Headers error"),
                9 => ("ArchiveIncorrectPassword", "Wrong password"),
                result => {
                    self.log(format!("ERROR: Unknown operation result: {result}"));
                    return result.to_string().into();
                }
            },
        };
        self.archive_error(message, log)
    }

    /// Opens an archive to look at its files one by one. `dest` is where they would go. `extracts` says that they will.
    pub fn search_archive(
        &mut self,
        archive: &str,
        dest: &str,
        password: &str,
        recurses: bool,
        extracts: bool,
    ) -> Result<Search> {
        const FUNCTION: &str = "ArchiveFindFirstFile";
        self.log_archive_mode();
        if archive.is_empty() {
            return Err(self.internal_error(format!("{FUNCTION}: Invalid ArchiveFileName value")));
        }
        let format = self.archive_format(archive, FUNCTION)?;
        self.log_archive_banner();
        let file = self.super_path(archive, FUNCTION)?;
        let super_dest = self.super_path(dest, FUNCTION)?;
        let opened = self.open_archive(&file, password, format)?;
        if extracts {
            self.log(format!(
                "Start extracting archive {archive} to {}. Recurse subdirs? {}",
                path::remove_backslash_unless_root(dest),
                yes_no(recurses)
            ));
            if opened.is_solid().map_err(ole_error)? {
                self.log("Archive is solid; extraction performance may degrade");
            }
        }
        Ok(Search {
            archive: opened,
            dest: path::add_backslash(&super_dest),
            default_name: name_without_extension(archive),
            password: password.to_owned(),
            recurses,
            next: 0,
        })
    }

    /// The size of the files in an archive that an entry extracts.
    pub fn archive_size(
        &mut self,
        archive: &str,
        password: &str,
        recurses: bool,
        excludes: &[String],
    ) -> Result<i64> {
        if !files::file_exists(archive) {
            return Ok(0);
        }
        // Where the files go is not known yet.
        let dest = path::add_backslash(&self.temp_dir);
        let mut search = self.search_archive(archive, &dest, password, recurses, false)?;
        let mut size = 0;
        while let Some(found) = search.next_found()? {
            if !found.item.is_dir && !iss::text::is_excluded(&found.name, excludes) {
                size += found.item.size.unwrap_or_default() as i64;
            }
        }
        Ok(size)
    }
}

/// The error for a result that 7-Zip gave.
fn ole_error(result: i32) -> Error {
    match Code(result as u32).describe() {
        text if text.is_empty() => format!("OLE error {result:08X}").into(),
        text => text.into(),
    }
}

impl Search {
    /// Finds the next file or directory. Those that would be outside of the destination are left out.
    pub fn next_found(&mut self) -> Result<Option<Found>> {
        while self.next < self.archive.count() {
            let index = self.next;
            self.next += 1;
            let (name, is_dir) = self.archive.name(index).map_err(ole_error)?;
            let name = name.unwrap_or_else(|| self.default_name.clone());
            let is_below = is_dir || name.contains('\\');
            if !self.recurses && is_below || path::combine_safely(&self.dest, &name).is_none() {
                continue;
            }
            let item = self.archive.item(index).map_err(ole_error)?;
            return Ok(Some(Found { index, name, item }));
        }
        Ok(None)
    }
}

impl Cx<'_> {
    /// Extracts one file of an archive. `on_progress` hears how much was added.
    pub fn extract_found(
        &mut self,
        search: &Search,
        index: u32,
        to: &fs::File,
        on_progress: &mut dyn FnMut(&mut Cx<'_>, u64) -> Result<()>,
    ) -> Result<()> {
        let to = to
            .try_clone()
            .map_err(|error| self.io_error("DuplicateHandle", &error))?;
        let mut last = 0;
        search
            .archive
            .extract(
                Some(index),
                &search.password,
                Arc::new(OneFile(to)),
                &mut |progress| {
                    let added = progress.position.saturating_sub(last);
                    last = progress.position;
                    on_progress(self, added)
                },
            )?
            .map_err(|error| self.extract_error(error))
    }

    /// Extracts an archive with the library.
    pub fn extract_archive(
        &mut self,
        archive: &str,
        dest: &str,
        password: &str,
        full_paths: bool,
        on_progress: &mut OnExtraction<'_>,
    ) -> Result<()> {
        const FUNCTION: &str = "ExtractArchive";
        self.log_archive_mode();
        if archive.is_empty() {
            return Err(self.internal_error(format!("{FUNCTION}: Invalid ArchiveFileName value")));
        }
        let format = self.archive_format(archive, FUNCTION)?;
        if dest.is_empty() {
            return Err(self.internal_error(format!("{FUNCTION}: Invalid DestDir value")));
        }
        self.log(format!(
            "Extracting archive {archive} to {}. Full paths? {}",
            path::remove_backslash_unless_root(dest),
            yes_no(full_paths)
        ));
        self.log_archive_banner();
        let file = self.super_path(archive, FUNCTION)?;
        let super_dest = self.super_path(dest, FUNCTION)?;
        let opened = self.open_archive(&file, password, format)?;
        let sink = Arc::new(AllFiles {
            dest: path::add_backslash(&super_dest),
            full_paths,
            default_name: name_without_extension(archive),
            current: Mutex::default(),
            names: Mutex::default(),
        });
        let archive_name = path::name(archive);
        opened
            .extract(None, password, sink.clone(), &mut |progress| {
                for name in std::mem::take(&mut *lock(&sink.names)) {
                    self.log(format!("- {name}"));
                }
                let name = lock(&sink.current).name.clone();
                let position = progress.position as i64;
                let maximum = progress.maximum as i64;
                if !name.is_empty() && !on_progress(self, archive_name, &name, position, maximum)? {
                    return Err(Error::Abort);
                }
                if self.processes_messages {
                    self.ui.process();
                }
                Ok(())
            })?
            .map_err(|error| self.extract_error(error))?;
        self.log("Everything is Ok");
        Ok(())
    }
}
