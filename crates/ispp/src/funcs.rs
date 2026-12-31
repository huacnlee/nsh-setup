// Portions ported from Inno Setup (ISPP.Funcs.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The support functions.

use std::{cmp::Ordering, fmt::Write, io::Read};

use md5::Digest;

use crate::{
    consts::*,
    datetime::{DateTime, format_date_time},
    engine::{Engine, Handle, OutLine},
    format::{Arg, format},
    host::{BOM, ExecError, ExecEvent, ExecRequest, RegValue, RegView, attributes},
    peversion,
    strutil::{copy, fold, pos, rpos, same_text, trim, utf16_len},
    value::{Exc, Result, Typ, Value},
};

/// Parameter types: any, integer, string.
#[derive(Clone, Copy, PartialEq, Eq)]
enum T {
    A,
    I,
    S,
}

type Handler = fn(&mut Engine<'_>, &[Value]) -> Result<Value>;

pub(crate) struct Function {
    pub(crate) name: &'static str,
    types: &'static [T],
    minimum: usize,
    /// Whether more arguments than `types` are allowed.
    many: bool,
    handler: Handler,
}

const fn f(name: &'static str, types: &'static [T], minimum: usize, handler: Handler) -> Function {
    Function {
        name,
        types,
        minimum,
        many: false,
        handler,
    }
}

pub(crate) static FUNCTIONS: &[Function] = {
    use T::*;
    &[
        f("Int", &[A, I], 1, int),
        f("Str", &[A], 1, |_, p| Ok(Value::Str(p[0].to_str()))),
        f("FileExists", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            Ok(Value::bool(e.file_exists(&name)))
        }),
        f("DirExists", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            Ok(Value::bool(e.host.file_info(&name).is_ok_and(|i| i.is_dir)))
        }),
        f("ForceDirectories", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            Ok(Value::bool(
                !name.is_empty() && e.host.create_dir_all(&name).is_ok(),
            ))
        }),
        f("FileSize", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            let info = e.host.file_info(&name).ok().filter(|i| !i.is_dir);
            Ok(Value::Int(info.map_or(-1, |i| i.len as i64)))
        }),
        f("ReadIni", &[S, S, S, S], 3, |e, p| {
            let name = full_path(e, &p[0])?;
            let v = e.host.read_ini(&name, p[1].as_str(), p[2].as_str())?;
            Ok(v.map_or_else(|| Value::str(arg_str(p, 3)), Value::str))
        }),
        f("WriteIni", &[S, S, S, A], 4, |e, p| {
            let name = full_path(e, &p[0])?;
            e.host
                .write_ini(&name, p[1].as_str(), p[2].as_str(), &p[3].to_str())?;
            Ok(Value::Null)
        }),
        f("ReadReg", &[I, S, S, A], 2, read_reg),
        f("Exec", &[S, S, S, I, I], 1, exec),
        f("ExecAndGetFirstLine", &[S, S, S], 1, exec_first_line),
        f("Copy", &[S, I, I], 2, |_, p| {
            let max = i64::from(i32::MAX);
            let count = p.get(2).map_or(max, Value::as_i64).min(max);
            Ok(Value::str(copy(p[0].as_str(), p[1].as_i64(), count)))
        }),
        f("Pos", &[S, S], 2, |_, p| {
            Ok(Value::Int(pos(p[0].as_str(), p[1].as_str())))
        }),
        f("RPos", &[S, S], 2, |_, p| {
            Ok(Value::Int(rpos(p[0].as_str(), p[1].as_str())))
        }),
        f("Len", &[S], 1, |_, p| {
            Ok(Value::Int(utf16_len(p[0].as_str()) as i64))
        }),
        f("GetVersionNumbersString", &[S], 1, |e, p| {
            let v = version_info(e, &p[0])?.and_then(|v| v.file_version);
            Ok(v.map_or(Value::Null, |[a, b, c, d]| {
                Value::str(format!("{a}.{b}.{c}.{d}"))
            }))
        }),
        f("ComparePackedVersion", &[I, I], 2, |_, p| {
            Ok(Value::Int(
                match (p[0].as_i64() as u64).cmp(&(p[1].as_i64() as u64)) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                },
            ))
        }),
        f("SamePackedVersion", &[I, I], 2, |_, p| {
            Ok(Value::bool(p[0].as_i64() == p[1].as_i64()))
        }),
        f("GetStringFileInfo", &[S, S, I], 2, string_file_info),
        f("SaveToFile", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            e.save_output(0, &name)?;
            Ok(Value::Null)
        }),
        f("Find", &[I, S, I, S, I, S, I], 2, find_line),
        f("SetupSetting", &[S], 1, |e, p| {
            let line = find_setting(&e.pps[0].output, p[0].as_str()).0;
            let value = line.and_then(|i| e.pps[0].output[i].text.split_once('='));
            Ok(Value::str(value.map_or("", |(_, v)| trim(v))))
        }),
        f("SetSetupSetting", &[S, S], 2, set_setup_setting),
        f("LowerCase", &[S], 1, |_, p| {
            Ok(Value::str(p[0].as_str().to_ascii_lowercase()))
        }),
        f("UpperCase", &[S], 1, |_, p| {
            Ok(Value::str(p[0].as_str().to_ascii_uppercase()))
        }),
        f("EntryCount", &[S], 1, entry_count),
        f("GetEnv", &[S], 1, get_env),
        f("DeleteFile", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            e.temp_files.insert(name);
            Ok(Value::Null)
        }),
        f("DeleteFileNow", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            Ok(Value::bool(e.host.remove_file(&name).is_ok()))
        }),
        f("CopyFile", &[S, S], 2, |e, p| {
            let (from, to) = (full_path(e, &p[0])?, full_path(e, &p[1])?);
            Ok(Value::bool(e.host.copy_file(&from, &to).is_ok()))
        }),
        f("ReadEnv", &[S], 1, get_env),
        f("FindFirst", &[S, I], 2, find_first),
        f("FindNext", &[I], 1, |e, p| {
            let Some(Handle::Find { names, index }) = handle(e, &p[0]) else {
                return Err(Exc::other(BAD_FIND_HANDLE));
            };
            let more = *index + 1 < names.len();
            *index += usize::from(more);
            Ok(Value::bool(more))
        }),
        f("FindGetFileName", &[I], 1, |e, p| match handle(e, &p[0]) {
            Some(Handle::Find { names, index }) => Ok(Value::str(names[*index].as_str())),
            _ => Err(Exc::other(BAD_FIND_HANDLE)),
        }),
        f("FindClose", &[I], 1, |e, p| {
            close(
                e,
                &p[0],
                |h| matches!(h, Handle::Find { .. }),
                BAD_FIND_HANDLE,
            )
        }),
        f("FileOpen", &[S], 1, |e, p| {
            let path = full_path(e, &p[0])?;
            Ok(Value::Int(match read_text(e, &path) {
                Some(text) => new_handle(e, Handle::File { path, text, pos: 0 }),
                None => 0,
            }))
        }),
        f("FileRead", &[I], 1, |e, p| match handle(e, &p[0]) {
            Some(Handle::File { text, pos, .. }) => Ok(Value::str(read_line(text, pos))),
            _ => Err(Exc::other(BAD_FILE_HANDLE)),
        }),
        f("FileReset", &[I], 1, |e, p| {
            let Some(Handle::File { path, .. }) = handle(e, &p[0]) else {
                return Err(Exc::other(BAD_FILE_HANDLE));
            };
            let path = path.clone();
            let new = read_text(e, &path).ok_or_else(|| Exc::other("Failed to reset a file"))?;
            if let Some(Handle::File { text, pos, .. }) = handle(e, &p[0]) {
                (*text, *pos) = (new, 0);
            }
            Ok(Value::Null)
        }),
        f("FileEof", &[I], 1, |e, p| match handle(e, &p[0]) {
            Some(Handle::File { text, pos, .. }) => Ok(Value::bool(*pos >= text.len())),
            _ => Err(Exc::other(BAD_FILE_HANDLE)),
        }),
        f("FileClose", &[I], 1, |e, p| {
            close(
                e,
                &p[0],
                |h| matches!(h, Handle::File { .. }),
                BAD_FILE_HANDLE,
            )
        }),
        f("SaveStringToFile", &[S, S, I, I], 2, save_string),
        f("GetDateTimeString", &[S, S, S], 1, |e, p| {
            let now = e.host.now();
            Ok(date_time_string(
                e,
                p[0].as_str(),
                arg_str(p, 1),
                arg_str(p, 2),
                &now,
            ))
        }),
        f("GetFileDateTimeString", &[S, S, S, S], 2, |e, p| {
            let t = file_time(e, &p[0])?.ok_or_else(|| Exc::other("Invalid file name"))?;
            Ok(date_time_string(
                e,
                p[1].as_str(),
                arg_str(p, 2),
                arg_str(p, 3),
                &t,
            ))
        }),
        f("GetMD5OfFile", &[S], 1, hash_file::<md5::Md5>),
        f("GetMD5OfString", &[S], 1, hash_ansi::<md5::Md5>),
        f("GetMD5OfUnicodeString", &[S], 1, hash_unicode::<md5::Md5>),
        f("GetSHA1OfFile", &[S], 1, hash_file::<sha1::Sha1>),
        f("GetSHA1OfString", &[S], 1, hash_ansi::<sha1::Sha1>),
        f(
            "GetSHA1OfUnicodeString",
            &[S],
            1,
            hash_unicode::<sha1::Sha1>,
        ),
        f("GetSHA256OfFile", &[S], 1, hash_file::<sha2::Sha256>),
        f("GetSHA256OfString", &[S], 1, hash_ansi::<sha2::Sha256>),
        f(
            "GetSHA256OfUnicodeString",
            &[S],
            1,
            hash_unicode::<sha2::Sha256>,
        ),
        Function {
            name: "Format",
            types: &[S],
            minimum: 1,
            many: true,
            handler: format_func,
        },
        f("Trim", &[S], 1, |_, p| Ok(Value::str(trim(p[0].as_str())))),
        f("StringChange", &[S, S, S], 3, |_, p| {
            let (s, from) = (p[0].as_str(), p[1].as_str());
            // An empty pattern changes nothing (str::replace would insert between all characters)
            Ok(if from.is_empty() {
                p[0].clone()
            } else {
                Value::str(s.replace(from, p[2].as_str()))
            })
        }),
        f("IsWin64", &[], 0, |e, _| Ok(Value::bool(e.host.is_win64()))),
        f("Message", &[S], 1, |e, p| {
            e.status_msg(0, p[0].as_str())?;
            Ok(Value::Null)
        }),
        f("Warning", &[S], 1, |e, p| {
            e.warning_msg(0, p[0].as_str())?;
            Ok(Value::Null)
        }),
        f(ERROR, &[S], 1, |e, p| {
            let s = p[0].as_str();
            Err(e.error(0, if s.is_empty() { "Error" } else { s }))
        }),
        f("AddQuotes", &[S], 1, |_, p| {
            let s = trim(p[0].as_str());
            let quoted = s.starts_with('"') && s.ends_with('"');
            Ok(Value::str(if s.contains(' ') && !quoted {
                format!("\"{s}\"")
            } else {
                s.into()
            }))
        }),
        f("SameStr", &[S, S], 2, |_, p| {
            Ok(Value::bool(p[0].as_str() == p[1].as_str()))
        }),
        f("Is64BitPEImage", &[S], 1, |e, p| {
            let name = full_path(e, &p[0])?;
            Ok(Value::bool(peversion::is_64bit_pe(
                &mut *e.host.open(&name)?,
            )?))
        }),
        // The original leaves the following functions undocumented on purpose
        f("FileGetDateTime", &[S], 1, |e, p| {
            let t = file_time(e, &p[0])?;
            Ok(Value::Int(t.map_or(-1, |t| new_handle(e, Handle::Date(t)))))
        }),
        f("Now", &[], 0, |e, _| {
            let now = e.host.now();
            Ok(Value::Int(new_handle(e, Handle::Date(now))))
        }),
        f("DateTimeToDate", &[I], 1, |e, p| {
            Ok(Value::Int(date_of(e, &p[0])?.day_number()))
        }),
        f("DateTimeToTime", &[I], 1, |e, p| {
            Ok(Value::Int(date_of(e, &p[0])?.milliseconds()))
        }),
    ]
};

const ERROR: &str = "Error";
const BAD_FIND_HANDLE: &str = "Invalid find handle";
const BAD_FILE_HANDLE: &str = "Invalid file handle";

/// Checks the number and types of the arguments (`CheckParams`), then calls the function.
pub(crate) fn call(e: &mut Engine<'_>, func: &Function, params: &[Value]) -> Result<Value> {
    if params.len() < func.minimum {
        return Err(Exc::ident(INSUFFICIENT_PARAMS));
    }
    if !func.many && params.len() > func.types.len() {
        return Err(Exc::ident(TOO_MANY_ACTUAL_PARAMS));
    }
    for (t, v) in func.types.iter().zip(params) {
        match (t, v.typ()) {
            (T::A, _) | (_, Typ::Null) | (T::I, Typ::Int) | (T::S, Typ::Str) => {}
            (T::S, _) => return Err(Exc::ident(STRING_EXPECTED)),
            _ => return Err(Exc::ident(INTEGER_EXPECTED)),
        }
    }
    // Except for Error, any error within a function is reported again as a general exception
    (func.handler)(e, params).map_err(|x| {
        if func.name == ERROR {
            x
        } else {
            Exc::other(x.message())
        }
    })
}

fn arg_str(p: &[Value], i: usize) -> &str {
    p.get(i).map_or("", Value::as_str)
}

/// The full path, relative to the script's directory (`PrependPath`).
fn full_path(e: &mut Engine<'_>, name: &Value) -> Result<String> {
    let dir = e.source_path.clone();
    let name = e.prepend_dir_name(0, name.as_str(), &dir)?;
    Ok(e.host.expand_path(&name))
}

fn int(_: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    p[0].to_int().or_else(|x| p.get(1).cloned().ok_or(x))
}

fn get_env(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    Ok(Value::str(
        e.host.env_var(p[0].as_str()).unwrap_or_default(),
    ))
}

fn read_reg(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    const FLAG_MASK: i64 = 0x7F00_0000;
    const FLAG_32: i64 = 0x0100_0000;
    const FLAG_64: i64 = 0x0200_0000;
    let key = p[0].as_i64();
    if (key as u64) >> 31 != 1 || key & FLAG_MASK & !(FLAG_32 | FLAG_64) != 0 {
        return Err(Exc::other("Invalid root key value"));
    }
    let view = if key & FLAG_64 != 0 {
        if e.host.system_dir().is_some() && !e.host.is_win64() {
            return Err(Exc::other(
                "Cannot access 64-bit registry keys on this version of Windows",
            ));
        }
        RegView::Bits64
    } else if key & FLAG_32 != 0 {
        RegView::Bits32
    } else {
        RegView::Default
    };
    let root = (key & !FLAG_MASK) as u32;
    let v = e
        .host
        .read_registry(root, view, p[1].as_str(), arg_str(p, 2))
        .map_err(Exc::other)?;
    Ok(match v {
        Some(RegValue::Str(s)) => Value::str(s),
        Some(RegValue::Int(i)) => Value::Int(i),
        None => p.get(3).cloned().unwrap_or(Value::Null),
    })
}

/// Runs a program and passes its output on as status messages. The outer error means that this
/// system cannot run it; the inner error is a system error code.
fn run_program(
    e: &mut Engine<'_>,
    p: &[Value],
    wait: bool,
    show_cmd: u16,
    mut on_line: impl FnMut(&str),
) -> Result<std::result::Result<i32, i32>> {
    let working_dir = match p.get(2) {
        Some(d) => full_path(e, d)?,
        None => String::new(),
    };
    let request = ExecRequest {
        filename: p[0].as_str().to_owned(),
        params: arg_str(p, 1).to_owned(),
        working_dir,
        wait,
        show_cmd,
    };
    let mut process = match e.host.exec(&request) {
        Ok(x) => x,
        Err(ExecError::Code(c)) => return Ok(Err(c)),
        Err(ExecError::Unsupported(m)) => return Err(Exc::other(m)),
    };
    loop {
        match process.next_event()? {
            ExecEvent::Line(l) => {
                on_line(&l);
                e.status_msg(0, &format!("Exec output: {l}"))?;
            }
            ExecEvent::Problem(m) => e.warning_msg(0, &m)?,
            ExecEvent::Idle => e.host.idle(),
            ExecEvent::Exited(c) => return Ok(Ok(c)),
        }
    }
}

const SW_SHOWNORMAL: u16 = 1;

fn exec(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let given = |i: usize| p.get(i).filter(|v| !matches!(v, Value::Null));
    let wait = given(3).is_none_or(Value::as_bool);
    let show = match given(4) {
        Some(v) => u16::try_from(v.as_i64()).map_err(|_| Exc::other(RANGE_CHECK_ERROR))?,
        None => SW_SHOWNORMAL,
    };
    let r = run_program(e, p, wait, show, |_| {})?;
    Ok(match r {
        _ if !wait => Value::bool(r.is_ok()),
        Ok(c) | Err(c) => Value::Int(c.into()),
    })
}

fn exec_first_line(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let mut first: Option<String> = None;
    let r = run_program(e, p, true, SW_SHOWNORMAL, |l| {
        if first.is_none() && !trim(l).is_empty() {
            first = Some(l.to_owned());
        }
    })?;
    if let Err(code) = r {
        e.warning_msg(0, &format!("CreateProcess failed ({code})."))?;
        return Ok(Value::Null);
    }
    Ok(Value::str(first.unwrap_or_default()))
}

/// Reads the version resource. As with Win32, a file that cannot be read has no version info.
fn version_info(e: &mut Engine<'_>, name: &Value) -> Result<Option<peversion::VersionInfo>> {
    let name = full_path(e, name)?;
    Ok(e.host.version_info(&name).ok().flatten())
}

fn string_file_info(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let Some(info) = version_info(e, &p[0])? else {
        return Ok(Value::Null);
    };
    let name = p[1].as_str();
    let found = match p.get(2) {
        Some(l) => {
            let lang = u32::try_from(l.as_i64()).map_err(|_| Exc::other(RANGE_CHECK_ERROR))?;
            info.string(lang, name)
        }
        None => info.translations.iter().find_map(|&l| info.string(l, name)),
    };
    Ok(found.map_or(Value::Null, Value::str))
}

fn find_line(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    const WHERE_MASK: i32 = 0x03;
    const SENSITIVE: i32 = 0x04;
    const OR: i32 = 0x08;
    const NOT: i32 = 0x10;
    const TRIM: i32 = 0x20;
    let start = usize::try_from(p[0].as_i32()?).unwrap_or(0);
    let mut tests = Vec::new();
    for pair in p[1..].chunks(2) {
        let flags = pair.get(1).map_or(Ok(0), Value::as_i32)?;
        tests.push((fold(pair[0].as_str(), flags & SENSITIVE == 0), flags));
    }
    let trimmed = tests[0].1 & TRIM != 0;
    let meets = |line: &str, (what, flags): &(Vec<char>, i32)| {
        let line = fold(line, flags & SENSITIVE == 0);
        let r = match flags & WHERE_MASK {
            0 => line == *what,
            1 => line.starts_with(what),
            2 => line.ends_with(what),
            _ => what.is_empty() || line.windows(what.len()).any(|w| w == what),
        };
        r != (flags & NOT != 0)
    };
    let found = e.pps[0].output.iter().skip(start).position(|l| {
        let line = if trimmed { trim(&l.text) } else { &l.text };
        tests[1..].iter().fold(meets(line, &tests[0]), |found, t| {
            if t.1 & OR != 0 {
                found || meets(line, t)
            } else {
                found && meets(line, t)
            }
        })
    });
    Ok(Value::Int(found.map_or(-2, |i| (i + start) as i64)))
}

/// Finds a directive in the `[Setup]` section. Returns its line and the line of the first `[Setup]` tag.
fn find_setting(lines: &[OutLine], name: &str) -> (Option<usize>, Option<usize>) {
    let mut inside = false;
    let mut first = None;
    for (i, l) in lines.iter().enumerate() {
        let text = trim(&l.text);
        if text.starts_with('[') {
            inside = same_text(text, "[Setup]");
            if inside {
                first = first.or(Some(i));
            }
        } else if inside
            && text
                .split_once('=')
                .is_some_and(|(n, _)| same_text(trim(n), name))
        {
            return (Some(i), first);
        }
    }
    (None, first)
}

fn set_setup_setting(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let lines = &mut e.pps[0].output;
    let text = format!("{}={}", p[0].as_str(), p[1].as_str());
    match find_setting(lines, p[0].as_str()) {
        (Some(i), _) => lines[i].text = text,
        (None, section) => {
            let at = section.unwrap_or_else(|| {
                lines.push(OutLine {
                    text: "[Setup]".into(),
                    file: 0,
                    line: 0,
                });
                lines.len() - 1
            });
            lines.insert(
                at + 1,
                OutLine {
                    text,
                    file: 0,
                    line: 0,
                },
            );
        }
    }
    Ok(Value::Null)
}

fn entry_count(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let mut inside = false;
    let mut n = 0;
    for l in &e.pps[0].output {
        let text = trim(&l.text);
        if text.starts_with('[') {
            let name = copy(text, 2, utf16_len(text) as i64 - 2);
            inside = same_text(&name, p[0].as_str());
        } else if inside && !text.is_empty() && !text.starts_with(';') {
            n += 1;
        }
    }
    Ok(Value::Int(n))
}

fn new_handle(e: &mut Engine<'_>, h: Handle) -> i64 {
    e.handles.push(Some(h));
    e.handles.len() as i64
}

fn handle_index(v: &Value) -> Option<usize> {
    usize::try_from(v.as_i64()).ok()?.checked_sub(1)
}

fn handle<'a>(e: &'a mut Engine<'_>, v: &Value) -> Option<&'a mut Handle> {
    e.handles.get_mut(handle_index(v)?)?.as_mut()
}

fn close(e: &mut Engine<'_>, v: &Value, is: fn(&Handle) -> bool, msg: &str) -> Result<Value> {
    if !handle(e, v).is_some_and(|h| is(h)) {
        return Err(Exc::other(msg));
    }
    if let Some(h) = handle_index(v).and_then(|i| e.handles.get_mut(i)) {
        *h = None;
    }
    Ok(Value::Null)
}

fn find_first(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let pattern = full_path(e, &p[0])?;
    let special = attributes::HIDDEN | attributes::SYSTEM | attributes::DIRECTORY;
    let exclude = !(p[1].as_i32()? as u32) & special;
    let names: Vec<String> = e
        .host
        .find_files(&pattern)
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.attributes & exclude == 0)
        .map(|f| f.name)
        .collect();
    if names.is_empty() {
        return Ok(Value::Int(0));
    }
    Ok(Value::Int(new_handle(e, Handle::Find { names, index: 0 })))
}

/// Reads a text file: UTF-8 if it has a BOM, else ANSI. Ctrl+Z ends the file.
fn read_text(e: &mut Engine<'_>, name: &str) -> Option<Vec<char>> {
    let data = e.host.read(name).ok()?;
    let text = match data.strip_prefix(BOM) {
        Some(d) => String::from_utf8_lossy(d).into_owned(),
        None => e.host.decode_ansi(&data),
    };
    Some(text.chars().take_while(|&c| c != '\x1A').collect())
}

fn read_line(text: &[char], pos: &mut usize) -> String {
    let rest = &text[*pos..];
    let n = rest
        .iter()
        .position(|c| matches!(c, '\r' | '\n'))
        .unwrap_or(rest.len());
    let eol = if rest[n..].starts_with(&['\r', '\n']) {
        2
    } else {
        1
    };
    *pos = (*pos + n + eol).min(text.len());
    rest[..n].iter().collect()
}

fn save_string(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let name = full_path(e, &p[0])?;
    let append = p.get(2).is_none_or(Value::as_bool) && e.file_exists(&name);
    let utf8 = p.get(3).is_none_or(Value::as_bool);
    let mut data = Vec::new();
    if utf8 {
        if !append {
            data.extend(BOM);
        }
        data.extend(p[1].as_str().as_bytes());
    } else {
        data = e.host.encode_ansi(p[1].as_str());
    }
    Ok(Value::bool(e.host.write(&name, &data, append).is_ok()))
}

fn file_time(e: &mut Engine<'_>, name: &Value) -> Result<Option<DateTime>> {
    let name = full_path(e, name)?;
    Ok(e.host
        .file_info(&name)
        .ok()
        .filter(|i| !i.is_dir)
        .and_then(|i| i.modified))
}

fn date_of(e: &mut Engine<'_>, v: &Value) -> Result<DateTime> {
    match handle(e, v) {
        Some(Handle::Date(t)) => Ok(*t),
        _ => Err(Exc::other("Invalid datetime value")),
    }
}

fn date_time_string(
    e: &Engine<'_>,
    fmt: &str,
    date_separator: &str,
    time_separator: &str,
    t: &DateTime,
) -> Value {
    let mut settings = e.host.format_settings();
    if let Some(c) = date_separator.chars().next() {
        settings.date_separator = c;
    }
    if let Some(c) = time_separator.chars().next() {
        settings.time_separator = c;
    }
    Value::str(format_date_time(fmt, t, &settings))
}

fn hex(digest: &[u8]) -> Value {
    let mut s = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(s, "{b:02x}");
    }
    Value::str(s)
}

fn hash_file<D: Digest>(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let name = full_path(e, &p[0])?;
    let mut file = e.host.open(&name)?;
    let mut digest = D::new();
    let mut buf = vec![0; 65536];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hex(&digest.finalize())),
            n => digest.update(&buf[..n]),
        }
    }
}

fn hash_ansi<D: Digest>(e: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    Ok(hex(&D::digest(e.host.encode_ansi(p[0].as_str()))))
}

fn hash_unicode<D: Digest>(_: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let data: Vec<u8> = p[0]
        .as_str()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    Ok(hex(&D::digest(data)))
}

fn format_func(_: &mut Engine<'_>, p: &[Value]) -> Result<Value> {
    let mut args = Vec::new();
    for (i, v) in p[1..].iter().enumerate() {
        args.push(match v {
            Value::Int(i) => Arg::Int(*i),
            Value::Str(s) => Arg::Str(s),
            _ => {
                return Err(Exc::other(format!(
                    "Format: argument {} must be an integer or string",
                    i + 1
                )));
            }
        });
    }
    format(p[0].as_str(), &args)
        .map(Value::str)
        .map_err(Exc::other)
}
