// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for digests.

use std::{
    fmt::Write as _,
    fs::File,
    io::{self, Read},
    os::windows::fs::OpenOptionsExt,
};

use md5::Md5;
use pascal_script::vm::ObjectRef;
use sha1::Sha1;
use sha2::{Digest, Sha256};

use super::call::{Answer, Call, Function, answer};
use crate::{Error, install::file::digest};

const SHARE_READ: u32 = 1;

pub(super) fn hex(digest: &[u8]) -> String {
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn of_bytes<D: Digest>(call: &mut Call<'_>) -> Answer {
    answer(hex(&D::digest(call.bytes(0))))
}

fn of_units<D: Digest>(call: &mut Call<'_>) -> Answer {
    let bytes: Vec<u8> = call
        .units(0)
        .iter()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    answer(hex(&D::digest(bytes)))
}

fn of_file<D: Digest>(call: &mut Call<'_>) -> Answer {
    let read = |path: String| -> io::Result<String> {
        let mut file = File::open(path)?;
        let mut digest = D::new();
        let mut buffer = vec![0; 1 << 16];
        loop {
            match file.read(&mut buffer)? {
                0 => return Ok(hex(&digest.finalize())),
                length => digest.update(&buffer[..length]),
            }
        }
    };
    let digest = read(call.text(0));
    answer(digest.map_err(|error| Error::from(super::files::system_text(&error)))?)
}

/// Checks a file with the signature next to it.
fn verify_signed(call: &mut Call<'_>) -> Answer {
    let allowed = super::download::allowed_keys(call, 0)?;
    let path = call.text(1);
    let keeps_open = call.flag(3);
    let mut file = File::options()
        .read(true)
        .share_mode(SHARE_READ)
        .open(&path)
        .map_err(|error| {
            let reason = super::files::system_text(&error);
            Error::from(format!("Cannot open file \"{path}\". {reason}"))
        })?;
    let checks_name = call.flag(2);
    let expected = call.verify_signature(&file, &path, checks_name, &allowed)?;
    let found =
        digest(&mut file).map_err(|error| Error::from(super::files::system_text(&error)))?;
    if found != expected {
        return Err(call.hash_error().into());
    }
    match keeps_open {
        true => answer(call.add_file_stream(file)),
        false => answer(ObjectRef::NIL),
    }
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("getmd5offile", of_file::<Md5>),
    ("getmd5ofstring", of_bytes::<Md5>),
    ("getmd5ofunicodestring", of_units::<Md5>),
    ("getsha1offile", of_file::<Sha1>),
    ("getsha1ofstring", of_bytes::<Sha1>),
    ("getsha1ofunicodestring", of_units::<Sha1>),
    ("getsha256offile", of_file::<Sha256>),
    ("getsha256ofstring", of_bytes::<Sha256>),
    ("getsha256ofunicodestring", of_units::<Sha256>),
    ("issigverify", verify_signed),
];
