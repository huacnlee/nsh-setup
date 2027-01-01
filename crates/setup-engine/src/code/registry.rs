// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for the registry.

use pascal_script::vm::Value;
use setup_win::registry::{self, Access, Key, Root, Type, View};

use super::call::{Answer, Call, Function, answer, texts};
use crate::{Result, app::App};

/// The root key for the mode of the installation.
const AUTO: u32 = 1;
const BIT_64: u32 = 0x0200_0000;
const BIT_32: u32 = 0x0100_0000;
const VALID_FLAGS: u32 = BIT_32 | BIT_64;
const FLAG_MASK: u32 = 0x7f00_0000;

impl App {
    /// Splits a root key of the script into the view and the key of Windows.
    fn code_root(&self, root: u32) -> Result<(View, Root)> {
        let root = if root & !VALID_FLAGS == AUTO {
            root & VALID_FLAGS | self.install_root().0
        } else if root >> 31 == 1 && root & FLAG_MASK & !VALID_FLAGS == 0 {
            root
        } else {
            return Err(self.internal_error("Invalid RootKey value"));
        };
        let view = if root & BIT_32 != 0 {
            View::Bit32
        } else if root & BIT_64 != 0 {
            if !self.system.is_64bit() {
                return Err(self.internal_error(
                    "Cannot access 64-bit registry keys on this version of Windows",
                ));
            }
            View::Bit64
        } else {
            self.default_view()
        };
        Ok((view, Root(root & !FLAG_MASK)))
    }
}

/// Opens the key that the first two arguments name.
fn open(call: &Call<'_>, access: Access) -> Result<Option<Key>> {
    let (view, root) = call.code_root(call.number(0))?;
    Ok(Key::open(view, root, &call.text(1), access).ok())
}

fn units(data: &[u8]) -> Vec<u16> {
    let (pairs, _) = data.as_chunks();
    pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
}

fn read_text(key: &Key, name: &str, is_multi: bool) -> Option<Vec<u16>> {
    let (kind, data) = key.get(name).ok()?;
    let fits = match is_multi {
        true => kind == Type::MULTI_STRING,
        false => matches!(kind, Type::STRING | Type::EXPAND_STRING),
    };
    if !fits {
        return None;
    }
    let mut text = units(&data);
    while text.last() == Some(&0) {
        text.pop();
    }
    // Each text of a list ends with a zero.
    if is_multi && !text.is_empty() {
        text.push(0);
    }
    Some(text)
}

fn query(call: &mut Call<'_>, read: impl Fn(&Key, &str) -> Option<Value>) -> Answer {
    let name = call.text(2);
    let value = open(call, Access::Read)?.and_then(|key| read(&key, &name));
    let found = value.is_some();
    if let Some(value) = value {
        call.set(3, value);
    }
    answer(found)
}

fn write(
    call: &Call<'_>,
    access: Access,
    write: impl Fn(&Key, &str) -> setup_win::Result<()>,
) -> Answer {
    let (view, root) = call.code_root(call.number(0))?;
    let result = Key::create(view, root, &call.text(1), access)
        .and_then(|(key, _)| write(&key, &call.text(2)));
    answer(result.is_ok())
}

fn write_units(key: &Key, name: &str, kind: Type, text: &[u16]) -> setup_win::Result<()> {
    let data: Vec<u8> = text
        .iter()
        .chain(&[0])
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    key.set(name, kind, &data)
}

fn names(call: &mut Call<'_>, access: Access, read: impl Fn(&Key) -> Vec<String>) -> Answer {
    let Some(key) = open(call, access)? else {
        return answer(false);
    };
    let names = texts(read(&key));
    call.set(2, names);
    answer(true)
}

fn delete(call: &Call<'_>, delete: impl Fn(View, Root, &str) -> setup_win::Result<()>) -> Answer {
    let (view, root) = call.code_root(call.number(0))?;
    answer(delete(view, root, &call.text(1)).is_ok())
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("regkeyexists", |c| answer(open(c, Access::Read)?.is_some())),
    ("regvalueexists", |c| {
        answer(open(c, Access::Read)?.is_some_and(|key| key.has(&c.text(2))))
    }),
    ("regquerystringvalue", |c| {
        query(c, |key, name| {
            Some(Value::Wide(read_text(key, name, false)?.into()))
        })
    }),
    ("regquerymultistringvalue", |c| {
        query(c, |key, name| {
            Some(Value::Wide(read_text(key, name, true)?.into()))
        })
    }),
    ("regquerydwordvalue", |c| {
        query(c, |key, name| key.dword(name).map(Value::from))
    }),
    ("regquerybinaryvalue", |c| {
        query(c, |key, name| Some(Value::ansi(key.get(name).ok()?.1)))
    }),
    ("regwritestringvalue", |c| {
        write(c, Access::ReadWrite, |key, name| {
            let kind = match key.value_type(name) {
                Some(Type::EXPAND_STRING) => Type::EXPAND_STRING,
                _ => Type::STRING,
            };
            write_units(key, name, kind, &c.units(3))
        })
    }),
    ("regwriteexpandstringvalue", |c| {
        write(c, Access::Write, |key, name| {
            write_units(key, name, Type::EXPAND_STRING, &c.units(3))
        })
    }),
    ("regwritemultistringvalue", |c| {
        write(c, Access::Write, |key, name| {
            let mut text = c.units(3);
            if text.last().is_some_and(|&last| last != 0) {
                text.push(0);
            }
            write_units(key, name, Type::MULTI_STRING, &text)
        })
    }),
    ("regwritedwordvalue", |c| {
        write(c, Access::Write, |key, name| {
            key.set_dword(name, c.number(3))
        })
    }),
    ("regwritebinaryvalue", |c| {
        write(c, Access::Write, |key, name| {
            key.set(name, Type::BINARY, &c.bytes(3))
        })
    }),
    ("regdeletevalue", |c| {
        let key = open(c, Access::Write)?;
        answer(key.is_some_and(|key| key.delete(&c.text(2)).is_ok()))
    }),
    ("regdeletekeyincludingsubkeys", |c| {
        delete(c, registry::delete_tree)
    }),
    ("regdeletekeyifempty", |c| {
        delete(c, registry::delete_if_empty)
    }),
    ("reggetsubkeynames", |c| {
        names(c, Access::List, Key::subkeys)
    }),
    ("reggetvaluenames", |c| names(c, Access::Read, Key::values)),
];
