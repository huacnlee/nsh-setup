// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! How scripts are split into words, lists and constants.

/// Whether Delphi's `Trim` and the script scanner treat a character as white space.
#[must_use]
pub fn is_space(c: char) -> bool {
    c <= ' '
}

/// Trims as Delphi's `Trim` does, which removes control characters but not other Unicode white space.
#[must_use]
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Takes the first item that is not empty from the front of a list, trimmed. An empty result means that none is left.
pub fn extract_str<'a>(list: &mut &'a str, separator: char) -> &'a str {
    loop {
        let (item, rest) = list.split_once(separator).unwrap_or((list, ""));
        *list = trim(rest);
        let item = trim(item);
        if !item.is_empty() || list.is_empty() {
            return item;
        }
    }
}

/// Removes the quotes around a text. Unlike a single unquoting, it removes all of them.
#[must_use]
pub fn remove_quotes(text: &str) -> &str {
    text.trim_matches('"')
}

/// Whether a name of a component, task, language and so on is valid.
#[must_use]
pub fn is_valid_ident(name: &str, allow_backslash: bool, allow_operators: bool) -> bool {
    if !allow_operators
        && ["not", "and", "or"]
            .iter()
            .any(|op| name.eq_ignore_ascii_case(op))
    {
        return false;
    }
    let last = name.len().wrapping_sub(1);
    !name.is_empty()
        && name.bytes().enumerate().all(|(i, c)| {
            c.is_ascii_alphabetic()
                || c == b'_'
                || (i > 0 && c.is_ascii_digit())
                || (allow_backslash && i > 0 && i < last && c == b'\\')
        })
}

/// Returns the position after the constant that starts at `start`, or `None` when its closing brace is missing.
///
/// `{{`, an escaped brace, counts as a constant of two characters.
#[must_use]
pub fn skip_past_const(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start + 1;
    if *bytes.get(at)? == b'{' {
        return Some(at + 1);
    }
    let mut level = 1;
    let mut last_open = None;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            // The second brace of `{{` in an embedded constant undoes the first.
            b'{' if last_open == Some(at - 1) => level -= 1,
            b'{' => {
                level += 1;
                last_open = Some(at);
            }
            b'}' => {
                level -= 1;
                if level == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// Finds an ASCII character outside of constants.
#[must_use]
pub fn const_pos(needle: char, text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if char::from(byte) == needle {
            return Some(at);
        }
        at = if byte == b'{' {
            skip_past_const(text, at)?
        } else {
            at + 1
        };
    }
    None
}

/// Splits at the first occurrence of an ASCII character outside of constants.
#[must_use]
pub fn const_split_once(text: &str, separator: char) -> Option<(&str, &str)> {
    const_pos(separator, text).map(|at| (&text[..at], &text[at + separator.len_utf8()..]))
}

/// Decodes `%xx` in a text, except inside of constants. Returns `None` when a code or a constant is malformed.
#[must_use]
pub fn decode_const_percent(text: &str) -> Option<String> {
    decode(text, true)
}

/// Decodes every `%xx` in a text. Returns `None` when a code is malformed.
#[must_use]
pub fn decode_percent(text: &str) -> Option<String> {
    decode(text, false)
}

fn decode(text: &str, skip_constants: bool) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'{' if skip_constants => at = skip_past_const(text, at)?,
            b'%' => {
                out.push_str(&text[from..at]);
                let code = text
                    .get(at + 1..at + 3)
                    .filter(|c| c.bytes().all(|b| b.is_ascii_hexdigit()))?;
                out.push(char::from(u8::from_str_radix(code, 16).ok()?));
                at += 3;
                from = at;
            }
            _ => at += 1,
        }
    }
    out.push_str(&text[from..]);
    Some(out)
}

/// Doubles every `{`, so that a text is not read as having constants.
#[must_use]
pub fn escape_braces(text: &str) -> String {
    text.replace('{', "{{")
}

/// Undoes [`escape_braces`]. The text must not have constants.
#[must_use]
pub fn unescape_braces(text: &str) -> String {
    text.replace("{{", "{")
}

/// Joins texts into a comma-separated list, with quotes where they are needed.
#[must_use]
pub fn join_comma_text<S: AsRef<str>>(items: &[S]) -> String {
    if let [only] = items
        && only.as_ref().is_empty()
    {
        return "\"\"".to_owned();
    }
    let quoted = items.iter().map(|item| {
        let item = item.as_ref();
        if item.contains(|c: char| is_space(c) || c == ',' || c == '"') {
            format!("\"{}\"", item.replace('"', "\"\""))
        } else {
            item.to_owned()
        }
    });
    quoted.collect::<Vec<_>>().join(",")
}

/// Splits a list whose items are separated by commas or white space, and may be quoted.
#[must_use]
pub fn split_comma_text(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = text.trim_start_matches(is_space);
    while !rest.is_empty() {
        let mut item = String::new();
        if let Some(mut quoted) = rest.strip_prefix('"') {
            loop {
                let Some((part, after)) = quoted.split_once('"') else {
                    item.push_str(quoted);
                    rest = "";
                    break;
                };
                item.push_str(part);
                rest = after;
                let Some(after) = after.strip_prefix('"') else {
                    break;
                };
                item.push('"');
                quoted = after;
            }
        } else {
            let end = rest.find(|c| is_space(c) || c == ',').unwrap_or(rest.len());
            item.push_str(&rest[..end]);
            rest = &rest[end..];
        }
        items.push(item);
        rest = rest.trim_start_matches(is_space);
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start_matches(is_space);
            if rest.is_empty() {
                // A trailing comma has an empty item after it.
                items.push(String::new());
            }
        }
    }
    items
}

/// Whether a path matches one of the wildcards of `Excludes`, which are in lower case.
#[must_use]
pub fn is_excluded(path: &str, excludes: &[String]) -> bool {
    let path = path.to_lowercase();
    let parts: Vec<&str> = path.split('\\').collect();
    excludes.iter().any(|exclude| {
        // A leading backslash has it match at the front rather than at the end.
        let (exclude, at_front) = match exclude.strip_prefix('\\') {
            Some(exclude) => (exclude, true),
            None => (exclude.as_str(), false),
        };
        let count = exclude.matches('\\').count() + 1;
        if count > parts.len() {
            return false;
        }
        let parts = if at_front {
            &parts[..count]
        } else {
            &parts[parts.len() - count..]
        };
        wildcard_match(&parts.join("\\"), exclude)
    })
}

/// Matches a text against a pattern in which `?` is one character and `*` any number of them.
///
/// A dot always matches a dot, so `*.*` does not match `file`. The match is case-sensitive.
#[must_use]
pub fn wildcard_match(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    let (mut t, mut p) = (0, 0);
    let mut star = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(&c) if c == '?' || c == text[t] => {
                t += 1;
                p += 1;
            }
            _ => {
                let Some((star_p, star_t)) = star else {
                    return false;
                };
                star = Some((star_p, star_t + 1));
                p = star_p + 1;
                t = star_t + 1;
            }
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// Ends a sentence that has no end.
pub fn add_period(text: &str) -> String {
    let ends = |last: char| {
        matches!(last,
            '\0'..='\u{1f}' | '!' | '.' | '?' | '\u{589}' | '\u{61f}' | '\u{6d4}'
            | '\u{964}'..='\u{965}'
            // Thai and Lao sentences do not end with a full stop.
            | '\u{e00}'..='\u{eff}'
            | '\u{104a}'..='\u{104b}' | '\u{1362}' | '\u{1367}' | '\u{17d4}'..='\u{17d5}'
            | '\u{17da}' | '\u{3002}' | '\u{ff01}' | '\u{ff0e}' | '\u{ff1f}')
    };
    match text.chars().last() {
        Some(last) if !ends(last) => format!("{text}."),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_items() {
        let mut list = " a  b c ";
        assert_eq!(extract_str(&mut list, ' '), "a");
        assert_eq!(extract_str(&mut list, ' '), "b");
        assert_eq!(extract_str(&mut list, ' '), "c");
        assert_eq!(extract_str(&mut list, ' '), "");
    }

    #[test]
    fn skips_constants() {
        assert_eq!(skip_past_const("{app}x", 0), Some(5));
        assert_eq!(skip_past_const("{{x", 0), Some(2));
        assert_eq!(skip_past_const("{code:F|{app}}x", 0), Some(14));
        assert_eq!(skip_past_const("{code:F|{{}x", 0), Some(11));
        assert_eq!(skip_past_const("{app", 0), None);
        assert_eq!(skip_past_const("{", 0), None);
        assert_eq!(const_pos('|', "{a|b}|c"), Some(5));
        assert_eq!(const_pos('|', "{a|b"), None);
    }

    #[test]
    fn decodes_percent() {
        assert_eq!(
            decode_const_percent("a%2cb{x%zz}").as_deref(),
            Some("a,b{x%zz}")
        );
        assert_eq!(decode_const_percent("a%2"), None);
        assert_eq!(decode_const_percent("%+1"), None);
        assert_eq!(decode_percent("{%41}").as_deref(), Some("{A}"));
        assert_eq!(decode_percent("%é"), None);
    }

    #[test]
    fn identifiers() {
        assert!(is_valid_ident("a\\b", true, false));
        assert!(is_valid_ident("not", false, true));
        for bad in ["", "1a", "a b", "\\a", "a\\", "not", "OR"] {
            assert!(!is_valid_ident(bad, true, false), "{bad:?}");
        }
    }

    #[test]
    fn comma_text() {
        let items = ["a", "b c", "d\"e", ""];
        assert_eq!(join_comma_text(&items), "a,\"b c\",\"d\"\"e\",");
        assert_eq!(
            split_comma_text("a, \"b c\" \"d\"\"e\","),
            ["a", "b c", "d\"e", ""]
        );
        assert_eq!(join_comma_text(&[""]), "\"\"");
        assert_eq!(split_comma_text("\"\""), [""]);
        assert!(split_comma_text("").is_empty());
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("file.txt", "*.txt"));
        assert!(wildcard_match("aXbXc", "a*b*c"));
        assert!(wildcard_match("", "*"));
        assert!(!wildcard_match("file", "*.*"));
        assert!(!wildcard_match("file", "?????"));
        assert!(!wildcard_match("file", "FILE"));
    }
}
