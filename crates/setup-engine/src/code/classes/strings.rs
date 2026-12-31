// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! `TStrings`: lists of the script, and the lines and items of controls.

use std::cmp::Ordering;

use pascal_script::vm::{self, ObjectRef, ProcRef, Value};
use setup_forms::{Data, Id, Tree, check_list};

use super::{Body, object_at};
use crate::{
    Error, Result,
    app::App,
    code::call::{Answer, Call, answer},
    memo_lines,
    string_list::{Duplicates, StringList, lines},
};

type Found = std::result::Result<Option<Value>, vm::Error>;

fn compare(a: &str, b: &str, is_case_sensitive: bool) -> Ordering {
    setup_win::text::compare(a, b, is_case_sensitive)
}

pub(super) fn create() -> StringList {
    StringList::new("TStringList", compare)
}

/// The text of a text box, without the styles of a document.
fn memo_text(tree: &Tree, id: Id) -> String {
    match &tree[id].data {
        Data::Edit { rtf: Some(rtf), .. } => super::controls::document_text(rtf),
        _ => tree[id].text.clone(),
    }
}

/// The texts of a control as a list.
fn read(tree: &Tree, id: Id) -> StringList {
    let control = &tree[id];
    let class = match control.data {
        Data::Edit { .. } => "TMemoStrings",
        Data::List(_) if control.kind == setup_forms::Kind::ComboBox => "TComboBoxStrings",
        _ => "TListBoxStrings",
    };
    let mut list = StringList::new(class, compare);
    list.is_native = !matches!(control.data, Data::Edit { .. });
    match &control.data {
        Data::List(own) => {
            list.is_sorted = own.is_sorted;
            let objects = own.objects.iter().copied().chain(std::iter::repeat(0));
            let items = own.items.iter().cloned();
            list.items = items.zip(objects.map(|object| object as u64)).collect();
        }
        Data::CheckList { list: own, .. } => {
            let items = own.items.iter();
            list.items = items
                .map(|item| (item.caption.clone(), item.object))
                .collect();
        }
        _ => {
            let texts = lines(&memo_text(tree, id)).into_iter();
            list.items = texts.map(|line| (line, 0)).collect();
        }
    }
    list
}

/// Gives a list back to its control.
fn write(tree: &mut Tree, id: Id, list: StringList) {
    let is_memo = matches!(tree[id].data, Data::Edit { .. });
    if is_memo {
        tree.set_edit(id, &list.text());
        return;
    }
    let is_box_list = tree[id].kind == setup_forms::Kind::ListBox;
    match &mut tree[id].data {
        Data::List(own) => {
            // Selected items stay it wherever others come or go.
            let (old, new) = (own.items.len(), list.items.len());
            let pairs = || own.items.iter().zip(&list.items);
            let start = pairs().take_while(|(a, (b, _))| *a == b).count();
            let ends = own.items.iter().rev().zip(list.items.iter().rev());
            let end = ends.take_while(|(a, (b, _))| *a == b).count();
            let moved = |index: usize| match index {
                index if index < start || is_box_list && old == new => Some(index),
                index if index >= old - end.min(old - start) => (index + new).checked_sub(old),
                _ => None,
            };
            own.index = own.index.and_then(moved);
            own.selected = own.selected.iter().copied().filter_map(moved).collect();
            own.objects = list
                .items
                .iter()
                .map(|(_, object)| *object as i64)
                .collect();
            own.items = list.items.into_iter().map(|(text, _)| text).collect();
        }
        Data::CheckList { list: own, .. } => {
            // Items with the same text keep their boxes.
            let mut before: Vec<Option<check_list::Item>> = std::mem::take(&mut own.items)
                .into_iter()
                .map(Some)
                .collect();
            for (caption, object) in list.items {
                let same = |item: &&mut Option<check_list::Item>| {
                    item.as_ref().is_some_and(|item| item.caption == caption)
                };
                let kept = before.iter_mut().find(same).and_then(Option::take);
                let item = kept.unwrap_or_else(|| check_list::Item {
                    kind: check_list::ItemKind::Check,
                    caption: caption.clone(),
                    is_enabled: true,
                    follows_parent: true,
                    ..check_list::Item::default()
                });
                own.items.push(check_list::Item { object, ..item });
            }
        }
        _ => {}
    }
}

impl App {
    fn strings(&self, object: ObjectRef) -> Result<StringList> {
        match &self.object(object)?.body {
            Body::Strings(list) => Ok(list.clone()),
            Body::Items(id) => {
                let mut list = read(&self.ui.get().tree, *id);
                // What a script set for how the texts are joined.
                let values = &self.object(object)?.values;
                let character = |name: &str, default| {
                    let value = values.get(name).and_then(Value::as_int);
                    value
                        .and_then(|value| char::from_u32(value as u32))
                        .unwrap_or(default)
                };
                list.delimiter = character("delimiter", ',');
                list.quote = character("quotechar", '"');
                list.separator = character("namevalueseparator", '=');
                let strict = values.get("strictdelimiter").and_then(Value::as_bool);
                list.is_strict = strict.unwrap_or_default();
                Ok(list)
            }
            _ => Err(self.internal_error("The object is not a list of strings")),
        }
    }
}

/// The texts of a `TStrings` of the script.
pub(in crate::code) fn strings_of(app: &App, list: ObjectRef) -> Result<Vec<String>> {
    let list = app.strings(list)?;
    Ok(list.items.into_iter().map(|(text, _)| text).collect())
}

/// Puts other texts into a `TStrings` of the script.
pub(in crate::code) fn set_strings(
    call: &mut Call<'_>,
    list: ObjectRef,
    texts: Vec<String>,
) -> Result<()> {
    change(call, list, |list| {
        list.items.clear();
        for text in &texts {
            list.add(text, 0)?;
        }
        Ok(())
    })
}

/// Changes a list, and tells the script.
fn change<T>(
    call: &mut Call<'_>,
    object: ObjectRef,
    act: impl FnOnce(&mut StringList) -> std::result::Result<T, String>,
) -> Result<T> {
    let handles = |call: &Call<'_>, event| {
        let proc = call.code.object_handler(object, event);
        proc.unwrap_or_default() != ProcRef::Nil
    };
    if handles(call, "onchanging") {
        call.fire_object(object, "onchanging")?;
    }
    let result = match &mut call.object_mut(object)?.body {
        Body::Strings(list) => act(list)?,
        Body::Items(id) => {
            let id = *id;
            let mut list = call.strings(object)?;
            let result = act(&mut list)?;
            {
                let mut forms = call.ui.change();
                write(&mut forms.tree, id, list);
                forms.touch();
            }
            // A memo tells of any change of its text.
            if matches!(call.ui.get().tree[id].data, Data::Edit { .. }) {
                call.fire(id, "onchange")?;
            }
            result
        }
        _ => return Err(call.internal_error("The object is not a list of strings")),
    };
    if handles(call, "onchange") {
        call.fire_object(object, "onchange")?;
    }
    Ok(result)
}

pub(super) fn assign(call: &mut Call<'_>, object: ObjectRef, source: ObjectRef) -> Result<bool> {
    let Ok(source) = call.strings(source) else {
        return Ok(false);
    };
    change(call, object, |list| {
        list.items = source.items;
        list.delimiter = source.delimiter;
        list.quote = source.quote;
        list.separator = source.separator;
        list.is_strict = source.is_strict;
        list.is_case_sensitive = source.is_case_sensitive;
        list.is_sorted = source.is_sorted;
        list.duplicates = source.duplicates;
        Ok(())
    })?;
    Ok(true)
}

/// Reads a text file. Its first bytes may tell its encoding, or else it is in the code page of the system.
fn read_text(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => {
            let units = rest
                .chunks_exact(2)
                .map(|unit| u16::from_le_bytes([unit[0], unit[1]]));
            char::decode_utf16(units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        [0xFE, 0xFF, rest @ ..] => {
            let units = rest
                .chunks_exact(2)
                .map(|unit| u16::from_be_bytes([unit[0], unit[1]]));
            char::decode_utf16(units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        bytes => setup_win::system::from_ansi(bytes),
    }
}

/// The text box whose lines an object is, if it is that.
fn memo_of(app: &App, object: ObjectRef) -> Result<Option<Id>> {
    let Body::Items(id) = app.object(object)?.body else {
        return Ok(None);
    };
    let is_memo = matches!(app.ui.get().tree[id].data, Data::Edit { .. });
    Ok(is_memo.then_some(id))
}

/// Changes the lines of a text box. Returns nothing for what is the same as in other lists.
fn change_memo(call: &mut Call<'_>, id: Id, key: &str) -> Found {
    let old = memo_text(&call.ui.get().tree, id);
    let index = call.long(0);
    let mut value = Value::None;
    let new = match key {
        "add" | "append" => {
            let count = memo_lines::count(&old) as i64;
            if key == "add" {
                value = count.into();
            }
            memo_lines::insert(&old, count, &call.text(0))
        }
        "insert" => memo_lines::insert(&old, index, &call.text(1)),
        "delete" => memo_lines::delete(&old, index),
        "strings" => memo_lines::put(&old, index, &call.text(1)),
        // Windows tells nobody of this.
        "clear" => {
            call.change_tree(|tree| tree.set_edit(id, ""));
            return Ok(Some(value));
        }
        "text" => {
            let text = call.text(call.args.len().saturating_sub(1));
            Some(text).filter(|text| *text != old)
        }
        _ => return Ok(None),
    };
    if let Some(new) = new {
        call.change_tree(|tree| tree.set_edit(id, &new));
        call.fire(id, "onchange")?;
    }
    Ok(Some(value))
}

pub(super) fn method(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    if let Some(id) = memo_of(call, object)?
        && let Some(value) = change_memo(call, id, key)?
    {
        return Ok(Some(value));
    }
    let done = |()| Some(Value::None);
    let value = match key {
        "add" => {
            let text = call.text(0);
            let place = change(call, object, |list| list.add(&text, 0))?;
            Some(Value::from(place as i64))
        }
        "append" => {
            let text = call.text(0);
            change(call, object, |list| list.add(&text, 0).map(drop)).map(done)?
        }
        "addstrings" => {
            let source = call.strings(object_at(call, 0))?;
            change(call, object, |list| {
                source
                    .items
                    .iter()
                    .try_for_each(|(text, object)| list.add(text, *object).map(drop))
            })
            .map(done)?
        }
        "clear" => {
            if call.strings(object)?.items.is_empty() {
                return Ok(Some(Value::None));
            }
            change(call, object, |list| {
                list.items.clear();
                Ok(())
            })
            .map(done)?
        }
        "delete" => {
            let index = call.long(0);
            change(call, object, |list| list.delete(index)).map(done)?
        }
        "indexof" => {
            let place = call.strings(object)?.index_of(&call.text(0));
            Some(Value::from(place.map_or(-1, |place| place as i64)))
        }
        "insert" => {
            let (index, text) = (call.long(0), call.text(1));
            change(call, object, |list| list.insert(index, &text)).map(done)?
        }
        "find" => {
            let (found, place) = call.strings(object)?.search(&call.text(0));
            call.set(1, place as i64);
            Some(Value::from(found))
        }
        "sort" => change(call, object, |list| {
            list.sort();
            Ok(())
        })
        .map(done)?,
        "loadfromfile" => {
            let path = call.text(0);
            let bytes = super::streams::read_file(&path)?;
            let text = read_text(&bytes);
            change(call, object, |list| list.set_text(&text)).map(done)?
        }
        "savetofile" => {
            let path = call.text(0);
            let text = setup_win::text::wide(call.strings(object)?.text());
            super::streams::write_file(&path, &setup_win::system::wide_to_ansi(&text))?;
            Some(Value::None)
        }
        _ => None,
    };
    Ok(value)
}

pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    if let Some(id) = memo_of(call, object)? {
        let text = memo_text(&call.ui.get().tree, id);
        match key {
            "text" => return Ok(Some(text.as_str().into())),
            "count" => return Ok(Some((memo_lines::count(&text) as i64).into())),
            "strings" => return Ok(Some(memo_lines::get(&text, call.long(0)).into())),
            _ => {}
        }
    }
    let list = call.strings(object)?;
    if key == "strings" && list.class == "TComboBoxStrings" {
        let index = usize::try_from(call.long(0)).unwrap_or(usize::MAX);
        let text = list.items.get(index).map_or("", |(text, _)| text);
        return Ok(Some(text.into()));
    }
    let index = |call: &Call<'_>| list.index(call.long(0)).map_err(Error::from);
    let value: Answer = match key {
        "count" => answer(list.items.len() as i64),
        "text" => answer(list.text()),
        "strings" => answer(list.items[index(call)?].0.as_str()),
        "objects" => answer(ObjectRef(list.items[index(call)?].1)),
        "commatext" => answer(list.delimited(',', '"')),
        "delimitedtext" => answer(list.delimited(list.delimiter, list.quote)),
        "delimiter" => answer(u32::from(list.delimiter)),
        "quotechar" => answer(u32::from(list.quote)),
        "namevalueseparator" => answer(u32::from(list.separator)),
        "strictdelimiter" => answer(list.is_strict),
        "casesensitive" => answer(list.is_case_sensitive),
        "sorted" => answer(list.is_sorted),
        "duplicates" => answer(list.duplicates as i64),
        "capacity" => {
            let set = call.object(object)?.values.get(key).and_then(Value::as_int);
            let count = list.items.len() as i64;
            answer(set.unwrap_or_default().max(count))
        }
        _ => return Ok(None),
    };
    value.map(Some)
}

pub(super) fn set(
    call: &mut Call<'_>,
    object: ObjectRef,
    key: &str,
) -> std::result::Result<bool, vm::Error> {
    if let Some(id) = memo_of(call, object)?
        && change_memo(call, id, key)?.is_some()
    {
        return Ok(true);
    }
    let last = call.args.len().saturating_sub(1);
    let text = call.text(last);
    let character = call.character(last).unwrap_or('\0');
    let flag = call.flag(last);
    let mut quiet = |act: &dyn Fn(&mut StringList)| -> Result<bool> {
        let value = call.args[last].clone();
        let own = call.object_mut(object)?;
        match &mut own.body {
            Body::Strings(list) => act(list),
            _ => {
                own.values.insert(key.to_owned(), value);
            }
        }
        Ok(true)
    };
    Ok(match key {
        "delimiter" => quiet(&|list| list.delimiter = character)?,
        "quotechar" => quiet(&|list| list.quote = character)?,
        "namevalueseparator" => quiet(&|list| list.separator = character)?,
        "strictdelimiter" => quiet(&|list| list.is_strict = flag)?,
        "duplicates" => {
            let duplicates = match call.long(last) {
                1 => Duplicates::Accept,
                2 => Duplicates::Error,
                _ => Duplicates::Ignore,
            };
            let own = call.object_mut(object)?;
            if let Body::Strings(list) = &mut own.body {
                list.duplicates = duplicates;
            }
            true
        }
        "capacity" => {
            let value = call.args[last].clone();
            let own = call.object_mut(object)?;
            own.values.insert(key.to_owned(), value);
            true
        }
        "casesensitive" => {
            change(call, object, |list| {
                if list.is_case_sensitive != flag {
                    list.is_case_sensitive = flag;
                    if list.is_sorted {
                        list.sort();
                    }
                }
                Ok(())
            })?;
            true
        }
        "sorted" => {
            change(call, object, |list| {
                list.set_sorted(flag);
                Ok(())
            })?;
            true
        }
        "text" => {
            change(call, object, |list| list.set_text(&text))?;
            true
        }
        "commatext" => {
            change(call, object, |list| list.set_delimited(&text, ',', '"'))?;
            true
        }
        "delimitedtext" => {
            change(call, object, |list| {
                list.set_delimited(&text, list.delimiter, list.quote)
            })?;
            true
        }
        "strings" => {
            let index = call.long(0);
            change(call, object, |list| list.set(index, &text))?;
            true
        }
        "objects" => {
            let (index, value) = (call.long(0), object_at(call, last));
            change(call, object, |list| {
                let index = list.index(index)?;
                list.items[index].1 = value.0;
                Ok(())
            })?;
            true
        }
        _ => false,
    })
}
