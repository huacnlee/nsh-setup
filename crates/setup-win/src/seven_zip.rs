// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Archives, read by a library of 7-Zip.
#![allow(
    non_snake_case,
    reason = "the methods have the names that 7-Zip gives them"
)]

use std::{
    ffi::c_void,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicI32, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{E_ABORT, E_FAIL, E_INVALIDARG, S_FALSE, S_OK},
        System::{
            Com::StructuredStorage::PROPVARIANT,
            Variant::{VT_BOOL, VT_BSTR, VT_EMPTY, VT_FILETIME, VT_UI1, VT_UI2, VT_UI4, VT_UI8},
        },
    },
    core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, implement, interface},
};

use crate::{
    error::Code,
    library::{self, Function},
};

const SHARE_READ: u32 = 1;

const MAIN_SUBFILE: u32 = 1;
const PATH: u32 = 3;
const NAME: u32 = 4;
const IS_DIR: u32 = 6;
const SIZE: u32 = 7;
const ATTRIBUTES: u32 = 9;
const CREATED: u32 = 10;
const WRITTEN: u32 = 12;
const IS_SOLID: u32 = 13;

/// How much of a file is searched for the start of an archive.
static SCAN_SIZE: i64 = 1 << 23;
const EXTRACT: i32 = 0;

#[interface("23170F69-40C1-278A-0000-000300010000")]
unsafe trait ISequentialInStream: IUnknown {
    unsafe fn Read(&self, data: *mut u8, size: u32, processed: *mut u32) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000300020000")]
unsafe trait ISequentialOutStream: IUnknown {
    unsafe fn Write(&self, data: *const u8, size: u32, processed: *mut u32) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000300030000")]
unsafe trait IInStream: ISequentialInStream {
    unsafe fn Seek(&self, offset: i64, origin: u32, position: *mut u64) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000000050000")]
unsafe trait IProgress: IUnknown {
    unsafe fn SetTotal(&self, total: u64) -> HRESULT;
    unsafe fn SetCompleted(&self, completed: *const u64) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000600100000")]
unsafe trait IArchiveOpenCallback: IUnknown {
    unsafe fn SetTotal(&self, files: *const u64, bytes: *const u64) -> HRESULT;
    unsafe fn SetCompleted(&self, files: *const u64, bytes: *const u64) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000600300000")]
unsafe trait IArchiveOpenVolumeCallback: IUnknown {
    unsafe fn GetProperty(&self, property: u32, value: *mut PROPVARIANT) -> HRESULT;
    unsafe fn GetStream(&self, name: *const u16, stream: *mut *mut c_void) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000600400000")]
unsafe trait IInArchiveGetStream: IUnknown {
    unsafe fn GetStream(&self, index: u32, stream: *mut *mut c_void) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000600200000")]
unsafe trait IArchiveExtractCallback: IProgress {
    unsafe fn GetStream(&self, index: u32, stream: *mut *mut c_void, mode: i32) -> HRESULT;
    unsafe fn PrepareOperation(&self, mode: i32) -> HRESULT;
    unsafe fn SetOperationResult(&self, result: i32) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000600600000")]
unsafe trait IInArchive: IUnknown {
    unsafe fn Open(&self, stream: *mut c_void, scan: *const i64, callback: *mut c_void) -> HRESULT;
    unsafe fn Close(&self) -> HRESULT;
    unsafe fn GetNumberOfItems(&self, count: *mut u32) -> HRESULT;
    unsafe fn GetProperty(&self, index: u32, property: u32, value: *mut PROPVARIANT) -> HRESULT;
    unsafe fn Extract(
        &self,
        indexes: *const u32,
        count: u32,
        tests: i32,
        callback: *mut c_void,
    ) -> HRESULT;
    unsafe fn GetArchiveProperty(&self, property: u32, value: *mut PROPVARIANT) -> HRESULT;
}

#[interface("23170F69-40C1-278A-0000-000500100000")]
unsafe trait ICryptoGetTextPassword: IUnknown {
    unsafe fn CryptoGetTextPassword(&self, password: *mut BSTR) -> HRESULT;
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The result for an error of Windows.
pub fn result_of(code: Code) -> i32 {
    match code.0 {
        0 => E_FAIL.0,
        code => HRESULT::from_win32(code).0,
    }
}

/// The error of Windows in a result.
pub fn windows_code(result: i32) -> Option<Code> {
    const FACILITY_WIN32: u32 = 7;
    let result = result as u32;
    (result >> 16 & 0x1fff == FACILITY_WIN32).then_some(Code(result & 0xffff))
}

fn io_result(result: std::io::Result<()>) -> HRESULT {
    match result {
        Ok(()) => S_OK,
        Err(error) => HRESULT(result_of(Code(
            error.raw_os_error().unwrap_or_default() as u32
        ))),
    }
}

/// Opens a file that others may read.
fn open(path: &str) -> std::io::Result<File> {
    File::options().read(true).share_mode(SHARE_READ).open(path)
}

#[implement(IInStream)]
struct InStream(Mutex<File>);

impl ISequentialInStream_Impl for InStream_Impl {
    unsafe fn Read(&self, data: *mut u8, size: u32, processed: *mut u32) -> HRESULT {
        if size == 0 || data.is_null() {
            // SAFETY: the number may be missing.
            if let Some(processed) = unsafe { processed.as_mut() } {
                *processed = 0;
            }
            return S_OK;
        }
        // SAFETY: 7-Zip has a buffer of this size, which it may not have set. Reading a file only writes to it.
        let buffer = unsafe { std::slice::from_raw_parts_mut(data, size as usize) };
        match lock(&self.0).read(buffer) {
            Ok(length) => {
                // SAFETY: the number may be missing.
                if let Some(processed) = unsafe { processed.as_mut() } {
                    *processed = length as u32;
                }
                S_OK
            }
            Err(error) => io_result(Err(error)),
        }
    }
}

impl IInStream_Impl for InStream_Impl {
    unsafe fn Seek(&self, offset: i64, origin: u32, position: *mut u64) -> HRESULT {
        let to = match origin {
            0 => SeekFrom::Start(offset as u64),
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => return E_INVALIDARG,
        };
        match lock(&self.0).seek(to) {
            Ok(at) => {
                // SAFETY: the number may be missing.
                if let Some(position) = unsafe { position.as_mut() } {
                    *position = at;
                }
                S_OK
            }
            Err(error) => io_result(Err(error)),
        }
    }
}

#[implement(ISequentialOutStream)]
struct OutStream(File);

impl ISequentialOutStream_Impl for OutStream_Impl {
    unsafe fn Write(&self, data: *const u8, size: u32, processed: *mut u32) -> HRESULT {
        if size > 0 && !data.is_null() {
            // SAFETY: 7-Zip has as many bytes as it says.
            let bytes = unsafe { std::slice::from_raw_parts(data, size as usize) };
            let result = (&self.0).write_all(bytes);
            if result.is_err() {
                return io_result(result);
            }
        }
        // SAFETY: the number may be missing.
        if let Some(processed) = unsafe { processed.as_mut() } {
            *processed = size;
        }
        S_OK
    }
}

/// Gives 7-Zip a text, which it frees.
///
/// # Safety
/// `to` must be a place for a text, whose old value is lost.
unsafe fn give_password(password: &str, to: *mut BSTR) -> HRESULT {
    // SAFETY: as the caller says.
    unsafe { to.write(BSTR::from(password)) };
    S_OK
}

#[implement(
    IArchiveOpenCallback,
    IArchiveOpenVolumeCallback,
    ICryptoGetTextPassword
)]
struct OpenCallback {
    /// The archive, or an empty text for one in another archive.
    path: String,
    password: String,
    /// Finds the file for the name of another part of the archive. The name is not to be trusted.
    find_volume: FindVolume,
}

impl IArchiveOpenCallback_Impl for OpenCallback_Impl {
    unsafe fn SetTotal(&self, _: *const u64, _: *const u64) -> HRESULT {
        S_OK
    }

    unsafe fn SetCompleted(&self, _: *const u64, _: *const u64) -> HRESULT {
        S_OK
    }
}

impl IArchiveOpenVolumeCallback_Impl for OpenCallback_Impl {
    unsafe fn GetProperty(&self, property: u32, value: *mut PROPVARIANT) -> HRESULT {
        let name = self.path.rsplit('\\').next().unwrap_or_default();
        if property == NAME && !name.is_empty() {
            // SAFETY: 7-Zip has a place for a value, which is empty.
            unsafe { value.write(PROPVARIANT::from(name)) };
        }
        S_OK
    }

    unsafe fn GetStream(&self, name: *const u16, stream: *mut *mut c_void) -> HRESULT {
        // SAFETY: the text ends with a zero.
        let name = String::from_utf16_lossy(&unsafe { crate::text::from_pointer(name) });
        let Some(path) = (self.find_volume)(&self.path, &name) else {
            return S_FALSE;
        };
        let opened = match crate::files::file_exists(&path) {
            true => match open(&path) {
                Ok(file) => IInStream::from(InStream(Mutex::new(file))).into_raw(),
                Err(error) => return io_result(Err(error)),
            },
            false => std::ptr::null_mut(),
        };
        // SAFETY: 7-Zip has a place for the stream, and lets go of it.
        unsafe { stream.write(opened) };
        S_OK
    }
}

impl ICryptoGetTextPassword_Impl for OpenCallback_Impl {
    unsafe fn CryptoGetTextPassword(&self, password: *mut BSTR) -> HRESULT {
        // SAFETY: 7-Zip has a place for the text.
        unsafe { give_password(&self.password, password) }
    }
}

/// Where the files of an archive go. 7-Zip calls this from threads of its own, one after the other.
pub trait Sink: Send + Sync {
    /// Opens the file for an item, or returns `None` to skip it. The error is a result for 7-Zip.
    fn create(&self, archive: &Archive, index: u32) -> Result<Option<File>, i32>;
    /// The item is extracted.
    fn finish(&self, file: Option<File>);
}

/// How far the extraction is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    /// What is done.
    pub position: u64,
    /// What there is to do.
    pub maximum: u64,
}

/// What the threads share.
struct Shared {
    progress: Mutex<Progress>,
    aborts: AtomicBool,
    /// The result of the last item that failed.
    operation: AtomicI32,
}

#[implement(IArchiveExtractCallback, ICryptoGetTextPassword)]
struct ExtractCallback {
    archive: Archive,
    password: String,
    sink: Arc<dyn Sink>,
    file: Mutex<Option<File>>,
    shared: Arc<Shared>,
}

impl IProgress_Impl for ExtractCallback_Impl {
    unsafe fn SetTotal(&self, total: u64) -> HRESULT {
        lock(&self.shared.progress).maximum = total;
        S_OK
    }

    unsafe fn SetCompleted(&self, completed: *const u64) -> HRESULT {
        if self.shared.aborts.load(Ordering::Relaxed) {
            return E_ABORT;
        }
        // SAFETY: the number may be missing.
        if let Some(completed) = unsafe { completed.as_ref() } {
            lock(&self.shared.progress).position = *completed;
        }
        S_OK
    }
}

impl IArchiveExtractCallback_Impl for ExtractCallback_Impl {
    unsafe fn GetStream(&self, index: u32, stream: *mut *mut c_void, mode: i32) -> HRESULT {
        // SAFETY: 7-Zip has a place for the stream.
        unsafe { stream.write(std::ptr::null_mut()) };
        if self.shared.aborts.load(Ordering::Relaxed) {
            return E_ABORT;
        }
        if mode != EXTRACT {
            *lock(&self.file) = None;
            return S_OK;
        }
        let file = match self.sink.create(&self.archive, index) {
            Ok(file) => file,
            Err(result) => return HRESULT(result),
        };
        if let Some(file) = &file {
            let own = match file.try_clone() {
                Ok(own) => own,
                Err(error) => return io_result(Err(error)),
            };
            let output = ISequentialOutStream::from(OutStream(own)).into_raw();
            // SAFETY: as above, and 7-Zip lets go of it.
            unsafe { stream.write(output) };
        }
        *lock(&self.file) = file;
        S_OK
    }

    unsafe fn PrepareOperation(&self, _: i32) -> HRESULT {
        S_OK
    }

    unsafe fn SetOperationResult(&self, result: i32) -> HRESULT {
        let file = lock(&self.file).take();
        if result != 0 {
            self.shared.operation.store(result, Ordering::Relaxed);
            // The other items are not wanted then.
            return E_FAIL;
        }
        self.sink.finish(file);
        S_OK
    }
}

impl ICryptoGetTextPassword_Impl for ExtractCallback_Impl {
    unsafe fn CryptoGetTextPassword(&self, password: *mut BSTR) -> HRESULT {
        // SAFETY: 7-Zip has a place for the text.
        unsafe { give_password(&self.password, password) }
    }
}

/// A value of an item.
struct Property(PROPVARIANT);

impl Property {
    fn read(get: impl FnOnce(*mut PROPVARIANT) -> HRESULT) -> Result<Self, i32> {
        let mut property = Self(PROPVARIANT::default());
        match get(&raw mut property.0) {
            S_OK => Ok(property),
            result => Err(result.0),
        }
    }

    /// The text, or `None` for no value.
    fn text(&self) -> Result<Option<String>, i32> {
        match self.0.vt() {
            VT_EMPTY => Ok(None),
            // SAFETY: the kind says which value it is.
            VT_BSTR => Ok(Some(unsafe {
                self.0.Anonymous.Anonymous.Anonymous.bstrVal.to_string()
            })),
            _ => Err(E_FAIL.0),
        }
    }

    /// The number, or `None` for no value.
    fn number(&self) -> Result<Option<u64>, i32> {
        // SAFETY: the kind says which value it is.
        unsafe {
            let value = &self.0.Anonymous.Anonymous.Anonymous;
            Ok(Some(match self.0.vt() {
                VT_EMPTY => return Ok(None),
                VT_UI1 => u64::from(value.bVal),
                VT_UI2 => u64::from(value.uiVal),
                VT_UI4 => u64::from(value.ulVal),
                VT_UI8 => value.uhVal,
                _ => return Err(E_FAIL.0),
            }))
        }
    }

    fn flag(&self) -> Result<bool, i32> {
        match self.0.vt() {
            VT_EMPTY => Ok(false),
            // SAFETY: the kind says which value it is.
            VT_BOOL => Ok(unsafe { self.0.Anonymous.Anonymous.Anonymous.boolVal.as_bool() }),
            _ => Err(E_FAIL.0),
        }
    }

    fn time(&self) -> Result<Option<u64>, i32> {
        match self.0.vt() {
            VT_EMPTY => Ok(None),
            VT_FILETIME => {
                // SAFETY: the kind says which value it is.
                let time = unsafe { self.0.Anonymous.Anonymous.Anonymous.filetime };
                let ticks = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
                Ok(Some(ticks).filter(|&ticks| ticks != 0))
            }
            _ => Err(E_FAIL.0),
        }
    }
}

/// An item of an archive.
#[derive(Clone, Debug, Default)]
pub struct Item {
    /// The path in the archive. Some formats have none.
    pub path: Option<String>,
    /// Whether this is a directory.
    pub is_dir: bool,
    /// The attributes of Windows.
    pub attributes: Option<u32>,
    /// When it was created.
    pub created: Option<u64>,
    /// When it was changed.
    pub written: Option<u64>,
    /// The size, when it is known.
    pub size: Option<u64>,
}

/// Why an archive could not be opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenError {
    /// The library does not know the format.
    NoFormat,
    /// The file could not be opened.
    File(Code),
    /// Windows had an error while reading.
    Read(Code),
    /// This is no such archive.
    NotArchive,
    /// The archive does not tell how many items it has.
    NoCount,
}

/// Why an archive could not be extracted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExtractError {
    /// An item failed, with a number of 7-Zip.
    Operation(i32),
    /// The whole failed.
    Result(i32),
}

/// Finds the file of another part of an archive: the path of the archive, and a name that is not to be trusted.
pub type FindVolume = fn(&str, &str) -> Option<String>;

/// The library.
#[derive(Clone, Copy, Debug)]
pub struct Library {
    library: library::Library,
    create: Function,
}

/// An open archive.
#[derive(Clone)]
pub struct Archive {
    archive: IInArchive,
    /// The archive around this one, which must live as long.
    _outer: Option<IInArchive>,
    count: u32,
}

// SAFETY: 7-Zip calls its objects from several threads itself, and this program never uses an archive in two threads
// at once: the thread that extracts is waited for.
unsafe impl Send for Archive {}
// SAFETY: as above.
unsafe impl Sync for Archive {}

/// The number of RAR 4 among the formats.
const RAR: u8 = 0x03;
/// The number of RAR 5 among the formats.
const RAR5: u8 = 0xcc;

impl Library {
    /// Loads the library.
    ///
    /// # Safety
    /// The file must be a library of 7-Zip.
    pub unsafe fn load(path: &str) -> Result<Self, Code> {
        library::load(path, false).and_then(|library| {
            let create = library::function(library, "CreateObject")?;
            Ok(Self { library, create })
        })
    }

    /// Unloads the library.
    ///
    /// # Safety
    /// No archive that it has opened may be left.
    pub unsafe fn unload(self) {
        // SAFETY: as the caller says.
        unsafe { library::free(self.library) };
    }

    fn create(&self, format: u8) -> Option<IInArchive> {
        let class = GUID::from_values(
            0x23170f69,
            0x40c1,
            0x278a,
            [0x10, 0, 0, 1, 0x10, format, 0, 0],
        );
        let interface = IInArchive::IID;
        let mut object = std::ptr::null_mut::<c_void>();
        let arguments = [
            &raw const class as u64,
            &raw const interface as u64,
            &raw mut object as u64,
        ];
        // SAFETY: the library of 7-Zip has this function, which takes a class, an interface and a place for the object.
        let result = unsafe { library::call(self.create, &arguments) }.integer as i32;
        if result != 0 || object.is_null() {
            return None;
        }
        // SAFETY: the object has the interface that was asked for.
        Some(unsafe { IInArchive::from_raw(object) })
    }

    /// Opens an archive. `format` is the number of the format, and `format_of` finds that of an archive in it.
    pub fn open(
        &self,
        path: &str,
        password: &str,
        format: u8,
        format_of: &dyn Fn(&str) -> Option<u8>,
        find_volume: FindVolume,
    ) -> Result<Archive, OpenError> {
        let archive = self.create(format).ok_or(OpenError::NoFormat)?;
        let file = open(path).map_err(|error| {
            OpenError::File(Code(error.raw_os_error().unwrap_or_default() as u32))
        })?;
        let stream = IInStream::from(InStream(Mutex::new(file)));
        let callback = |path: &str| {
            IArchiveOpenCallback::from(OpenCallback {
                path: path.to_owned(),
                password: password.to_owned(),
                find_volume,
            })
        };
        let open_callback = callback(path);
        // SAFETY: the objects live during the call, and 7-Zip counts its own references.
        let result = unsafe {
            archive.Open(
                stream.as_raw(),
                &raw const SCAN_SIZE,
                open_callback.as_raw(),
            )
        };
        if result != S_OK {
            return match windows_code(result.0) {
                Some(code) => Err(OpenError::Read(code)),
                None if format == RAR => self.open(path, password, RAR5, format_of, find_volume),
                None => Err(OpenError::NotArchive),
            };
        }
        let count = count(&archive).ok_or(OpenError::NoCount)?;
        let outer = Archive {
            archive,
            _outer: None,
            count,
        };
        Ok(self
            .open_inner(&outer, path, format_of, &callback(""))
            .unwrap_or(outer))
    }

    /// Opens the only file of an archive as an archive too, such as the `.tar` in a `.tar.gz`.
    fn open_inner(
        &self,
        outer: &Archive,
        path: &str,
        format_of: &dyn Fn(&str) -> Option<u8>,
        callback: &IArchiveOpenCallback,
    ) -> Option<Archive> {
        if outer.count != 1 || outer.property(None, MAIN_SUBFILE).ok()?.number() != Ok(Some(0)) {
            return None;
        }
        let streams: IInArchiveGetStream = outer.archive.cast().ok()?;
        let mut stream = std::ptr::null_mut();
        // SAFETY: there is a place for the stream.
        let result = unsafe { streams.GetStream(0, &raw mut stream) };
        if result != S_OK || stream.is_null() {
            return None;
        }
        // SAFETY: the object has this interface, and is let go with the value.
        let stream: IInStream = unsafe { ISequentialInStream::from_raw(stream) }
            .cast()
            .ok()?;
        let name = outer.property(Some(0), PATH).ok()?.text().ok()??;
        let name = match name.as_str() {
            "" => without_extension(path),
            name => name,
        };
        let archive = self.create(format_of(name)?)?;
        // SAFETY: the objects live during the call, and 7-Zip counts its own references.
        let result =
            unsafe { archive.Open(stream.as_raw(), &raw const SCAN_SIZE, callback.as_raw()) };
        if result != S_OK {
            return None;
        }
        let count = count(&archive)?;
        Some(Archive {
            archive,
            _outer: Some(outer.archive.clone()),
            count,
        })
    }
}

fn without_extension(path: &str) -> &str {
    let name = path.rfind('\\').map_or(0, |at| at + 1);
    match path[name..].rfind('.') {
        Some(at) => &path[..name + at],
        None => path,
    }
}

fn count(archive: &IInArchive) -> Option<u32> {
    let mut count = 0;
    // SAFETY: there is a place for the number.
    let result = unsafe { archive.GetNumberOfItems(&raw mut count) };
    (result == S_OK).then_some(count)
}

/// Lets a raw callback go to another thread.
struct ForThread(IArchiveExtractCallback);

// SAFETY: the object only has things that can be used by any thread, and counts its references safely.
unsafe impl Send for ForThread {}

impl Archive {
    /// How many items there are.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Reads a property of an item, or of the archive.
    fn property(&self, index: Option<u32>, property: u32) -> Result<Property, i32> {
        // SAFETY: there is a place for the value, which is empty.
        Property::read(|value| unsafe {
            match index {
                Some(index) => self.archive.GetProperty(index, property, value),
                None => self.archive.GetArchiveProperty(property, value),
            }
        })
    }

    /// Whether one item needs those before it.
    pub fn is_solid(&self) -> Result<bool, i32> {
        self.property(None, IS_SOLID)?.flag()
    }

    /// The path of an item and whether it is a directory.
    pub fn name(&self, index: u32) -> Result<(Option<String>, bool), i32> {
        let path = self.property(Some(index), PATH)?.text()?;
        Ok((path, self.property(Some(index), IS_DIR)?.flag()?))
    }

    /// Reads everything about an item.
    pub fn item(&self, index: u32) -> Result<Item, i32> {
        let (path, is_dir) = self.name(index)?;
        if is_dir {
            return Ok(Item {
                path,
                is_dir,
                ..Item::default()
            });
        }
        let attributes = self.property(Some(index), ATTRIBUTES)?.number()?;
        Ok(Item {
            path,
            is_dir,
            // The upper half can have the mode of another system.
            attributes: attributes.map(|bits| match bits as u32 {
                bits if bits & 0xf000_0000 != 0 => bits & 0x3fff,
                bits => bits,
            }),
            created: self.property(Some(index), CREATED)?.time()?,
            written: self.property(Some(index), WRITTEN)?.time()?,
            size: self.property(Some(index), SIZE)?.number()?,
        })
    }

    /// Extracts an item, or all of them, in another thread. `poll` is called again and again meanwhile, and once at the
    /// end. When it fails, the extraction stops, and its error is returned.
    pub fn extract<E>(
        &self,
        index: Option<u32>,
        password: &str,
        sink: Arc<dyn Sink>,
        poll: &mut dyn FnMut(Progress) -> Result<(), E>,
    ) -> Result<Result<(), ExtractError>, E> {
        let shared = Arc::new(Shared {
            progress: Mutex::default(),
            aborts: AtomicBool::new(false),
            operation: AtomicI32::new(0),
        });
        let callback = ForThread(IArchiveExtractCallback::from(ExtractCallback {
            archive: self.clone(),
            password: password.to_owned(),
            sink,
            file: Mutex::new(None),
            shared: shared.clone(),
        }));
        let progress = || *lock(&shared.progress);
        let result = std::thread::scope(|scope| {
            let (sender, receiver) = mpsc::channel();
            scope.spawn(move || {
                let callback = callback;
                let (indexes, count) = match &index {
                    Some(index) => (&raw const *index, 1),
                    None => (std::ptr::null(), u32::MAX),
                };
                // SAFETY: there are as many indexes as said, and the callback lives during the call.
                let result =
                    unsafe { self.archive.Extract(indexes, count, 0, callback.0.as_raw()) };
                // The other end only goes away after this.
                let _ = sender.send(result.0);
            });
            loop {
                match receiver.recv_timeout(Duration::from_millis(50)) {
                    Ok(result) => return Ok(result),
                    Err(RecvTimeoutError::Disconnected) => return Ok(E_FAIL.0),
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if let Err(error) = poll(progress()) {
                    // The thread ends before the scope does.
                    shared.aborts.store(true, Ordering::Relaxed);
                    return Err(error);
                }
            }
        })?;
        poll(progress())?;
        Ok(match (shared.operation.load(Ordering::Relaxed), result) {
            (0, 0) => Ok(()),
            (0, result) => Err(ExtractError::Result(result)),
            (operation, _) => Err(ExtractError::Operation(operation)),
        })
    }
}
