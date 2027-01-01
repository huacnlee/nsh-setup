// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Files and directories, by names that may have the prefix `\\?\`.

use std::{
    os::windows::io::AsRawHandle,
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    },
    NetworkManagement::WNet::{
        UNIVERSAL_NAME_INFO_LEVEL, UNIVERSAL_NAME_INFOW, WNetGetUniversalNameW,
    },
    Storage::FileSystem::{
        COMPRESSION_FORMAT_DEFAULT, COMPRESSION_FORMAT_NONE, CopyFileW, CreateDirectoryW,
        CreateFileW, DeleteFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
        FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileDispositionInfo, FindClose, FindFirstFileW, FindNextFileW, GetDiskFreeSpaceExW,
        GetDriveTypeW, GetFileAttributesW, GetFileVersionInfoSizeW, GetFileVersionInfoW,
        GetFullPathNameW, GetShortPathNameW, INVALID_FILE_ATTRIBUTES, MOVE_FILE_FLAGS,
        MOVEFILE_DELAY_UNTIL_REBOOT, MOVEFILE_REPLACE_EXISTING, MoveFileExW, MoveFileW,
        OPEN_EXISTING, RemoveDirectoryW, SetFileAttributesW, SetFileInformationByHandle,
        SetFileTime, VS_FIXEDFILEINFO, VerQueryValueW, WIN32_FIND_DATAW,
    },
    System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_COMPRESSION},
    UI::Shell::{SHPPFW_NONE, SHPathPrepareForWriteW},
};

use crate::{
    error::{Code, Result},
    system,
    text::{from_pointer, from_wide, wide_zero},
};

/// The attributes of a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Attributes(pub u32);

impl Attributes {
    /// Whether it is a directory.
    pub fn is_directory(self) -> bool {
        self.0 & FILE_ATTRIBUTE_DIRECTORY != 0
    }

    /// Whether it is hidden.
    pub fn is_hidden(self) -> bool {
        self.0 & FILE_ATTRIBUTE_HIDDEN != 0
    }

    /// Whether it is read-only.
    pub fn is_read_only(self) -> bool {
        self.0 & FILE_ATTRIBUTE_READONLY != 0
    }

    /// Whether it leads to another place, as a junction does.
    pub fn is_reparse_point(self) -> bool {
        self.0 & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    /// The same attributes without the read-only one.
    pub fn writable(self) -> Self {
        Self(self.0 & !FILE_ATTRIBUTE_READONLY)
    }
}

/// Reads the attributes of a file or directory.
pub fn attributes(path: &str) -> Result<Attributes> {
    // SAFETY: the text ends with a zero.
    match unsafe { GetFileAttributesW(wide_zero(path).as_ptr()) } {
        INVALID_FILE_ATTRIBUTES => Err(Code::last()),
        found => Ok(Attributes(found)),
    }
}

/// Sets the attributes of a file or directory.
pub fn set_attributes(path: &str, attributes: Attributes) -> Result<()> {
    // SAFETY: the text ends with a zero.
    Code::check(unsafe { SetFileAttributesW(wide_zero(path).as_ptr(), attributes.0) })
}

/// Adds attributes to those that a file has.
pub fn add_attributes(path: &str, added: u32) {
    if added != 0
        && let Ok(found) = attributes(path)
    {
        let found = found.0 & !FILE_ATTRIBUTE_NORMAL;
        // As in the original, a failure is of no consequence.
        let _ = set_attributes(path, Attributes(found | added));
    }
}

/// Whether there is a file that is not a directory.
pub fn file_exists(path: &str) -> bool {
    attributes(path).is_ok_and(|found| !found.is_directory())
}

/// Whether there is a directory.
pub fn dir_exists(path: &str) -> bool {
    attributes(path).is_ok_and(Attributes::is_directory)
}

/// Deletes a file.
pub fn delete(path: &str) -> Result<()> {
    // SAFETY: the text ends with a zero.
    Code::check(unsafe { DeleteFileW(wide_zero(path).as_ptr()) })
}

/// Removes an empty directory.
pub fn remove_dir(path: &str) -> Result<()> {
    // SAFETY: the text ends with a zero.
    Code::check(unsafe { RemoveDirectoryW(wide_zero(path).as_ptr()) })
}

/// Creates a directory, whose parent has to be there.
pub fn create_dir(path: &str) -> Result<()> {
    // SAFETY: the text ends with a zero.
    Code::check(unsafe { CreateDirectoryW(wide_zero(path).as_ptr(), null()) })
}

/// Copies a file.
pub fn copy(from: &str, to: &str, fail_if_exists: bool) -> Result<()> {
    // SAFETY: the texts end with a zero.
    Code::check(unsafe {
        CopyFileW(
            wide_zero(from).as_ptr(),
            wide_zero(to).as_ptr(),
            fail_if_exists.into(),
        )
    })
}

/// Renames a file. There must be none with the new name.
pub fn rename(from: &str, to: &str) -> Result<()> {
    // SAFETY: the texts end with a zero.
    Code::check(unsafe { MoveFileW(wide_zero(from).as_ptr(), wide_zero(to).as_ptr()) })
}

fn move_ex(from: &str, to: Option<&str>, flags: MOVE_FILE_FLAGS) -> Result<()> {
    let to = to.map(wide_zero);
    // SAFETY: the texts end with a zero.
    Code::check(unsafe {
        MoveFileExW(
            wide_zero(from).as_ptr(),
            to.as_ref().map_or(null(), |to| to.as_ptr()),
            flags,
        )
    })
}

/// Renames a file, and replaces the one that has the new name.
pub fn replace(from: &str, to: &str) -> Result<()> {
    move_ex(from, Some(to), MOVEFILE_REPLACE_EXISTING)
}

/// Renames a file when the computer restarts, or deletes it when there is no new name.
pub fn replace_on_restart(from: &str, to: Option<&str>) -> Result<()> {
    let replace = if to.is_some() {
        MOVEFILE_REPLACE_EXISTING
    } else {
        0
    };
    // A 32-bit process would get the directories of the system wrong.
    let _files = system::NativeFiles::show(system::is_windows_64bit())?;
    move_ex(from, to, MOVEFILE_DELAY_UNTIL_REBOOT | replace)
}

/// A file or directory that a search found.
#[derive(Clone, Debug)]
pub struct Found {
    /// Its name without the path.
    pub name: String,
    /// Its attributes.
    pub attributes: Attributes,
    /// Its size in bytes.
    pub size: u64,
    /// When it was last written, in units of 100 ns since 1601, in UTC.
    pub written: u64,
    /// When it was created.
    pub created: u64,
    /// When it was last read.
    pub accessed: u64,
    /// Its name with 8 and 3 characters, if it has another one.
    pub short_name: String,
}

/// The files that match a name, which may have wildcards. Also returns `.` and `..`.
pub struct Find {
    handle: HANDLE,
    next: Option<Box<WIN32_FIND_DATAW>>,
    error: Option<Code>,
}

/// Turns a time into units of 100 ns.
pub(crate) fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub(crate) fn file_time(ticks: u64) -> FILETIME {
    FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    }
}

/// Searches for files.
pub fn find(pattern: &str) -> Find {
    let mut data = Box::new(WIN32_FIND_DATAW::default());
    // SAFETY: the text ends with a zero.
    let handle = unsafe { FindFirstFileW(wide_zero(pattern).as_ptr(), &raw mut *data) };
    if handle == INVALID_HANDLE_VALUE {
        return Find {
            handle,
            next: None,
            error: Some(Code::last()),
        };
    }
    Find {
        handle,
        next: Some(data),
        error: None,
    }
}

impl Find {
    /// The number of the search.
    pub fn as_raw(&self) -> isize {
        self.handle as isize
    }

    /// Why the search found nothing.
    pub fn error(&self) -> Option<Code> {
        self.error
    }
}

impl std::fmt::Debug for Find {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("Find").field(&self.handle).finish()
    }
}

impl Iterator for Find {
    type Item = Found;

    fn next(&mut self) -> Option<Found> {
        let mut data = self.next.take()?;
        let found = Found {
            name: from_wide(&data.cFileName),
            attributes: Attributes(data.dwFileAttributes),
            size: u64::from(data.nFileSizeHigh) << 32 | u64::from(data.nFileSizeLow),
            written: ticks(data.ftLastWriteTime),
            created: ticks(data.ftCreationTime),
            accessed: ticks(data.ftLastAccessTime),
            short_name: from_wide(&data.cAlternateFileName),
        };
        // SAFETY: the handle is open until this value goes.
        if unsafe { FindNextFileW(self.handle, &raw mut *data) } != 0 {
            self.next = Some(data);
        }
        Some(found)
    }
}

impl Drop for Find {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE {
            // SAFETY: the handle is closed once.
            unsafe { FindClose(self.handle) };
        }
    }
}

/// When a file was last written. Directories have no time here.
pub fn written(path: &str) -> Option<u64> {
    find(path)
        .next()
        .filter(|found| !found.attributes.is_directory())
        .map(|found| found.written)
}

/// Whether a directory has nothing in it. One that cannot be read counts as one that has.
pub fn is_dir_empty(path: &str) -> bool {
    let mut found = find(&format!("{}\\*", path.trim_end_matches('\\')));
    found.error().is_none() && found.all(|found| matches!(found.name.as_str(), "." | ".."))
}

/// A handle that closes itself.
struct Handle(HANDLE);

impl Handle {
    fn open(path: &str, access: u32, flags: u32) -> Result<Self> {
        // SAFETY: the text ends with a zero.
        let handle = unsafe {
            CreateFileW(
                wide_zero(path).as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                flags,
                null_mut(),
            )
        };
        match handle {
            INVALID_HANDLE_VALUE => Err(Code::last()),
            handle => Ok(Self(handle)),
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Sets when a file was last written.
pub fn set_written(file: &std::fs::File, time: u64) {
    use std::os::windows::io::AsRawHandle;
    let time = file_time(time);
    // SAFETY: the file is open. As in the original, a failure is of no consequence.
    unsafe { SetFileTime(file.as_raw_handle(), null(), null(), &raw const time) };
}

/// Sets when a file was created and written, as far as that is known.
pub fn set_times(file: &std::fs::File, created: Option<u64>, written: Option<u64>) {
    use std::os::windows::io::AsRawHandle;
    if created.is_none() && written.is_none() {
        return;
    }
    // A time of zero leaves the one that the file has.
    let [created, written] = [created, written].map(|time| file_time(time.unwrap_or_default()));
    // SAFETY: the file is open. As in the original, a failure is of no consequence.
    unsafe {
        SetFileTime(
            file.as_raw_handle(),
            &raw const created,
            null(),
            &raw const written,
        )
    };
}

/// Turns the compression of the file system for a file or directory on or off.
pub fn set_compression(path: &str, compress: bool) -> Result<()> {
    let handle = Handle::open(
        path,
        GENERIC_READ | GENERIC_WRITE,
        FILE_FLAG_BACKUP_SEMANTICS,
    )?;
    let format: u16 = match compress {
        true => COMPRESSION_FORMAT_DEFAULT,
        false => COMPRESSION_FORMAT_NONE,
    };
    let mut returned = 0;
    // SAFETY: the buffer is as large as said.
    Code::check(unsafe {
        DeviceIoControl(
            handle.0,
            FSCTL_SET_COMPRESSION,
            (&raw const format).cast(),
            size_of::<u16>() as u32,
            null_mut(),
            0,
            &raw mut returned,
            null_mut(),
        )
    })
}

/// The version of a program or library, from its resources, as `major << 48 | minor << 32 | revision << 16 | build`.
pub fn version(path: &str) -> Option<u64> {
    let path = wide_zero(path);
    // SAFETY: the buffer is as large as Windows asked for, and the structure is read from inside it.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        // Aligned as the structures inside need.
        let mut data = vec![0_u32; (size as usize).div_ceil(4)];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut core::ffi::c_void = null_mut();
        let mut length = 0;
        if VerQueryValueW(
            data.as_ptr().cast(),
            windows_sys::core::w!("\\"),
            &raw mut info,
            &raw mut length,
        ) == 0
            || (length as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = &*info.cast::<VS_FIXEDFILEINFO>();
        Some(u64::from(info.dwFileVersionMS) << 32 | u64::from(info.dwFileVersionLS))
    }
}

/// Makes a path absolute, and cleans it as Windows does. Fails for a path that is empty or too long.
pub fn full_path(path: &str) -> Option<String> {
    if path.chars().all(|c| c == ' ') {
        return None;
    }
    let path = wide_zero(path);
    let mut buffer = vec![0; 0x8000];
    // SAFETY: the text ends with a zero, and the buffer is as long as said.
    let length = unsafe {
        GetFullPathNameW(
            path.as_ptr(),
            buffer.len() as u32,
            buffer.as_mut_ptr(),
            null_mut(),
        )
    } as usize;
    (length > 0 && length < buffer.len()).then(|| String::from_utf16_lossy(&buffer[..length]))
}

/// The path with names of 8 and 3 characters, or the path itself when it has none.
pub fn short_path(path: &str) -> String {
    let text = wide_zero(path);
    let mut buffer = vec![0; 0x8000];
    // SAFETY: the text ends with a zero, and the buffer is as long as said.
    let length =
        unsafe { GetShortPathNameW(text.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;
    match length > 0 && length < buffer.len() {
        true => String::from_utf16_lossy(&buffer[..length]),
        false => path.to_owned(),
    }
}

/// The free and total bytes of the disk that a directory is on, for the user.
pub fn disk_space(directory: &str) -> Option<(u64, u64)> {
    let path = wide_zero(directory);
    let (mut free, mut total) = (0, 0);
    // SAFETY: the text ends with a zero.
    let found =
        unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &raw mut free, &raw mut total, null_mut()) };
    (found != 0).then_some((free, total))
}

/// Connects a network drive again that the user has, but this process not yet.
pub fn reconnect(root: &str) {
    // SAFETY: the text ends with a zero. Without a window, nothing is shown.
    unsafe {
        SHPathPrepareForWriteW(
            null_mut(),
            null_mut(),
            wide_zero(root).as_ptr(),
            SHPPFW_NONE as u32,
        );
    }
}

/// Whether a drive is on another computer.
pub fn is_network_drive(root: &str) -> bool {
    const DRIVE_REMOTE: u32 = 4;
    // SAFETY: the text ends with a zero.
    unsafe { GetDriveTypeW(wide_zero(root).as_ptr()) == DRIVE_REMOTE }
}

/// The name of a file on a network drive that starts with the server, or `None` for other files.
pub fn universal_path(path: &str) -> Option<String> {
    let mut buffer = vec![0_u64; 4096];
    let mut size = (buffer.len() * 8) as u32;
    // SAFETY: the path ends with a zero. The buffer is as large as said, and holds the structure and the text that the
    // structure points to.
    unsafe {
        let status = WNetGetUniversalNameW(
            wide_zero(path).as_ptr(),
            UNIVERSAL_NAME_INFO_LEVEL,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
        );
        (status == 0).then(|| {
            let info = &*buffer.as_ptr().cast::<UNIVERSAL_NAME_INFOW>();
            String::from_utf16_lossy(&from_pointer(info.lpUniversalName))
        })
    }
}

/// Deletes an opened file or directory as soon as nothing uses it. It must have been opened with the right to do so.
pub fn delete_opened(file: &std::fs::File) -> Result<()> {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the handle is open, and the structure is that of this class.
    Code::check(unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const disposition).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    })
}

/// The roots of all drives.
pub fn drives() -> Vec<String> {
    // SAFETY: the function has no requirements.
    let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26_u8)
        .filter(|number| drives & 1 << number != 0)
        .map(|number| format!("{}:\\", char::from(b'A' + number)))
        .collect()
}
