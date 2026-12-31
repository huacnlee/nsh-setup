//! Compiles a corpus of small scripts with our compiler or the original's, and compares what they report.
//!
//! See `README.md` beside this package for how to run it.

mod case;
pub mod expected;
mod library;
mod report;

use std::{fs, io, path::Path};

pub use case::{Case, cases};
pub use library::run;
pub use report::{Outcome, Report, shorten, shorten_command};

/// The definitions that come with the preprocessor.
const BUILTINS: &str = include_str!("../../../crates/ispp/src/ISPPBuiltins.iss");

/// Writes the files that a compile without output needs into a directory. Every message has the same text, so that
/// none of the original's texts have to be here.
///
/// # Errors
///
/// Fails when a file cannot be written.
pub fn write_compiler_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut messages =
        "[LangOptions]\nLanguageName=English\nLanguageID=$0409\nLanguageCodePage=0\n[Messages]\n"
            .to_owned();
    for name in iss::message_ids::MESSAGE_NAMES {
        messages.push_str(&format!("{name}=text\n"));
    }
    messages.push_str("[CustomMessages]\nNameAndVersion=%1 version %2\nLaunchProgram=Launch %1\n");
    fs::write(dir.join("Default.isl"), messages)?;
    fs::write(dir.join("ISPPBuiltins.iss"), BUILTINS)
}
