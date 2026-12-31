// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! A call of a function by the script.

use std::ops::{Deref, DerefMut};

use pascal_script::vm::{self, ProcRef, Value};

use crate::app::Cx;

/// What a function gives back. `Value::None` is for procedures.
pub(super) type Answer = Result<Value, vm::Error>;

/// A function that a script can call.
pub(super) type Function = fn(&mut Call<'_>) -> Answer;

/// The answer of a procedure.
pub(super) const DONE: Answer = Ok(Value::None);

/// The answer of a function.
pub(super) fn answer(value: impl Into<Value>) -> Answer {
    Ok(value.into())
}

/// A call, with its arguments. Arguments by reference go back into their variables.
pub(super) struct Call<'a> {
    pub cx: Cx<'a>,
    /// The name of the function.
    pub name: &'a str,
    pub args: &'a mut [Value],
}

impl<'a> Deref for Call<'a> {
    type Target = Cx<'a>;

    fn deref(&self) -> &Cx<'a> {
        &self.cx
    }
}

impl DerefMut for Call<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cx
    }
}

/// The text of a value, with bytes in the code page of the system.
pub(super) fn text_of(value: &Value) -> String {
    match value {
        Value::Ansi(bytes) => setup_win::system::from_ansi(bytes),
        value => value.as_string().unwrap_or_default(),
    }
}

/// Makes an array of texts.
pub(super) fn texts<S: AsRef<str>>(texts: impl IntoIterator<Item = S>) -> Value {
    Value::array(
        texts
            .into_iter()
            .map(|text| Value::string(text.as_ref()))
            .collect(),
    )
}

impl Call<'_> {
    pub(super) fn text(&self, index: usize) -> String {
        self.args.get(index).map(text_of).unwrap_or_default()
    }

    /// The bytes of an `AnsiString`.
    pub(super) fn bytes(&self, index: usize) -> Vec<u8> {
        match self.args.get(index) {
            Some(Value::Ansi(bytes)) => bytes.to_vec(),
            Some(Value::Wide(units)) => setup_win::system::wide_to_ansi(units),
            _ => Vec::new(),
        }
    }

    /// The units of a `String`.
    pub(super) fn units(&self, index: usize) -> Vec<u16> {
        match self.args.get(index) {
            Some(Value::Wide(units)) => units.to_vec(),
            _ => setup_win::text::wide(self.text(index)),
        }
    }

    pub(super) fn long(&self, index: usize) -> i64 {
        self.args
            .get(index)
            .and_then(Value::as_int)
            .unwrap_or_default()
    }

    pub(super) fn int(&self, index: usize) -> i32 {
        self.long(index) as i32
    }

    pub(super) fn number(&self, index: usize) -> u32 {
        self.long(index) as u32
    }

    pub(super) fn flag(&self, index: usize) -> bool {
        self.long(index) != 0
    }

    pub(super) fn real(&self, index: usize) -> f64 {
        self.args
            .get(index)
            .and_then(Value::as_real)
            .unwrap_or_default()
    }

    /// A character, which is 0 for none.
    pub(super) fn character(&self, index: usize) -> Option<char> {
        char::from_u32(self.number(index)).filter(|&character| character != '\0')
    }

    pub(super) fn items(&self, index: usize) -> Vec<Value> {
        self.args
            .get(index)
            .and_then(Value::items)
            .unwrap_or_default()
    }

    pub(super) fn texts(&self, index: usize) -> Vec<String> {
        self.items(index).iter().map(text_of).collect()
    }

    pub(super) fn proc(&self, index: usize) -> ProcRef {
        match self.args.get(index) {
            Some(Value::Proc(proc)) => *proc,
            _ => ProcRef::Nil,
        }
    }

    /// Sets an argument that is passed by reference.
    pub(super) fn set(&mut self, index: usize, value: impl Into<Value>) {
        if let Some(argument) = self.args.get_mut(index) {
            *argument = value.into();
        }
    }
}
