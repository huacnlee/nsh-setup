//! The file with what the original reports, which has a line for each case.
//!
//! The cases with the same name before the `#` come together after a line `== name`. A line has a checksum of the report
//! and how the case ended. When several of them are the same, the line starts with their number and `*`.

use std::collections::HashMap;

use crate::report::{reports, shorten, shorten_command};

/// The outcome of a case that ended the original's process.
pub const CRASHED: &str = "crashed";

/// The name of a case without its number, and the number.
fn split(name: &str) -> (&str, usize) {
    name.rsplit_once('#')
        .and_then(|(name, number)| Some((name, number.parse().ok()?)))
        .unwrap_or((name, 0))
}

/// Makes the file from the output of this program, which can have the cases in any order.
pub fn record(text: &str) -> String {
    let mut cases: Vec<_> = reports(text)
        .map(|(name, report)| (split(name), shorten(report)))
        .collect();
    cases.sort();
    let mut out = String::new();
    let mut last = "";
    let mut rest = &cases[..];
    while let Some(((name, _), report)) = rest.first() {
        if *name != last {
            out.push_str(&format!("== {name}\n"));
            last = name;
        }
        let count = rest
            .iter()
            .take_while(|((other, _), line)| other == name && line == report)
            .count();
        if count > 1 {
            out.push_str(&format!("{count}*"));
        }
        out.push_str(report);
        out.push('\n');
        rest = &rest[count..];
    }
    out
}

/// Shortens the results of command lines, which are in the order of the list.
pub fn record_lines(text: &str) -> String {
    reports(text)
        .map(|(_, report)| shorten_command(report) + "\n")
        .collect()
}

/// Reads the file: the short report of each case by its name.
pub fn read(text: &str) -> HashMap<String, String> {
    let mut cases = HashMap::new();
    let (mut name, mut number) = ("", 0);
    for line in text.lines() {
        if let Some(next) = line.strip_prefix("== ") {
            (name, number) = (next, 0);
            continue;
        }
        let (count, report) = line
            .split_once('*')
            .and_then(|(count, report)| Some((count.parse().ok()?, report)))
            .unwrap_or((1, line));
        for _ in 0..count {
            number += 1;
            cases.insert(format!("{name}#{number}"), report.to_owned());
        }
        if number == 1 {
            // A case without variants has no number.
            cases.insert(name.to_owned(), report.to_owned());
        }
    }
    cases
}
