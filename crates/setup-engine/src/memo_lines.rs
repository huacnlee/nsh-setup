// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The lines of a text box as a script changes them: as parts of its text, which has a line break only where one was
//! put.

use std::ops::Range;

/// Where the lines of a text are, without their breaks. There is always one, which may be empty.
fn ranges(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    // A text box does not break a line where there is only a carriage return.
    while let Some(length) = text[start..].find('\n') {
        let end = start + length;
        let has_return = text[start..end].ends_with('\r');
        out.push(start..end - usize::from(has_return));
        start = end + 1;
    }
    out.push(start..text.len());
    out
}

fn line(text: &str, index: i64) -> Option<Range<usize>> {
    ranges(text).get(usize::try_from(index).ok()?).cloned()
}

/// How many lines there are. An empty one at the end does not count.
pub fn count(text: &str) -> usize {
    let ranges = ranges(text);
    let has_empty_end = ranges.last().is_some_and(Range::is_empty);
    ranges.len() - usize::from(has_empty_end)
}

/// A line, which is empty where there is none.
pub fn get(text: &str, index: i64) -> &str {
    line(text, index).map_or("", |range| &text[range])
}

/// The text with another line. Returns nothing when nothing changes.
pub fn insert(text: &str, index: i64, new: &str) -> Option<String> {
    let mut text = text.to_owned();
    if let Some(range) = line(&text, index) {
        text.insert_str(range.start, &format!("{new}\r\n"));
        return Some(text);
    }
    let before = line(&text, index.checked_sub(1)?).filter(|range| !range.is_empty())?;
    text.insert_str(before.end, &format!("\r\n{new}"));
    Some(text)
}

/// The text with a line changed. Returns nothing when there is no such line.
pub fn put(text: &str, index: i64, new: &str) -> Option<String> {
    let mut text = text.to_owned();
    text.replace_range(line(&text, index)?, new);
    Some(text)
}

/// The text without a line. Returns nothing when there is no such line.
pub fn delete(text: &str, index: i64) -> Option<String> {
    let range = line(text, index)?;
    let end = line(text, index + 1).map_or(range.end, |next| next.start);
    let mut text = text.to_owned();
    text.replace_range(range.start..end, "");
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_added_with_a_break_behind_them() {
        let text = insert("", 0, "one").unwrap();
        assert_eq!(text, "one\r\n");
        assert_eq!(count(&text), 1);
        let text = insert(&text, 1, "two").unwrap();
        assert_eq!(text, "one\r\ntwo\r\n");
        assert_eq!(insert("one", 1, "two").unwrap(), "one\r\ntwo");
        assert_eq!(insert("one", 5, "two"), None);
    }

    #[test]
    fn lines_are_changed_and_removed() {
        assert_eq!(put("a\r\nb", 0, "x").unwrap(), "x\r\nb");
        assert_eq!(delete("a\r\nb\r\n", 0).unwrap(), "b\r\n");
        assert_eq!(delete("a\r\nb", 1).unwrap(), "a\r\n");
        assert_eq!(delete("a", 3), None);
        assert_eq!(get("a\nb", 1), "b");
        assert_eq!(get("a", 9), "");
    }
}
