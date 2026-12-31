// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for versions.

use setup_win::files;

use super::call::{Answer, Call, DONE, Function, answer};
use crate::delphi::{parse_version, version_parts, version_text};

fn of_file(call: &mut Call<'_>, found: impl Fn(&mut Call<'_>, u64)) -> Answer {
    let version = files::version(&call.text(0));
    if let Some(version) = version {
        found(call, version);
    }
    answer(version.is_some())
}

fn set_halves(call: &mut Call<'_>, version: u64) {
    call.set(1, (version >> 32) as u32);
    call.set(2, version as u32);
}

fn set_parts(call: &mut Call<'_>, version: u64) {
    for (index, part) in version_parts(version).into_iter().enumerate() {
        call.set(index + 1, part);
    }
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("getversionnumbers", |c| of_file(c, set_halves)),
    ("getversioncomponents", |c| of_file(c, set_parts)),
    ("getversionnumbersstring", |c| {
        of_file(c, |c, version| c.set(1, version_text(version)))
    }),
    ("getpackedversion", |c| {
        of_file(c, |c, version| c.set(1, version))
    }),
    ("packversionnumbers", |c| {
        answer(u64::from(c.number(0)) << 32 | u64::from(c.number(1)))
    }),
    ("packversioncomponents", |c| {
        let version = (0..4).fold(0, |version, index| {
            version << 16 | u64::from(c.number(index) as u16)
        });
        answer(version)
    }),
    ("comparepackedversion", |c| {
        answer((c.long(0) as u64).cmp(&(c.long(1) as u64)) as i32)
    }),
    ("samepackedversion", |c| answer(c.long(0) == c.long(1))),
    ("unpackversionnumbers", |c| {
        let version = c.long(0) as u64;
        set_halves(c, version);
        DONE
    }),
    ("unpackversioncomponents", |c| {
        let version = c.long(0) as u64;
        set_parts(c, version);
        DONE
    }),
    ("versiontostr", |c| answer(version_text(c.long(0) as u64))),
    ("strtoversion", |c| {
        let version = parse_version(&c.text(0));
        if let Some(version) = version {
            c.set(1, version);
        }
        answer(version.is_some())
    }),
];
