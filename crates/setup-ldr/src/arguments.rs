// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The command line.

#![cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows runs the program")
)]

/// The parameters that matter before Setup runs. Setup itself gets the whole command line.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Arguments {
    pub(crate) help: bool,
    pub(crate) no_startup_prompt: bool,
    pub(crate) suppress_message_boxes: bool,
    pub(crate) language: String,
    pub(crate) password: String,
}

impl Arguments {
    /// Reads what follows the program's name on the command line.
    pub(crate) fn parse(tail: &str) -> Self {
        let mut arguments = Self::default();
        let mut silent = false;
        for parameter in split(tail) {
            let (name, value) = match parameter.split_once('=') {
                Some((name, value)) if parameter.starts_with('/') => (format!("{name}="), value),
                _ => (parameter.clone(), ""),
            };
            match name.to_ascii_lowercase().as_str() {
                "/sp-" | "/spawnsm=" => arguments.no_startup_prompt = true,
                "/lang=" => value.clone_into(&mut arguments.language),
                "/password=" => value.clone_into(&mut arguments.password),
                "/help" | "/?" => arguments.help = true,
                "/silent" | "/verysilent" => silent = true,
                "/suppressmsgboxes" => arguments.suppress_message_boxes = true,
                _ => {}
            }
        }
        arguments.suppress_message_boxes &= silent;
        arguments
    }
}

fn is_space(unit: u16) -> bool {
    (1..=0x20).contains(&unit)
}

/// Returns what follows the program's name on a command line.
pub(crate) fn tail(command_line: &[u16]) -> &[u16] {
    let quote = u16::from(b'"');
    let mut quoted = false;
    let name_end = command_line
        .iter()
        .position(|&unit| {
            quoted ^= unit == quote;
            !quoted && is_space(unit)
        })
        .unwrap_or(command_line.len());
    let rest = &command_line[name_end..];
    let start = rest
        .iter()
        .position(|&unit| !is_space(unit))
        .unwrap_or(rest.len());
    &rest[start..]
}

/// Splits a command line as Setup does: quotes only keep spaces together, and a backslash has no meaning.
fn split(tail: &str) -> Vec<String> {
    let mut parameters = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    for c in tail.chars() {
        if c == '"' {
            quoted = !quoted;
            current.get_or_insert_default();
        } else if !quoted && c <= ' ' {
            parameters.extend(current.take());
        } else {
            current.get_or_insert_default().push(c);
        }
    }
    parameters.extend(current);
    parameters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_tail() {
        let of = |line: &str| {
            let line: Vec<u16> = line.encode_utf16().collect();
            String::from_utf16(tail(&line)).unwrap()
        };
        assert_eq!(
            of(r#""C:\a b\s.exe"  /DIR="x y" /SILENT"#),
            r#"/DIR="x y" /SILENT"#
        );
        assert_eq!(of(r"C:\s.exe /a"), "/a");
        assert_eq!(of(r#""C:\s.exe""#), "");
    }

    #[test]
    fn splits_parameters() {
        assert_eq!(split(r#"/DIR="C:\a b\" "" x"#), [r"/DIR=C:\a b\", "", "x"]);
    }

    #[test]
    fn suppresses_message_boxes_only_when_silent() {
        assert!(!Arguments::parse("/SUPPRESSMSGBOXES").suppress_message_boxes);
        assert!(Arguments::parse("/suppressmsgboxes /VerySilent").suppress_message_boxes);
    }

    #[test]
    fn reads_values() {
        let arguments = Arguments::parse(r#"/lang=de /Password="a =b" /SP- /?"#);
        assert_eq!(arguments.language, "de");
        assert_eq!(arguments.password, "a =b");
        assert!(arguments.no_startup_prompt && arguments.help);
    }
}
