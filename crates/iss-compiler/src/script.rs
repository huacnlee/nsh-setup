// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Reading the sections of the script and of messages files.

use std::rc::Rc;

use ispp::{ErrorKind, Event};
use iss::text::trim;

use crate::{
    compiler::{Compiler, IncludedFile, Progress},
    encoding,
    error::{Failure, Position, Result, abort, message},
    path,
};

/// A line after preprocessing, with the place it came from.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub text: String,
    pub position: Position,
}

/// Which text a section is read from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source<'a> {
    /// The main script.
    Script,
    /// A messages file, whose bytes are in a code page unless they are Unicode. 0 is the code page of the system.
    Messages {
        file: &'a str,
        code_page: u16,
        cached: bool,
    },
}

/// Handles one line of a section.
pub(crate) type LineHandler<'f, 'h> = &'f mut dyn FnMut(&mut Compiler<'h>, &str) -> Result<()>;

/// How the lines of a section are read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Section<'a> {
    pub name: &'a str,
    /// Reports every line as it is read.
    pub verbose: bool,
    /// Skips blank lines and comments.
    pub skip_blank: bool,
}

impl<'a> Section<'a> {
    /// A section of entries or directives.
    pub(crate) fn entries(name: &'a str) -> Self {
        Self {
            name,
            verbose: true,
            skip_blank: true,
        }
    }
}

impl<'h> Compiler<'h> {
    /// Calls `handler` for each line of a section, which may occur several times.
    pub(crate) fn for_each_line(
        &mut self,
        section: Section<'_>,
        source: Source<'_>,
        handler: LineHandler<'_, 'h>,
    ) -> Result<()> {
        let lines = self.lines(source)?;
        let saved = self.position.clone();
        let mut last_section: Option<&str> = None;
        let mut in_section = false;
        for line in lines.iter() {
            self.position.clone_from(&line.position);
            let text = trim(&line.text);
            if (!in_section || section.skip_blank) && (text.is_empty() || text.starts_with(';')) {
                continue;
            }
            if let Some(tag) = text.strip_prefix('[') {
                let tag = match tag.find(']') {
                    Some(end) if end > 0 && end + 1 == tag.len() => &tag[..end],
                    _ => abort!(SECTION_TAG_INVALID),
                };
                if let Some(end) = tag.strip_prefix('/') {
                    if !last_section.is_some_and(|last| last.eq_ignore_ascii_case(end)) {
                        abort!(SECTION_BAD_END_TAG, end);
                    }
                    in_section = false;
                    last_section = None;
                } else {
                    in_section = tag.eq_ignore_ascii_case(section.name);
                    last_section = Some(tag);
                }
                continue;
            }
            if !in_section {
                if last_section.is_none() {
                    abort!(TEXT_NOT_IN_SECTION);
                }
                continue;
            }
            if section.verbose {
                let Position { file, line } = &self.position;
                let status = if file.is_empty() {
                    message!(STATUS_PARSING_SECTION_LINE, section.name, line)
                } else {
                    message!(STATUS_PARSING_SECTION_LINE_FILE, section.name, line, file)
                };
                self.status(&status)?;
            }
            handler(self, &line.text)?;
        }
        self.position = saved;
        Ok(())
    }

    /// Returns the lines of the script or of a messages file.
    pub(crate) fn lines(&mut self, source: Source<'_>) -> Result<Rc<[Line]>> {
        match source {
            Source::Script => match &self.script {
                Some(lines) => Ok(Rc::clone(lines)),
                None => {
                    let lines: Rc<[Line]> = self.preprocess()?.into();
                    self.script = Some(Rc::clone(&lines));
                    Ok(lines)
                }
            },
            Source::Messages {
                file,
                code_page,
                cached,
            } => {
                let file = path::expand(&self.in_source_dir(file)?);
                if cached
                    && let Some((_, lines)) = self
                        .messages_files
                        .iter()
                        .find(|(name, _)| path::same(name, &file))
                {
                    return Ok(Rc::clone(lines));
                }
                let lines: Rc<[Line]> = self.read_messages_file(&file, code_page)?.into();
                if cached {
                    self.messages_files.push((file, Rc::clone(&lines)));
                }
                Ok(lines)
            }
        }
    }

    fn preprocess(&mut self) -> Result<Vec<Line>> {
        self.status(&message!(STATUS_PREPROCESSING))?;
        let mut options = ispp::Options::new(
            &self.settings.original_source_dir,
            &self.settings.compiler_dir,
        );
        for (name, value) in &self.settings.preprocessor_options {
            if !options.set(name, value) {
                return Err("Preprocess function failed with code 1".into());
            }
        }
        let host = &mut *self.host;
        let included_files = &mut self.included_files;
        let mut environment = ispp::StdHost::with_handler(|event| match event {
            Event::Message(message) => host.status(
                &message!(STATUS_PREPROCESSOR_STATUS, message.text),
                message.warning,
            ),
            Event::ReadingFile(file) => {
                let file = file.to_owned();
                if !host.status(&message!(STATUS_READING_IN_FILE, file), false) {
                    return false;
                }
                let modified =
                    std::fs::metadata(path::on_disk(&file)).and_then(|data| data.modified());
                included_files.push(IncludedFile {
                    path: file,
                    modified: modified.ok(),
                });
                true
            }
            _ => {
                // The preprocessor only stops at a message.
                host.progress(Progress::default());
                true
            }
        });
        let result = ispp::preprocess(&self.settings.script, &options, &mut environment);
        let output = match result {
            Ok(output) => output,
            Err(error) if error.kind == ErrorKind::Aborted => return Err(Failure::Aborted),
            Err(error) => {
                self.position = Position {
                    file: error.file,
                    line: error.line,
                };
                let column = if error.column > 0 {
                    format!("Column {}:\r\n", error.column)
                } else {
                    String::new()
                };
                return Err(format!("{column}{}", error.message).into());
            }
        };
        let passed = output.pass_to_compiler;
        let lines = output.lines.iter().map(|line| Line {
            text: line.text.clone(),
            position: Position {
                file: output.file_name(line).to_owned(),
                line: line.line,
            },
        });
        let lines = lines.collect();
        if passed {
            self.preprocessed = Some(output);
            Ok(lines)
        } else {
            output.delete_temp_files(&mut environment);
            Err(Failure::Aborted)
        }
    }

    fn read_messages_file(&mut self, file: &str, code_page: u16) -> Result<Vec<Line>> {
        let read = || -> Result<Vec<String>> {
            let data =
                std::fs::read(path::on_disk(file)).map_err(|error| ispp::system_message(&error))?;
            let text = encoding::decode_script(&data, code_page).ok_or(
                "No mapping for the Unicode character exists in the target multi-byte code page.",
            )?;
            let lines = split_lines(&text);
            if let Some(at) = lines.iter().position(|line| line.contains('\0')) {
                abort!(ILLEGAL_NULL_CHAR, at + 1);
            }
            Ok(lines)
        };
        let lines = match read() {
            Ok(lines) => lines,
            Err(Failure::Message(error)) => abort!(ERROR_OPENING_INCLUDE_FILE, file, error),
            Err(error) => return Err(error),
        };
        let mut result = Vec::with_capacity(lines.len());
        for (line, text) in (1..).zip(lines) {
            let position = Position {
                file: file.to_owned(),
                line,
            };
            // A messages file may come from elsewhere, so it must not be able to run anything.
            if trim(&text).starts_with('#') {
                self.position = position;
                abort!(DIRECTIVES_NOT_ALLOWED);
            }
            result.push(Line { text, position });
        }
        Ok(result)
    }

    /// Reads a text for the installer to show, such as a license, in the code page of a language.
    pub(crate) fn read_text_file(
        &mut self,
        file: &str,
        language: Option<usize>,
    ) -> Result<Vec<u8>> {
        let data = match std::fs::read(path::on_disk(file)) {
            Ok(data) => data,
            Err(error) => abort!(READ_ERROR, file, ispp::system_message(&error)),
        };
        let code_page = language
            .and_then(|index| self.language_codes.get(index))
            .map(|language| language.code_page)
            .filter(|code_page| *code_page != 0);
        let text = encoding::text_file(data, || {
            if let Some(code_page) = code_page {
                self.status(&message!(STATUS_CONVERT_CODE_PAGE, code_page))?;
            }
            Ok::<_, Failure>(code_page)
        })?;
        match text {
            Some(text) => Ok(text),
            None => abort!(READ_ERROR, file, "The text is not valid in its code page"),
        }
    }
}

/// Splits a text at line breaks of any system. A line break at the end does not start another line.
fn split_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}
