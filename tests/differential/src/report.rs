//! What a compiler reports, in a form that does not depend on where it ran.

use std::fmt::Write;

/// How a compile ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// It succeeded, with the path of the installer, which is empty without output.
    Success(String),
    /// It failed.
    Error {
        /// The message.
        message: String,
        /// The file, which is empty for the main script.
        file: String,
        /// The line, or 0.
        line: u32,
    },
    /// It was stopped, or stopped itself without a message.
    Aborted,
    /// The function returned this in place of compiling.
    Refused(i32),
}

/// All that a compile reported.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    /// The name of the case.
    pub name: String,
    /// The lines of the log, and whether each is a warning.
    pub log: Vec<(String, bool)>,
    /// What the preprocessor made.
    pub preprocessed: String,
    /// The files that the script includes.
    pub included: Vec<String>,
    /// How it ended.
    pub outcome: Outcome,
}

/// Writes a text on one line.
fn escape(text: &str) -> String {
    text.replace("\r\n", "\\n")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

impl Report {
    /// Replaces the directories by names for them, and takes all slashes for backslashes.
    #[must_use]
    pub fn normalize(mut self, compiler_dir: &str, dir: &str) -> Self {
        let names = [(compiler_dir, "<compiler>"), (dir, "<dir>")]
            .map(|(dir, name)| (dir.replace('/', "\\"), name));
        let fix = |text: &mut String| {
            // The original shows some paths with the prefix that turns off the limit of their length. Ours never does.
            *text = text
                .replace('/', "\\")
                .replace(r"\\?\", "")
                // Wine has its own texts for errors.
                .replace(
                    "The system cannot find the file specified.",
                    "File not found.",
                )
                .replace("Access is denied.", "Access denied.");
            for (dir, name) in &names {
                *text = text.replace(dir.trim_end_matches('\\'), name);
            }
        };
        self.log.iter_mut().for_each(|(line, _)| fix(line));
        self.included.iter_mut().for_each(fix);
        fix(&mut self.preprocessed);
        match &mut self.outcome {
            Outcome::Success(file) => fix(file),
            Outcome::Error { message, file, .. } => {
                fix(message);
                fix(file);
            }
            Outcome::Aborted | Outcome::Refused(_) => {}
        }
        self
    }

    fn ending(&self) -> String {
        match &self.outcome {
            Outcome::Success(file) if file.is_empty() => "ok".to_owned(),
            Outcome::Success(file) => format!("ok {file}"),
            Outcome::Error {
                message,
                file,
                line,
            } => {
                let file = if file.is_empty() {
                    String::new()
                } else {
                    format!(" in {file}")
                };
                format!("error {line}{file}: {}", escape(message))
            }
            Outcome::Aborted => "aborted".to_owned(),
            Outcome::Refused(code) => format!("refused {code}"),
        }
    }

    /// All of the report without the name, to find out where two of them differ.
    pub fn full(&self) -> String {
        let mut out = String::new();
        for (line, warning) in &self.log {
            let _ = writeln!(out, "{} {}", if *warning { '!' } else { '>' }, escape(line));
        }
        for file in &self.included {
            let _ = writeln!(out, "+ {file}");
        }
        for line in self.preprocessed.lines() {
            let _ = writeln!(out, "| {line}");
        }
        let _ = writeln!(out, "{}", self.ending());
        out
    }
}

/// The FNV-1a hash.
fn checksum(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// The longest part of an ending that is kept. The checksum covers the rest.
const MAX_ENDING: usize = 160;

/// Shortens a report, without its name, to a checksum and how it ended.
pub fn shorten(report: &str) -> String {
    let ending = report.lines().last().unwrap_or_default();
    let ending: String = ending.chars().take(MAX_ENDING).collect();
    format!("{:08x} {ending}", checksum(report.trim_end()))
}

/// Shortens the result of a command line, which starts with the exit code, to a checksum and that line.
pub fn shorten_command(result: &str) -> String {
    let exit = result.lines().next().unwrap_or_default();
    format!("{:08x} {exit}", checksum(result.trim_end()))
}

/// Splits the output of this program into the names and the reports of the cases.
pub(crate) fn reports(text: &str) -> impl Iterator<Item = (&str, &str)> {
    // Only a name starts a line with this, as the lines of a report have a mark of their own.
    text.strip_prefix("== ")
        .into_iter()
        .flat_map(|text| text.split("\n== "))
        .filter_map(|part| part.split_once('\n'))
}
