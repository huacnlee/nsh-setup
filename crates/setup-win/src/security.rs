// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Permissions of files and registry keys.

use std::{ffi::c_void, ptr::null_mut};

use setup_format::model::Permission;
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, LocalFree},
    Security::{
        ACL,
        Authorization::{
            EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SE_OBJECT_TYPE,
            SE_REGISTRY_KEY, SE_REGISTRY_WOW64_32KEY, SetEntriesInAclW, SetNamedSecurityInfoW,
            TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
        },
        CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, OBJECT_INHERIT_ACE,
    },
};

use crate::{
    error::{Code, Result},
    files,
    registry::{Root, View},
    text::wide_zero,
};

/// Lays out a security identifier as Windows does.
fn sid(permission: &Permission) -> Vec<u32> {
    let sid = &permission.sid;
    let count = sid.sub_authority_count.min(2);
    let [a, b, c, d, e, f] = sid.authority;
    // The revision, the count and six bytes of the authority fill the first two words.
    let mut words = vec![
        u32::from_le_bytes([1, count, a, b]),
        u32::from_le_bytes([c, d, e, f]),
    ];
    words.extend(&sid.sub_authorities[..count.into()]);
    words
}

fn grant(
    kind: SE_OBJECT_TYPE,
    name: &str,
    permissions: &[Permission],
    inheritance: u32,
) -> Result<()> {
    let name = wide_zero(name);
    let mut sids: Vec<Vec<u32>> = permissions.iter().map(sid).collect();
    let entries: Vec<EXPLICIT_ACCESS_W> = permissions
        .iter()
        .zip(&mut sids)
        .map(|(permission, sid)| EXPLICIT_ACCESS_W {
            grfAccessPermissions: permission.access_mask,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: inheritance,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: sid.as_mut_ptr().cast(),
                ..Default::default()
            },
        })
        .collect();
    let mut old: *mut ACL = null_mut();
    let mut new: *mut ACL = null_mut();
    let mut descriptor: *mut c_void = null_mut();
    // SAFETY: the name ends with a zero, there are as many entries as said, the identifiers they lead to live until
    // the end of this function, and what Windows allocates is freed once.
    unsafe {
        Code::status(GetNamedSecurityInfoW(
            name.as_ptr(),
            kind,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &raw mut old,
            null_mut(),
            &raw mut descriptor,
        ))?;
        let mut result = Code::status(SetEntriesInAclW(
            entries.len() as u32,
            entries.as_ptr(),
            old,
            &raw mut new,
        ));
        if result.is_ok() {
            result = Code::status(SetNamedSecurityInfoW(
                name.as_ptr(),
                kind,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                new,
                null_mut(),
            ));
            LocalFree(new.cast());
        }
        LocalFree(descriptor);
        result
    }
}

/// Grants permissions for a file or directory, in addition to those it has.
pub fn grant_on_file(path: &str, permissions: &[Permission]) -> Result<()> {
    let inheritance = match files::attributes(path)?.is_directory() {
        true => OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
        false => 0,
    };
    grant(SE_FILE_OBJECT, path, permissions, inheritance)
}

/// Grants permissions for a registry key, in addition to those it has.
pub fn grant_on_key(
    view: View,
    root: Root,
    subkey: &str,
    permissions: &[Permission],
) -> Result<()> {
    let root = match root {
        Root::CLASSES_ROOT => "CLASSES_ROOT",
        Root::CURRENT_USER => "CURRENT_USER",
        Root::LOCAL_MACHINE => "MACHINE",
        Root::USERS => "USERS",
        _ => return Err(Code(ERROR_INVALID_PARAMETER)),
    };
    let kind = match view {
        View::Bit32 => SE_REGISTRY_WOW64_32KEY,
        _ => SE_REGISTRY_KEY,
    };
    grant(
        kind,
        &format!(r"{root}\{subkey}"),
        permissions,
        CONTAINER_INHERIT_ACE,
    )
}
