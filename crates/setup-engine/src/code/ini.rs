// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for `.ini` files.

use setup_win::ini;

use super::call::{DONE, Function, answer};

/// Reads a number. A range counts if its ends differ.
fn number(section: &str, key: &str, default: i32, [min, max]: [i32; 2], file: &str) -> i32 {
    let text = ini::get(section, key, "", file);
    let value = iss::number::str_to_int(&text);
    value
        .filter(|&value| min == max || (min..=max).contains(&value))
        .unwrap_or(default)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("getinistring", |c| {
        answer(ini::get(&c.text(0), &c.text(1), &c.text(2), &c.text(3)))
    }),
    ("getiniint", |c| {
        let range = [c.int(3), c.int(4)];
        answer(number(&c.text(0), &c.text(1), c.int(2), range, &c.text(5)))
    }),
    ("getinibool", |c| {
        let default = i32::from(c.flag(2));
        answer(number(&c.text(0), &c.text(1), default, [0, 0], &c.text(3)) != 0)
    }),
    ("inikeyexists", |c| {
        answer(ini::key_exists(&c.text(0), &c.text(1), &c.text(2)))
    }),
    ("isinisectionempty", |c| {
        answer(ini::section_is_empty(&c.text(0), &c.text(1)))
    }),
    ("setinistring", |c| {
        answer(ini::set(&c.text(0), &c.text(1), &c.text(2), &c.text(3)))
    }),
    ("setiniint", |c| {
        let value = c.int(2).to_string();
        answer(ini::set(&c.text(0), &c.text(1), &value, &c.text(3)))
    }),
    ("setinibool", |c| {
        let value = u8::from(c.flag(2)).to_string();
        answer(ini::set(&c.text(0), &c.text(1), &value, &c.text(3)))
    }),
    ("deleteinientry", |c| {
        ini::delete_key(&c.text(0), &c.text(1), &c.text(2));
        DONE
    }),
    ("deleteinisection", |c| {
        ini::delete_section(&c.text(0), &c.text(1));
        DONE
    }),
];
