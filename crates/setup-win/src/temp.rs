// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Directories for temporary files.

use std::{
    path::{Component, Path, Prefix},
    ptr::null_mut,
    thread,
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_FILE_NOT_FOUND,
        ERROR_PATH_NOT_FOUND, LocalFree,
    },
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{CreateDirectoryW, GetDriveTypeW, GetVolumeInformationW},
};

use crate::{
    error::{Code, Result},
    files,
    system::{system_windows_directory, token},
    text::{from_pointer, wide_zero},
};

const FILE_PERSISTENT_ACLS: u32 = 8;
const DRIVE_REMOTE: u32 = 4;

fn user_sid() -> Option<String> {
    let token = token(TOKEN_QUERY).ok()?;
    // Aligned as the structure at its start needs.
    let mut buffer = [0_u64; 32];
    let mut size = 0;
    // SAFETY: the buffer is as large as said, and Windows allocates the text, which is freed here.
    unsafe {
        let found = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &raw mut size,
        );
        CloseHandle(token);
        if found == 0 {
            return None;
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &raw mut text) == 0 {
            return None;
        }
        let sid = String::from_utf16_lossy(&from_pointer(text));
        LocalFree(text.cast());
        Some(sid)
    }
}

/// Whether other users could change files in a directory of the user, so that its permissions must be set.
fn needs_protection(directory: &Path, admin: bool) -> bool {
    let Some(Component::Prefix(prefix)) = directory.components().next() else {
        return false;
    };
    let mut root = prefix.as_os_str().to_owned();
    root.push(r"\");
    let root = wide_zero(root);
    let mut flags = 0;
    // SAFETY: the text ends with a zero.
    let (has_volume, drive_type) = unsafe {
        (
            GetVolumeInformationW(
                root.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                &raw mut flags,
                null_mut(),
                0,
            ),
            GetDriveTypeW(root.as_ptr()),
        )
    };
    if has_volume == 0 || flags & FILE_PERSISTENT_ACLS == 0 {
        return false;
    }
    let shared = format!(r"{}\temp\", system_windows_directory().to_lowercase());
    directory
        .to_string_lossy()
        .to_lowercase()
        .starts_with(&shared)
        || admin && matches!(prefix.kind(), Prefix::Disk(_)) && drive_type != DRIVE_REMOTE
}

/// A directory that was just created.
#[derive(Clone, Debug)]
pub struct Created {
    /// Its path without a backslash at the end.
    pub path: String,
    /// Whether it has permissions of its own.
    pub protected: bool,
}

/// The directory for temporary files of the user, with a backslash at its end.
pub fn directory() -> String {
    let mut path = std::env::temp_dir().to_string_lossy().into_owned();
    if !path.ends_with('\\') {
        path.push('\\');
    }
    path
}

/// Creates a directory with a new name, which starts with `is-`.
pub fn create_directory(extension: &str, admin: bool) -> Result<Created> {
    const TRIES: usize = 50;
    let parent = directory();
    let mut error = Code(ERROR_ALREADY_EXISTS);
    for _ in 0..TRIES {
        let path = format!("{parent}is-{}{extension}", random_name(10)?);
        let protected = needs_protection(Path::new(&path), admin);
        match create_dir(&path, admin, protected) {
            Err(found @ Code(ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS)) => error = found,
            result => return result.map(|()| Created { path, protected }),
        }
    }
    Err(error)
}

/// Returns random digits and letters.
pub(crate) fn random_name(length: usize) -> Result<String> {
    let mut name = String::new();
    while name.len() < length {
        let mut byte = 0_u8;
        // SAFETY: there is room for one byte.
        let status = unsafe {
            BCryptGenRandom(
                null_mut(),
                &raw mut byte,
                1,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            return Err(Code(status as u32));
        }
        // The largest multiple of 36 in a byte, so that every digit is as likely.
        if byte < 252 {
            name.push(char::from(
                b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[usize::from(byte % 36)],
            ));
        }
    }
    Ok(name)
}

/// Returns the path of a file that is not there yet. `directory` has a backslash at its end.
pub fn unique_name(directory: &str, extension: &str) -> Result<String> {
    loop {
        let path = format!("{directory}is-{}{extension}", random_name(10)?);
        if files::attributes(&path).is_err() {
            return Ok(path);
        }
    }
}

fn create_dir(directory: &str, admin: bool, protected: bool) -> Result<()> {
    if !protected {
        return files::create_dir(directory);
    }
    // Full control for administrators and the system. The user may change files only when not an administrator, as
    // other programs of the user could otherwise replace a program that runs with more rights than they have.
    let sid = user_sid().unwrap_or_else(|| "OW".to_owned());
    let rights = if admin { "FRFX" } else { "FA" };
    let user = match sid.as_str() {
        "S-1-5-18" => String::new(),
        _ => format!("(A;OICI;{rights};;;{sid})"),
    };
    let text = wide_zero(format!("D:PAI{user}(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)"));
    let mut descriptor = null_mut();
    // SAFETY: the texts end with a zero, and the descriptor lives until it is freed here.
    unsafe {
        Code::check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor,
            null_mut(),
        ))?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = Code::check(CreateDirectoryW(
            wide_zero(directory).as_ptr(),
            &raw const attributes,
        ));
        LocalFree(descriptor);
        result
    }
}

/// Deletes a file, and tries again for three seconds while it is in use.
pub fn delete_with_retries(file: &str) {
    for tries in 0..13 {
        match tries {
            0 => {}
            1 => thread::sleep(Duration::from_millis(50)),
            _ => thread::sleep(Duration::from_millis(250)),
        }
        match files::delete(file) {
            Err(Code(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)) | Ok(()) => return,
            Err(_) => {}
        }
    }
}
