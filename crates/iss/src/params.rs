// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Entries written as parameters: `Name: "value"; Flags: a b`.

use crate::{
    format::format,
    messages,
    text::{is_space, trim},
};

/// A parameter that a section accepts.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    /// The name, which is matched without regard to case.
    pub name: &'static str,
    /// An entry without this parameter is an error.
    pub required: bool,
    /// An empty value is an error.
    pub no_empty: bool,
    /// A value with a quote in it is an error.
    pub no_quotes: bool,
}

impl Param {
    /// A parameter that is optional and takes any value.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            required: false,
            no_empty: false,
            no_quotes: false,
        }
    }

    /// Makes the parameter required.
    #[must_use]
    pub const fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Rejects an empty value.
    #[must_use]
    pub const fn no_empty(mut self) -> Self {
        self.no_empty = true;
        self
    }

    /// Rejects a value with quotes.
    #[must_use]
    pub const fn no_quotes(mut self) -> Self {
        self.no_quotes = true;
        self
    }
}

/// The parameters of one entry.
#[derive(Clone, Debug)]
pub struct Values {
    params: &'static [Param],
    values: Vec<Option<String>>,
}

impl Values {
    /// Reads the parameters of an entry.
    ///
    /// # Errors
    ///
    /// Returns the compiler's message for an unknown, repeated, missing or malformed parameter.
    pub fn parse(line: &str, params: &'static [Param]) -> Result<Self, String> {
        let mut values: Vec<Option<String>> = vec![None; params.len()];
        let mut rest = line;
        loop {
            rest = rest.trim_start_matches(is_space);
            if rest.is_empty() {
                break;
            }
            let end = rest.find(':').unwrap_or(rest.len());
            let name = rest[..end].trim_end_matches(is_space);
            let index = params
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| format(messages::PARAM_UNKNOWN_PARAM, &[&name]))?;
            let param = &params[index];
            if values[index].is_some() {
                return Err(format(messages::PARAM_DUPLICATED, &[&param.name]));
            }
            rest = rest[end..]
                .strip_prefix(':')
                .ok_or_else(|| format(messages::PARAM_HAS_NO_VALUE, &[&name]))?
                .trim_start_matches(is_space);
            let value;
            (value, rest) = read_value(rest, name)?;
            if param.no_empty && value.is_empty() {
                return Err(format(messages::PARAM_EMPTY2, &[&param.name]));
            }
            if param.no_quotes && value.contains('"') {
                return Err(format(messages::PARAM_NO_QUOTES2, &[&param.name]));
            }
            values[index] = Some(value);
        }
        for (param, value) in params.iter().zip(&values) {
            if param.required && value.is_none() {
                return Err(format(messages::PARAM_NOT_SPECIFIED, &[&param.name]));
            }
        }
        Ok(Self { params, values })
    }

    /// Returns the value of a parameter, or `None` when the entry does not have it.
    ///
    /// # Panics
    ///
    /// Panics when the section does not accept a parameter of this name.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&str> {
        let index = self.params.iter().position(|p| p.name == name);
        self.values[index.unwrap_or_else(|| panic!("undeclared parameter {name}"))].as_deref()
    }

    /// Returns the value of a parameter, or an empty text when the entry does not have it.
    ///
    /// # Panics
    ///
    /// Panics when the section does not accept a parameter of this name.
    #[must_use]
    pub fn get(&self, name: &str) -> &str {
        self.find(name).unwrap_or_default()
    }
}

fn read_value<'a>(text: &'a str, name: &str) -> Result<(String, &'a str), String> {
    let quote_error = || format(messages::PARAM_QUOTE_ERROR, &[&name]);
    let Some(mut rest) = text.strip_prefix('"') else {
        let (value, rest) = text.split_once(';').unwrap_or((text, ""));
        if value.contains('"') {
            return Err(quote_error());
        }
        return Ok((trim(value).to_owned(), rest));
    };
    let mut value = String::new();
    loop {
        let (part, after) = rest
            .split_once('"')
            .ok_or_else(|| format(messages::PARAM_MISSING_CLOSING_QUOTE, &[&name]))?;
        value.push_str(part);
        rest = after;
        let Some(after) = after.strip_prefix('"') else {
            break;
        };
        value.push('"');
        rest = after;
    }
    rest = rest.trim_start_matches(is_space);
    if !rest.is_empty() {
        rest = rest.strip_prefix(';').ok_or_else(quote_error)?;
    }
    Ok((value, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARAMS: &[Param] = &[
        Param::new("Name").required().no_empty().no_quotes(),
        Param::new("Flags"),
        Param::new("Data"),
    ];

    #[test]
    fn reads_values() {
        let values = Values::parse(r#" name: a b ;Data: "x;""y""" ; "#, PARAMS).unwrap();
        assert_eq!(values.get("Name"), "a b");
        assert_eq!(values.find("Data"), Some("x;\"y\""));
        assert_eq!(values.find("Flags"), None);
        assert_eq!(values.get("Flags"), "");
    }

    #[test]
    fn rejects_malformed_entries() {
        for (line, message, arg) in [
            ("Nme: a", messages::PARAM_UNKNOWN_PARAM, "Nme"),
            ("Name: a; name: b", messages::PARAM_DUPLICATED, "Name"),
            ("Name", messages::PARAM_HAS_NO_VALUE, "Name"),
            ("Name: a\"b", messages::PARAM_QUOTE_ERROR, "Name"),
            ("Name: \"a\" b", messages::PARAM_QUOTE_ERROR, "Name"),
            ("Name: \"a", messages::PARAM_MISSING_CLOSING_QUOTE, "Name"),
            ("Name: \"\"", messages::PARAM_EMPTY2, "Name"),
            ("Name: \"a\"\"b\"", messages::PARAM_NO_QUOTES2, "Name"),
            ("Flags: a", messages::PARAM_NOT_SPECIFIED, "Name"),
        ] {
            assert_eq!(
                Values::parse(line, PARAMS).unwrap_err(),
                format(message, &[&arg]),
                "{line}"
            );
        }
    }
}
