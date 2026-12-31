// Portions ported from Inno Setup (Compiler.BuiltinPreproc.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The compiler's minimal built-in preprocessor, which only supports `#include "file"`.

use crate::{
    Error, ErrorKind, Line, OptionSet, Options, Output,
    consts::*,
    engine::decode_script,
    host::{Host, Message},
    path,
    strutil::{cut_nul, same_path, split_lines, trim_left},
};

struct Builtin<'a> {
    host: &'a mut dyn Host,
    source_path: String,
    compiler_path: String,
    /// No directive is allowed in a messages file (.isl).
    messages_file: bool,
    stack: Vec<String>,
    out: Output,
}

type Result<T> = std::result::Result<T, Error>;

fn error(file: &str, line: u32, message: String) -> Error {
    Error {
        kind: ErrorKind::Preprocess,
        message,
        file: file.to_owned(),
        line,
        column: 0,
    }
}

fn aborted(file: &str, line: u32) -> Error {
    let message = "Preprocessing was aborted".into();
    Error {
        kind: ErrorKind::Aborted,
        message,
        file: file.to_owned(),
        line,
        column: 0,
    }
}

impl Builtin<'_> {
    fn lines(&mut self, name: &str, lines: &[String]) -> Result<()> {
        self.stack.push(name.to_owned());
        let file = self
            .out
            .files
            .iter()
            .position(|f| f == name)
            .unwrap_or_else(|| {
                self.out.files.push(name.to_owned());
                self.out.files.len() - 1
            });
        for (line, text) in (1..).zip(lines) {
            let text = cut_nul(text);
            match trim_left(text).strip_prefix('#') {
                Some(_) if self.messages_file => {
                    return Err(error(name, line, DIRECTIVES_NOT_ALLOWED.into()));
                }
                Some(d) => self.directive(name, line, d)?,
                None => self.out.lines.push(Line {
                    text: text.to_owned(),
                    file,
                    line,
                }),
            }
        }
        self.stack.pop();
        Ok(())
    }

    fn directive(&mut self, file: &str, line: u32, d: &str) -> Result<()> {
        let invalid = || error(file, line, INVALID_DIRECTIVE.into());
        let rest = d
            .strip_prefix("include")
            .filter(|r| r.starts_with(|c| c <= ' '));
        let quoted = trim_left(rest.ok_or_else(invalid)?);
        if quoted.encode_utf16().count() < 3 || !quoted.starts_with('"') || !quoted.ends_with('"') {
            return Err(invalid());
        }
        let name = quoted.trim_matches('"');
        let dir = if file.is_empty() {
            &self.source_path
        } else {
            path::extract_path(file)
        };
        let name = self
            .prepend_dir(name, dir)
            .map_err(|m| error(file, line, m))?;
        let text = msg!(INCLUDING_FILE, name);
        let message = Message {
            text,
            warning: false,
            file: file.to_owned(),
            line,
        };
        if !self.host.message(&message) {
            return Err(aborted(file, line));
        }
        let full = self.host.expand_path(&name);
        if self.stack.iter().any(|f| same_path(f, &full)) {
            return Err(error(file, line, msg!(RECURSIVE_INCLUDE, full)));
        }
        if !self.host.reading_file(&full) {
            return Err(aborted(file, line));
        }
        if !self.out.included_files.iter().any(|f| same_path(f, &full)) {
            self.out.included_files.push(full.clone());
        }
        let failed = |m: String| error(file, line, msg!(ERROR_OPENING_INCLUDE_FILE, full, m));
        let data = self
            .host
            .read(&full)
            .map_err(|e| failed(crate::system_message(&e)))?;
        let lines = split_lines(&decode_script(&data, self.host));
        if let Some(i) = lines.iter().position(|l| l.contains('\0')) {
            return Err(failed(msg!(ILLEGAL_NULL_CHAR, i + 1)));
        }
        self.lines(&full, &lines)
    }

    fn prepend_dir(&self, name: &str, dir: &str) -> std::result::Result<String, String> {
        path::prepend_dir_name(self.host, &self.compiler_path, name, dir)
    }
}

/// Processes the lines of a script. A non-empty `options.file_name` means a messages file.
pub(crate) fn run(lines: &[String], options: &Options, host: &mut dyn Host) -> Result<Output> {
    let dir = |p: &str| path::add_backslash(&host.expand_path(p));
    let (source_path, compiler_path) = (dir(&options.source_path), dir(&options.compiler_path));
    let mut b = Builtin {
        host,
        source_path,
        compiler_path,
        messages_file: !options.file_name.is_empty(),
        stack: Vec::new(),
        out: Output {
            lines: Vec::new(),
            files: Vec::new(),
            included_files: Vec::new(),
            temp_files: Vec::new(),
            pass_to_compiler: true,
            options: OptionSet::default(),
            parser_options: OptionSet::default(),
        },
    };
    b.lines(&options.file_name, lines)?;
    Ok(b.out)
}
