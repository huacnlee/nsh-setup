// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions that extract archives.

use pascal_script::vm::ProcRef;

use super::call::{Answer, Call, DONE, Function};
use crate::{Result, app::Cx, throttle::Throttle};

/// Tells a function of the script about the progress. It returns false to stop.
fn report(
    cx: &mut Cx<'_>,
    proc: ProcRef,
    throttle: &mut Throttle,
    [archive, file]: [&str; 2],
    progress: i64,
    maximum: i64,
) -> Result<bool> {
    if proc == ProcRef::Nil || !throttle.accepts(progress, maximum) {
        return Ok(true);
    }
    super::report_progress(cx, proc, [archive, file], progress, maximum)
}

fn extract(call: &mut Call<'_>) -> Answer {
    let has_password = call.name == "ExtractArchive";
    let (archive, dest) = (call.text(0), call.text(1));
    let password = match has_password {
        true => call.text(2),
        false => String::new(),
    };
    let next = 2 + usize::from(has_password);
    let (full_paths, proc) = (call.flag(next), call.proc(next + 1));
    let mut throttle = Throttle::default();
    let mut on_progress =
        |cx: &mut Cx<'_>, archive: &str, file: &str, progress: i64, maximum: i64| {
            let names = [archive, file];
            report(cx, proc, &mut throttle, names, progress, maximum)
        };
    let result = match call.has_archive_library() {
        true => call.extract_archive(&archive, &dest, &password, full_paths, &mut on_progress),
        false => {
            call.extract_basic_archive(&archive, &dest, &password, full_paths, &mut on_progress)
        }
    };
    result.map_err(|error| call.extraction_error(error))?;
    DONE
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("extract7ziparchive", extract),
    ("extractarchive", extract),
    ("maparchiveextensions", |c| {
        if c.has_archive_library() {
            let (extension, like) = (c.text(0), c.text(1));
            c.archives.formats.map(&extension, &like).map_err(|wrong| {
                c.internal_error(format!("MapArchiveExtensions: Invalid {wrong}"))
            })?;
        }
        DONE
    }),
];
