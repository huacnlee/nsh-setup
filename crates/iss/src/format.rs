// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Delphi's `Format`, for the message texts that use its placeholders.

use std::fmt::Display;

/// Fills in the placeholders of a message.
///
/// Supports `%s`, `%d`, `%u` and `%%`, with an argument index (`%1:s`), a width, a left-justify flag and, for `%s`, a
/// precision that limits the length. A placeholder without an argument is left as it is.
#[must_use]
pub fn format(text: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut next = 0;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let spec = &rest[at + 1..];
        if let Some(after) = spec.strip_prefix('%') {
            out.push('%');
            rest = after;
            continue;
        }
        let Some((placeholder, after)) = Placeholder::parse(spec) else {
            out.push('%');
            rest = spec;
            continue;
        };
        let index = placeholder.index.unwrap_or(next);
        match args.get(index) {
            Some(arg) => {
                next = index + 1;
                let mut value = arg.to_string();
                if let Some(precision) = placeholder.precision {
                    value = value.chars().take(precision).collect();
                }
                let pad = placeholder.width.saturating_sub(value.chars().count());
                let pad = " ".repeat(pad);
                if placeholder.left {
                    out.push_str(&value);
                    out.push_str(&pad);
                } else {
                    out.push_str(&pad);
                    out.push_str(&value);
                }
            }
            None => out.push_str(&rest[at..rest.len() - after.len()]),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

struct Placeholder {
    index: Option<usize>,
    left: bool,
    width: usize,
    precision: Option<usize>,
}

impl Placeholder {
    fn parse(spec: &str) -> Option<(Self, &str)> {
        let (number, mut rest) = digits(spec);
        let mut index = None;
        let mut width = number;
        if let (Some(number), Some(after)) = (number, rest.strip_prefix(':')) {
            index = Some(number);
            width = None;
            rest = after;
        }
        let mut left = false;
        if width.is_none() {
            if let Some(after) = rest.strip_prefix('-') {
                left = true;
                rest = after;
            }
            (width, rest) = digits(rest);
        }
        let mut precision = None;
        if let Some(after) = rest.strip_prefix('.') {
            (precision, rest) = digits(after);
        }
        let rest = rest.strip_prefix(['s', 'd', 'u', 'S', 'D', 'U'])?;
        Some((
            Self {
                index,
                left,
                width: width.unwrap_or(0),
                precision,
            },
            rest,
        ))
    }
}

fn digits(text: &str) -> (Option<usize>, &str) {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (text[..end].parse().ok(), &text[end..])
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn fills_in_placeholders() {
        assert_eq!(format("a %s b %d", &[&"x", &3]), "a x b 3");
        assert_eq!(format("%1:s %0:s", &[&"a", &"b"]), "b a");
        assert_eq!(format("%0:s %s", &[&"a", &"b"]), "a b");
        assert_eq!(
            format("100%% %-4s|%4s|%.2s", &[&"a", &"b", &"cde"]),
            "100% a   |   b|cd"
        );
    }

    #[test]
    fn keeps_what_it_cannot_fill_in() {
        assert_eq!(format("%s and %s, 5%", &[&"a"]), "a and %s, 5%");
        assert_eq!(format("%n %1", &[&"a"]), "%n %1");
    }
}
