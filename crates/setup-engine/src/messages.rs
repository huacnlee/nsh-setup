// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The texts of the active language.

use std::sync::Arc;

use iss::message_ids::message_index;

use crate::Error;

/// The texts of a language, by the names in the `[Messages]` section.
#[derive(Clone, Debug, Default)]
pub struct Messages(Arc<Vec<String>>);

/// Puts arguments where `%1` to `%9` are. `%%` is one percent sign.
pub fn format(text: &str, arguments: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let argument = rest
            .chars()
            .next()
            .and_then(|digit| digit.to_digit(10))
            .and_then(|digit| arguments.get((digit as usize).checked_sub(1)?));
        if let Some(argument) = argument {
            out.push_str(argument);
            rest = &rest[1..];
        } else {
            out.push('%');
            rest = rest.strip_prefix('%').unwrap_or(rest);
        }
    }
    out.push_str(rest);
    out
}

impl Messages {
    /// Takes the texts in the order of [`MESSAGE_NAMES`](iss::message_ids::MESSAGE_NAMES).
    pub fn new(texts: Vec<String>) -> Self {
        Self(Arc::new(texts))
    }

    /// All texts.
    pub fn all(&self) -> &[String] {
        &self.0
    }

    /// Returns a text as it is, or an empty one when there is none of this name.
    pub fn get(&self, name: &str) -> &str {
        let index = message_index(name);
        debug_assert!(index.is_some(), "no message has the name {name}");
        index
            .and_then(|index| self.0.get(index))
            .map_or("", String::as_str)
    }

    /// Returns a text with its arguments.
    pub fn format(&self, name: &str, arguments: &[&str]) -> String {
        format(self.get(name), arguments)
    }

    /// Makes an error of a text.
    pub fn error(&self, name: &str, arguments: &[&str]) -> Error {
        Error::Message(self.format(name, arguments))
    }

    /// Makes an error of a function of Windows that failed.
    pub fn function_failed(&self, function: &str, code: u32, description: &str) -> Error {
        self.error(
            "ErrorFunctionFailedWithMessage",
            &[function, &code.to_string(), description],
        )
    }

    /// Makes an error of an object of Windows that failed.
    pub fn object_failed(&self, function: &str, result: i32, description: &str) -> Error {
        self.error(
            "ErrorFunctionFailedWithMessage",
            &[function, &format!("0x{result:08X}"), description],
        )
    }

    /// Makes an error of something that must not happen.
    pub fn internal_error(&self, what: &str) -> Error {
        self.error("ErrorInternal2", &[what])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        for (text, out) in [
            ("%1 and %2", "a and b"),
            ("100%% of %1", "100% of a"),
            ("%3 %", "%3 %"),
            ("%0%x", "%0%x"),
            ("%2%1", "ba"),
        ] {
            assert_eq!(format(text, &["a", "b"]), out);
        }
    }
}
