// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for windows, messages and libraries of other programs.

use setup_win::{library, messages, shell};

use super::call::{DONE, Function, answer};

const BROADCAST: isize = 0xffff;

pub(super) const TABLE: &[(&str, Function)] = &[
    ("sleep", |c| {
        std::thread::sleep(std::time::Duration::from_millis(c.number(0).into()));
        DONE
    }),
    ("findwindowbyclassname", |c| {
        answer(messages::find_window(Some(&c.text(0)), None) as i64)
    }),
    ("findwindowbywindowname", |c| {
        answer(messages::find_window(None, Some(&c.text(0))) as i64)
    }),
    ("sendmessage", |c| {
        let window = c.long(0) as isize;
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::send(window, c.number(1), c.long(2) as usize, c.long(3) as isize)
        } as i64)
    }),
    ("postmessage", |c| {
        let window = c.long(0) as isize;
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::post(window, c.number(1), c.long(2) as usize, c.long(3) as isize)
        })
    }),
    ("sendnotifymessage", |c| {
        let window = c.long(0) as isize;
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::notify(window, c.number(1), c.long(2) as usize, c.long(3) as isize)
        })
    }),
    ("sendbroadcastmessage", |c| {
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::send(
                BROADCAST,
                c.number(0),
                c.long(1) as usize,
                c.long(2) as isize,
            )
        } as i64)
    }),
    ("postbroadcastmessage", |c| {
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::post(
                BROADCAST,
                c.number(0),
                c.long(1) as usize,
                c.long(2) as isize,
            )
        })
    }),
    ("sendbroadcastnotifymessage", |c| {
        // SAFETY: what the message means is up to the script.
        answer(unsafe {
            messages::notify(
                BROADCAST,
                c.number(0),
                c.long(1) as usize,
                c.long(2) as isize,
            )
        })
    }),
    ("registerwindowmessage", |c| {
        answer(messages::register(&c.text(0)))
    }),
    ("loaddll", |c| {
        let library = library::load(&c.text(0), false);
        c.set(1, library.map_or_else(|code| code.0, |_| 0) as i32);
        answer(library.map_or(0, |library| library.0 as i64))
    }),
    ("calldllproc", |c| {
        let library = library::Library(c.long(0) as isize);
        let Ok(function) = library::function(library, &c.text(1)) else {
            return answer(false);
        };
        let arguments = [c.long(2) as u64, c.long(3) as u64];
        c.ui.settle();
        // SAFETY: the script says that the function takes two numbers.
        let result = unsafe { library::call(function, &arguments) };
        c.set(4, result.integer as i64);
        answer(true)
    }),
    ("freedll", |c| {
        // SAFETY: the script says that it does not need the library anymore.
        answer(unsafe { library::free(library::Library(c.long(0) as isize)) })
    }),
    ("cofreeunusedlibraries", |_| {
        shell::free_unused_libraries();
        DONE
    }),
];
