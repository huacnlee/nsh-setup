// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for paths.

use setup_win::files;

use super::call::{Answer, Call, Function, answer};
use crate::{delphi, path, redirect::Target};

/// Looks for a file in a list of directories.
fn search(name: &str, directories: &str) -> Option<String> {
    let is_file = |path: &String| files::file_exists(path);
    // A path that starts at a drive or a root is not searched for.
    if !path::drive(name).is_empty() || name.starts_with(path::is_slash) {
        return Some(path::expand_or_empty(name)).filter(is_file);
    }
    directories
        .split(';')
        .filter(|directory| !directory.is_empty())
        .map(|directory| path::expand_or_empty(&path::combine(directory, name)))
        .find(is_file)
}

fn redirect(call: &mut Call<'_>, target: Target) -> Answer {
    let path = call.text(1);
    if path.is_empty() {
        let text = format!("{}: Path must not be empty", call.name);
        return Err(call.internal_error(text).into());
    }
    let is_64bit = call.flag(0);
    answer(call.system.redirection.apply(is_64bit, &path, target)?)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("addbackslash", |c| answer(path::add_backslash(&c.text(0)))),
    ("removebackslash", |c| {
        answer(path::remove_backslash(&c.text(0)))
    }),
    ("removebackslashunlessroot", |c| {
        answer(path::remove_backslash_unless_root(&c.text(0)))
    }),
    ("pathcombine", |c| {
        answer(path::combine(&c.text(0), &c.text(1)))
    }),
    ("pathhasinvalidcharacters", |c| {
        answer(path::has_invalid_characters(&c.text(0), c.flag(1)))
    }),
    ("pathisrooted", |c| answer(path::is_rooted(&c.text(0)))),
    ("pathnormalizeslashes", |c| {
        answer(path::normalize_slashes(&c.text(0)))
    }),
    ("pathsame", |c| answer(path::same(&c.text(0), &c.text(1)))),
    ("pathstartswith", |c| {
        let (text, start) = (c.text(0), c.text(1));
        answer(match c.flag(2) {
            true => path::starts_with(&text, &start),
            false => text.starts_with(&start),
        })
    }),
    ("pathendswith", |c| {
        let (text, end) = (c.text(0), c.text(1));
        answer(match c.flag(2) {
            true => path::ends_with(&text, &end),
            false => text.ends_with(&end),
        })
    }),
    ("pathconvertnormaltosuper", |c| {
        answer(path::to_super(&c.text(0)).unwrap_or_default())
    }),
    ("pathconvertsupertonormal", |c| {
        answer(path::to_normal(&c.text(0)))
    }),
    ("expandfilename", |c| {
        answer(path::expand_or_empty(&c.text(0)))
    }),
    ("expanduncfilename", |c| {
        let path = path::expand_or_empty(&c.text(0));
        answer(files::universal_path(&path).unwrap_or(path))
    }),
    ("extractfiledir", |c| answer(path::dir(&c.text(0)))),
    ("extractfiledrive", |c| answer(path::drive(&c.text(0)))),
    ("extractfileext", |c| answer(path::extension(&c.text(0)))),
    ("extractfilename", |c| answer(path::name(&c.text(0)))),
    ("extractfilepath", |c| {
        answer(path::dir_with_slash(&c.text(0)))
    }),
    ("changefileext", |c| {
        answer(path::change_extension(&c.text(0), &c.text(1)))
    }),
    ("extractrelativepath", |c| {
        answer(delphi::relative_path(&c.text(0), &c.text(1)))
    }),
    ("filesearch", |c| {
        answer(search(&c.text(0), &c.text(1)).unwrap_or_default())
    }),
    ("getshortname", |c| answer(files::short_path(&c.text(0)))),
    ("applypathredirrules", |c| {
        let target = match c.int(2) {
            0 => Target::Current,
            1 => Target::Native,
            2 => Target::Bit32,
            _ => Target::Bit32PreferSystem32,
        };
        redirect(c, target)
    }),
    ("applypathredirrulesforcurrentprocess", |c| {
        redirect(c, Target::Current)
    }),
];
