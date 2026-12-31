// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for files and directories.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
    time::Duration,
};

use pascal_script::vm::Value;
use setup_win::{
    Code,
    files::{self, Found},
    system,
};

use super::call::{Answer, Call, DONE, Function, answer, texts};
use crate::{Error, delphi::lines, files::Tree, path};

const SHARE_READ: u32 = 1;
const SHARE_READ_WRITE: u32 = 3;
const SHARE_ALL: u32 = 7;

/// The text of Windows for an error.
pub(crate) fn system_text(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => Code(code as u32).describe(),
        None => error.to_string(),
    }
}

fn size(path: &str) -> Option<u64> {
    let file = OpenOptions::new()
        .access_mode(0)
        .share_mode(SHARE_ALL)
        .open(path);
    let metadata = file.ok()?.metadata().ok()?;
    (!metadata.is_dir()).then_some(metadata.len())
}

fn read(path: &str, sharing: u32) -> Option<Vec<u8>> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(sharing)
        .open(path)
        .ok()?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    Some(data)
}

fn load_text(call: &mut Call<'_>, sharing: u32) -> Answer {
    let data = read(&call.text(0), sharing);
    let found = data.is_some();
    if let Some(data) = data {
        call.set(1, Value::ansi(data));
    }
    answer(found)
}

fn load_lines(call: &mut Call<'_>, sharing: u32) -> Answer {
    let data = read(&call.text(0), sharing);
    let found = data.is_some();
    if let Some(data) = data {
        let text = match lines::decode_utf8(&data) {
            Some(text) => text,
            None => system::from_ansi(&data),
        };
        call.set(1, texts(lines::split(&text)));
    }
    answer(found)
}

/// Opens a file that nobody else may open, for writing at its end.
fn open_to_write(path: &str, appends: bool) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .read(appends)
        .write(true)
        .create(true)
        .truncate(!appends)
        .share_mode(0)
        .open(path)?;
    file.seek(SeekFrom::End(0))?;
    Ok(file)
}

fn save_lines(call: &mut Call<'_>, is_utf8: bool, has_mark: bool) -> Answer {
    let items = call.items(1);
    let save = |mut file: File| -> io::Result<()> {
        let mut data = Vec::new();
        if !items.is_empty() {
            if file.metadata()?.len() == 0 {
                if is_utf8 && has_mark {
                    data.extend(b"\xef\xbb\xbf");
                }
            } else {
                let mut last = [0];
                file.seek(SeekFrom::End(-1))?;
                file.read_exact(&mut last)?;
                // Completes the line that is there.
                data.extend(match last {
                    [b'\n'] => &b""[..],
                    [b'\r'] => b"\n",
                    _ => b"\r\n",
                });
            }
        }
        for item in &items {
            let text = super::call::text_of(item);
            match is_utf8 {
                true => data.extend(text.as_bytes()),
                false => data.extend(system::wide_to_ansi(&setup_win::text::wide(&text))),
            }
            data.extend(b"\r\n");
        }
        file.write_all(&data)
    };
    let result = open_to_write(&call.text(0), call.flag(2)).and_then(save);
    answer(result.is_ok())
}

/// The time as the two halves that `TFileTime` has.
fn time(ticks: u64) -> Value {
    Value::record(vec![(ticks as u32).into(), ((ticks >> 32) as u32).into()])
}

fn record(found: &Found, handle: i64) -> Value {
    Value::record(vec![
        found.name.as_str().into(),
        found.attributes.0.into(),
        ((found.size >> 32) as u32).into(),
        (found.size as u32).into(),
        time(found.created),
        time(found.accessed),
        time(found.written),
        found.short_name.as_str().into(),
        handle.into(),
    ])
}

/// The number of a search, which is the last field of its record.
fn search_handle(call: &Call<'_>, index: usize) -> i64 {
    call.items(index)
        .last()
        .and_then(Value::as_int)
        .unwrap_or_default()
}

/// Sets the number of a search, and keeps the other fields.
fn set_search_handle(call: &mut Call<'_>, index: usize, handle: i64) {
    let mut fields = call.items(index);
    if let Some(field) = fields.last_mut() {
        *field = handle.into();
        call.set(index, Value::record(fields));
    }
}

fn find_first(call: &mut Call<'_>) -> Answer {
    let mut find = files::find(&call.text(0));
    let Some(found) = find.next() else {
        set_search_handle(call, 1, 0);
        return answer(false);
    };
    let handle = find.as_raw() as i64;
    call.set(1, record(&found, handle));
    call.code.finds.insert(handle, find);
    answer(true)
}

fn find_next(call: &mut Call<'_>) -> Answer {
    let handle = search_handle(call, 0);
    let found = call.code.finds.get_mut(&handle).and_then(Iterator::next);
    if let Some(found) = &found {
        call.set(0, record(found, handle));
    }
    answer(found.is_some())
}

fn delete_tree(call: &mut Call<'_>) -> Answer {
    let deleted = Tree {
        is_dir: call.flag(1),
        strip_read_only: true,
        delete_files: call.flag(2),
        delete_subdirs: call.flag(3),
        break_on_error: false,
        remove: &mut |path, is_dir| match is_dir {
            true => files::remove_dir(path).is_ok(),
            false => files::delete(path).is_ok(),
        },
    }
    .delete(&call.text(0));
    answer(deleted)
}

fn delete_later(call: &mut Call<'_>) -> Answer {
    let file = call.text(0);
    for tries in 0..call.int(1) {
        if tries > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        if matches!(files::delete(&file), Ok(()) | Err(Code(2 | 3))) {
            break;
        }
    }
    DONE
}

fn space(path: &str) -> Option<(u64, u64)> {
    files::disk_space(&path::add_backslash(&path::expand_or_empty(path)))
}

fn small_space(call: &mut Call<'_>) -> Answer {
    let space = space(&call.text(0));
    if let Some((free, total)) = space {
        let unit = if call.flag(1) { 1 << 20 } else { 1 };
        let shorten = |bytes: u64| (bytes / unit).min(i32::MAX as u64);
        call.set(2, shorten(free));
        call.set(3, shorten(total));
    }
    answer(space.is_some())
}

/// Changes whether the window of a `.pif` file closes with its program.
fn change_pif(call: &mut Call<'_>) -> Answer {
    const AT: u64 = 0x63;
    let closes = call.flag(1);
    let change = |mut file: File| {
        if file.metadata()?.len() < 0x171 {
            return Ok(false);
        }
        let mut flags = [0];
        file.seek(SeekFrom::Start(AT))?;
        file.read_exact(&mut flags)?;
        if (flags[0] & 0x10 != 0) != closes {
            file.seek(SeekFrom::Start(AT))?;
            file.write_all(&[flags[0] ^ 0x10])?;
        }
        Ok(true)
    };
    let result = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(call.text(0))
        .and_then(change);
    answer(result.map_err(|error: io::Error| Error::from(system_text(&error)))?)
}

fn create_link(call: &mut Call<'_>) -> Answer {
    let link = setup_win::shell::Link {
        description: &call.text(1),
        target: &call.text(2),
        parameters: &call.text(3),
        directory: &call.text(4),
        icon: &call.text(5),
        icon_index: call.int(6),
        show: call.int(7),
        ..Default::default()
    };
    let file = link
        .create(&call.text(0))
        .map_err(|error| call.object_error(&error))?;
    answer(file)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("fileexists", |c| answer(files::file_exists(&c.text(0)))),
    ("direxists", |c| answer(files::dir_exists(&c.text(0)))),
    ("fileordirexists", |c| {
        answer(files::attributes(&c.text(0)).is_ok())
    }),
    ("filesize", |c| {
        let size = size(&c.text(0));
        if let Some(size) = size {
            c.set(1, size.min(i32::MAX as u64));
        }
        answer(size.is_some())
    }),
    ("filesize64", |c| {
        let size = size(&c.text(0));
        if let Some(size) = size {
            c.set(1, size);
        }
        answer(size.is_some())
    }),
    ("copyfile", copy),
    ("filecopy", copy),
    ("renamefile", |c| {
        let from = c.text(0);
        answer(!c.is_running_exe(&from) && files::rename(&from, &c.text(1)).is_ok())
    }),
    ("deletefile", |c| answer(files::delete(&c.text(0)).is_ok())),
    ("createdir", |c| {
        answer(files::create_dir(&c.text(0)).is_ok())
    }),
    ("removedir", |c| {
        answer(files::remove_dir(&c.text(0)).is_ok())
    }),
    ("forcedirectories", |c| {
        answer(crate::files::force_directories(&c.text(0)).is_ok())
    }),
    ("deltree", delete_tree),
    ("delaydeletefile", delete_later),
    ("generateuniquename", |c| {
        let directory = path::add_backslash(&c.text(0));
        let name = setup_win::temp::unique_name(&directory, &c.text(1));
        answer(name.map_err(|code| c.windows_error("BCryptGenRandom", code))?)
    }),
    ("getspaceondisk", small_space),
    ("getspaceondisk64", |c| {
        let space = space(&c.text(0));
        if let Some((free, total)) = space {
            c.set(1, free);
            c.set(2, total);
        }
        answer(space.is_some())
    }),
    ("isprotectedsystemfile", |c| {
        answer(system::is_protected_file(&c.text(0)))
    }),
    ("setntfscompression", |c| {
        answer(files::set_compression(&c.text(0), c.flag(1)).is_ok())
    }),
    ("modifypiffile", change_pif),
    ("restartreplace", |c| {
        let to = c.text(1);
        let to = Some(to.as_str()).filter(|to| !to.is_empty());
        c.replace_on_restart(&c.text(0), to)?;
        DONE
    }),
    ("incrementsharedcount", |c| {
        let path = c.text(1);
        let (is_64bit, existed) = (c.flag(0), c.flag(2));
        c.increment_shared_count(is_64bit, &path, existed)?;
        DONE
    }),
    ("decrementsharedcount", |c| {
        let path = c.text(1);
        let is_64bit = c.flag(0);
        answer(c.decrement_shared_count(is_64bit, &path)?)
    }),
    ("registerserver", |c| {
        let path = c.text(1);
        let is_64bit = c.flag(0);
        c.register_server(false, is_64bit, &path)?;
        DONE
    }),
    ("unregisterserver", |c| {
        let path = c.text(1);
        let is_64bit = c.flag(0);
        answer(c.register_server(true, is_64bit, &path).is_ok())
    }),
    ("registertypelibrary", |c| {
        let path = c.text(1);
        check_type_library(c, "register")?;
        c.register_type_library(false, true, &path)?;
        DONE
    }),
    ("unregistertypelibrary", |c| {
        let path = c.text(1);
        check_type_library(c, "unregister")?;
        answer(c.register_type_library(true, true, &path).is_ok())
    }),
    ("unregisterfont", |c| {
        let (name, path) = (c.text(0), c.text(1));
        let per_user = c.flag(2);
        c.unregister_font(&name, &path, per_user);
        DONE
    }),
    ("createshelllink", create_link),
    ("unpinshelllink", |c| {
        let path = path::expand_or_empty(&path::to_normal(&c.text(0)));
        answer(setup_win::shell::unpin(&path))
    }),
    ("loadstringfromfile", |c| load_text(c, SHARE_READ)),
    ("loadstringfromlockedfile", |c| {
        load_text(c, SHARE_READ_WRITE)
    }),
    ("loadstringsfromfile", |c| load_lines(c, SHARE_READ)),
    ("loadstringsfromlockedfile", |c| {
        load_lines(c, SHARE_READ_WRITE)
    }),
    ("savestringtofile", |c| {
        let data = c.bytes(1);
        let result =
            open_to_write(&c.text(0), c.flag(2)).and_then(|mut file| file.write_all(&data));
        answer(result.is_ok())
    }),
    ("savestringstofile", |c| save_lines(c, false, false)),
    ("savestringstoutf8file", |c| save_lines(c, true, true)),
    ("savestringstoutf8filewithoutbom", |c| {
        save_lines(c, true, false)
    }),
    ("findfirst", find_first),
    ("findnext", find_next),
    ("findclose", |c| {
        let handle = search_handle(c, 0);
        c.code.finds.remove(&handle);
        set_search_handle(c, 0, 0);
        DONE
    }),
];

fn copy(call: &mut Call<'_>) -> Answer {
    let from = call.text(0);
    let copied =
        !call.is_running_exe(&from) && files::copy(&from, &call.text(1), call.flag(2)).is_ok();
    answer(copied)
}

fn check_type_library(call: &Call<'_>, verb: &str) -> Result<(), Error> {
    match call.flag(0) {
        true => Ok(()),
        false => Err(call.internal_error(format!(
            "Cannot {verb} 32-bit type libraries on this version of Setup"
        ))),
    }
}
