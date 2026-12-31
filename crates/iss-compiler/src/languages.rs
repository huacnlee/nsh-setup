// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Languages and their texts: `[Languages]`, `[LangOptions]`, `[Messages]` and `[CustomMessages]`.

use iss::{
    message_ids::{MESSAGE_NAMES, message_index},
    number::{str_to_bool, str_to_int},
    params::{Param, Values},
    text::{extract_str, is_valid_ident, trim},
};
use setup_format::model::{CustomMessage, Language};

use crate::{
    compiler::{Compiler, same_text},
    encoding,
    error::{Result, abort, message},
    path,
    script::{Section, Source},
    setup_section::separate_directive,
};

const DEFAULT_ISL: &str = "compiler:Default.isl";

const PARAMS: &[Param] = &[
    Param::new("Name").required().no_empty(),
    Param::new("MessagesFile").required().no_empty(),
    Param::new("LicenseFile").no_empty(),
    Param::new("InfoBeforeFile").no_empty(),
    Param::new("InfoAfterFile").no_empty(),
];

/// What the compiler reads of a language before the others, to know how to read its files.
#[derive(Clone, Debug)]
pub(crate) struct LanguageCode {
    pub name: String,
    pub code_page: u16,
}

/// The messages that are defined, by their index in [`MESSAGE_NAMES`].
type Messages = Vec<Option<String>>;

/// Which languages a line applies to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Target {
    /// `Default.isl`, whose messages languages fall back to.
    Default,
    All,
    One(usize),
}

impl Compiler<'_> {
    /// Reads the code pages of the languages.
    pub(crate) fn read_language_codes(&mut self) -> Result<()> {
        self.for_each_line(
            Section::entries("Languages"),
            Source::Script,
            &mut |compiler, line| {
                let values = Values::parse(line, PARAMS)?;
                compiler.language_code(language_name(&values)?, values.get("MessagesFile"))
            },
        )?;
        self.idle()?;
        if self.language_codes.is_empty() {
            self.language_code("default", DEFAULT_ISL)?;
            self.idle()?;
        }
        self.status(&message!(STATUS_READING_IN_SCRIPT_MSGS))?;
        self.for_each_line(
            lines("LangOptions"),
            Source::Script,
            &mut |compiler, line| compiler.language_code_option(line, Target::All),
        )?;
        self.idle()
    }

    fn language_code(&mut self, name: &str, files: &str) -> Result<()> {
        let target = Target::One(self.language_codes.len());
        self.language_codes.push(LanguageCode {
            name: name.to_owned(),
            code_page: 0,
        });
        self.for_each_file(files, |compiler, file| {
            // The code page is not known yet. It only matters for text that this pass does not use.
            let source = Source::Messages {
                file,
                code_page: 1252,
                cached: false,
            };
            compiler.for_each_line(lines("LangOptions"), source, &mut |compiler, line| {
                compiler.language_code_option(line, target)
            })?;
            compiler.idle()
        })
    }

    fn language_code_option(&mut self, line: &str, target: Target) -> Result<()> {
        let Some((name, value)) = separate_directive(line)? else {
            return Ok(());
        };
        let names: Vec<&str> = self
            .language_codes
            .iter()
            .map(|language| language.name.as_str())
            .collect();
        let (name, target) = split_target(name, target, &names)?;
        check_option_name(name)?;
        if !same_text(name, "LanguageCodePage") {
            return Ok(());
        }
        let index = one_language(target, names.len(), name)?;
        let code_page = str_to_int(value).and_then(|value| u16::try_from(value).ok());
        match code_page.filter(|page| *page == 0 || encoding::is_supported(*page)) {
            Some(code_page) => self.language_codes[index].code_page = code_page,
            None if code_page.is_some_and(encoding::is_windows_only) => {
                return Err(
                    format!("LanguageCodePage={value} is only supported on Windows").into(),
                );
            }
            None => abort!(ENTRY_INVALID2, "LangOptions", name),
        }
        Ok(())
    }

    /// Reads `Default.isl`, the languages of the script, and the texts that the script has for them.
    pub(crate) fn read_languages(&mut self) -> Result<()> {
        self.status(&message!(STATUS_READING_DEFAULT_MESSAGES))?;
        self.default_messages = vec![None; MESSAGE_NAMES.len()];
        let source = Source::Messages {
            file: DEFAULT_ISL,
            code_page: 0,
            cached: true,
        };
        self.for_each_line(lines("Messages"), source, &mut |compiler, line| {
            compiler.message_line(line, Target::Default)
        })?;
        self.idle()?;
        if let Some(missing) = self.default_messages.iter().position(Option::is_none) {
            abort!(MESSAGES_MISSING_DEFAULT_MESSAGE, MESSAGE_NAMES[missing]);
        }

        self.for_each_line(
            Section::entries("Languages"),
            Source::Script,
            &mut |compiler, line| compiler.language_entry(line),
        )?;
        self.idle()
    }

    fn language_entry(&mut self, line: &str) -> Result<()> {
        let values = Values::parse(line, PARAMS)?;
        let mut language = self.default_language(language_name(&values)?);
        let index = self.setup.languages.len();
        for (name, text) in [
            ("LicenseFile", &mut language.license_text),
            ("InfoBeforeFile", &mut language.info_before_text),
            ("InfoAfterFile", &mut language.info_after_text),
        ] {
            let file = values.get(name);
            if !file.is_empty() {
                self.status(&message!(STATUS_READING_IN_FILE, file))?;
                let file = self.in_source_dir(file)?;
                *text = self.read_text_file(&file, Some(index))?;
            }
        }
        self.add_language(language, values.get("MessagesFile"))
    }

    fn default_language(&self, name: &str) -> Language {
        Language {
            name: name.to_owned(),
            language_name: "English".to_owned(),
            language_id: 0x0409,
            dialog_font_name: self.settings.default_dialog_font_name.clone(),
            dialog_font_size: 9,
            dialog_font_base_scale_width: 7,
            dialog_font_base_scale_height: 15,
            welcome_font_name: "Segoe UI".to_owned(),
            welcome_font_size: 14,
            ..Language::default()
        }
    }

    fn add_language(&mut self, language: Language, files: &str) -> Result<()> {
        let index = self.setup.languages.len();
        self.setup.languages.push(language);
        self.messages.push(vec![None; MESSAGE_NAMES.len()]);
        let code_page = self
            .language_codes
            .get(index)
            .map_or(0, |code| code.code_page);
        self.for_each_file(files, |compiler, file| {
            let source = Source::Messages {
                file,
                code_page,
                cached: true,
            };
            compiler.read_texts(source, Target::One(index))
        })
    }

    /// Reads the texts in the script, and completes those of the languages.
    pub(crate) fn read_script_messages(&mut self) -> Result<()> {
        if self.setup.languages.is_empty() {
            self.add_language(self.default_language("default"), DEFAULT_ISL)?;
            self.idle()?;
        }
        self.status(&message!(STATUS_READING_IN_SCRIPT_MSGS))?;
        self.read_texts(Source::Script, Target::All)?;

        for index in 0..self.setup.languages.len() {
            let defined = std::mem::take(&mut self.messages[index]);
            let mut texts = Vec::with_capacity(defined.len());
            for (id, text) in defined.into_iter().enumerate() {
                let name = MESSAGE_NAMES[id];
                if text.is_none()
                    && self.settings.warn_missing_messages
                    && !matches!(name, "HelpTextNote" | "TranslatorNote")
                {
                    let language = &self.setup.languages[index].name;
                    self.warn(message!(MESSAGES_MISSING_MESSAGE_WARNING, name, language));
                }
                texts.push(
                    text.or_else(|| self.default_messages[id].clone())
                        .unwrap_or_default(),
                );
            }
            self.setup.languages[index].messages = texts;
        }
        self.idle()
    }

    fn read_texts(&mut self, source: Source<'_>, target: Target) -> Result<()> {
        self.for_each_line(lines("LangOptions"), source, &mut |compiler, line| {
            compiler.language_option(line, target)
        })?;
        self.idle()?;
        self.for_each_line(lines("Messages"), source, &mut |compiler, line| {
            compiler.message_line(line, target)
        })?;
        self.idle()?;
        self.for_each_line(lines("CustomMessages"), source, &mut |compiler, line| {
            compiler.custom_message_line(line, target)
        })?;
        self.idle()
    }

    /// Calls `read` for each file of a list separated by commas.
    fn for_each_file(
        &mut self,
        mut files: &str,
        mut read: impl FnMut(&mut Self, &str) -> Result<()>,
    ) -> Result<()> {
        loop {
            let file = extract_str(&mut files, ',');
            if file.is_empty() {
                return Ok(());
            }
            let file = path::expand(&self.in_source_dir(file)?);
            self.status(&message!(STATUS_READING_IN_FILE, file))?;
            read(self, &file)?;
        }
    }

    fn language_names(&self) -> Vec<&str> {
        self.setup
            .languages
            .iter()
            .map(|language| language.name.as_str())
            .collect()
    }

    fn language_option(&mut self, line: &str, target: Target) -> Result<()> {
        let Some((name, value)) = separate_directive(line)? else {
            return Ok(());
        };
        let (name, target) = split_target(name, target, &self.language_names())?;
        let lower = check_option_name(name)?;
        let count = self.setup.languages.len();
        if lower.starts_with("copyrightfont")
            || lower.starts_with("titlefont")
            || lower == "dialogfontstandardheight"
        {
            self.warn(message!(ENTRY_OBSOLETE, "LangOptions", name));
            return Ok(());
        }
        if lower.starts_with("language") {
            one_language(target, count, name)?;
        }
        let range = match target {
            Target::One(index) => index..index + 1,
            _ => 0..count,
        };
        for language in &mut self.setup.languages[range] {
            if apply_option(language, &lower, value).is_none() {
                abort!(ENTRY_INVALID2, "LangOptions", name);
            }
        }
        Ok(())
    }

    fn message_line(&mut self, line: &str, target: Target) -> Result<()> {
        let Some((name, text)) = line.split_once('=') else {
            abort!(MESSAGES_MISSING_EQUALS)
        };
        let (name, target) = split_target(trim(name), target, &self.language_names())?;
        let Some(id) = message_index(name) else {
            if target == Target::Default {
                abort!(MESSAGES_NOT_RECOGNIZED_DEFAULT, name);
            }
            if self.settings.warn_not_recognized_messages {
                let file = &self.position.file;
                self.warn(if file.is_empty() {
                    message!(MESSAGES_NOT_RECOGNIZED_WARNING, name)
                } else {
                    message!(MESSAGES_NOT_RECOGNIZED_IN_FILE_WARNING, name, file)
                });
            }
            return Ok(());
        };
        // The text may leave out arguments that the default text has.
        let default = self.default_messages[id]
            .as_deref()
            .filter(|_| target != Target::Default);
        let text = if has_arguments(default.unwrap_or(text)) {
            expand_line_breaks(text)
        } else {
            text.replace("%n", "\r\n")
        };
        let set = |messages: &mut Messages| messages[id] = Some(text.clone());
        match target {
            Target::Default => set(&mut self.default_messages),
            Target::All => self.messages.iter_mut().for_each(set),
            Target::One(index) => set(&mut self.messages[index]),
        }
        Ok(())
    }

    fn custom_message_line(&mut self, line: &str, target: Target) -> Result<()> {
        let Some((name, text)) = line.split_once('=') else {
            abort!(MESSAGES_MISSING_EQUALS)
        };
        let (name, target) = split_target(trim(name), target, &self.language_names())?;
        if !is_valid_ident(name, false, true) {
            abort!(CUSTOM_MESSAGE_BAD_NAME);
        }
        let language = match target {
            Target::One(index) => u32::try_from(index).ok(),
            _ => None,
        };
        self.setup.custom_messages.retain(|message| {
            !(same_text(&message.name, name)
                && (language.is_none() || message.language == language))
        });
        self.setup.custom_messages.push(CustomMessage {
            name: name.to_owned(),
            value: expand_line_breaks(text),
            language,
        });
        Ok(())
    }

    /// Warns of custom messages that some languages do not have, and lets those languages use what there is.
    pub(crate) fn check_message_definitions(&mut self) {
        for at in 0..self.setup.custom_messages.len() {
            let CustomMessage {
                name,
                language: Some(defined_in),
                ..
            } = self.setup.custom_messages[at].clone()
            else {
                continue;
            };
            let names = self.language_names();
            let has = |index: u32| {
                self.setup.custom_messages.iter().any(|message| {
                    same_text(&message.name, &name)
                        && message.language.is_none_or(|language| language == index)
                })
            };
            let warnings: Vec<_> = (0..)
                .zip(&names)
                .filter(|(index, _)| !has(*index))
                .map(|(_, missing)| {
                    message!(
                        CUSTOM_MESSAGES_MISSING_LANG_WARNING,
                        name,
                        missing,
                        names[defined_in as usize]
                    )
                })
                .collect();
            if !warnings.is_empty() {
                // Later messages of this name win over this one in the languages that have them.
                self.setup.custom_messages[at].language = None;
            }
            for warning in warnings {
                self.warn(warning);
            }
        }
    }

    /// Checks that the custom messages exist that the script refers to.
    pub(crate) fn check_message_references(&mut self) -> Result<()> {
        for (name, position) in std::mem::take(&mut self.expected_messages) {
            if !self
                .setup
                .custom_messages
                .iter()
                .any(|message| same_text(&message.name, &name))
            {
                self.position = position;
                abort!(CUSTOM_MESSAGES_MISSING_NAME, name);
            }
        }
        Ok(())
    }
}

/// A section whose lines are not reported one by one.
fn lines(name: &str) -> Section<'_> {
    Section {
        name,
        verbose: false,
        skip_blank: true,
    }
}

fn language_name(values: &Values) -> Result<&str> {
    let name = values.get("Name");
    if !is_valid_ident(name, false, false) {
        abort!(LANGUAGES_OR_IS_SIG_KEYS_BAD_NAME, "Name");
    }
    Ok(name)
}

/// Takes the language off a name such as `en.Name`, which only the script may have.
fn split_target<'a>(
    name: &'a str,
    target: Target,
    languages: &[&str],
) -> Result<(&'a str, Target)> {
    let Some((language, rest)) = name.split_once('.') else {
        return Ok((name, target));
    };
    if target != Target::All {
        abort!(CANT_SPECIFY_LANGUAGE);
    }
    match languages
        .iter()
        .position(|known| same_text(known, language))
    {
        Some(index) => Ok((rest, Target::One(index))),
        None => abort!(UNKNOWN_LANGUAGE, language),
    }
}

/// The language that an option applies to which cannot be the same in several languages.
fn one_language(target: Target, count: usize, option: &str) -> Result<usize> {
    match target {
        Target::One(index) => Ok(index),
        _ if count > 1 => abort!(CANT_SPECIFY_LANG_OPTION, option),
        _ => Ok(0),
    }
}

/// Returns the name of a `[LangOptions]` directive in lower case.
fn check_option_name(name: &str) -> Result<String> {
    const NAMES: [&str; 15] = [
        "copyrightfontname",
        "copyrightfontsize",
        "dialogfontbasescaleheight",
        "dialogfontbasescalewidth",
        "dialogfontname",
        "dialogfontsize",
        "dialogfontstandardheight",
        "languagecodepage",
        "languageid",
        "languagename",
        "righttoleft",
        "titlefontname",
        "titlefontsize",
        "welcomefontname",
        "welcomefontsize",
    ];
    let lower = name.to_ascii_lowercase();
    if !NAMES.contains(&lower.as_str()) {
        abort!(UNKNOWN_DIRECTIVE, "LangOptions", name);
    }
    Ok(lower)
}

fn apply_option(language: &mut Language, lower: &str, value: &str) -> Option<()> {
    match lower {
        "dialogfontbasescaleheight" => language.dialog_font_base_scale_height = str_to_int(value)?,
        "dialogfontbasescalewidth" => language.dialog_font_base_scale_width = str_to_int(value)?,
        "dialogfontname" => trim(value).clone_into(&mut language.dialog_font_name),
        "dialogfontsize" => language.dialog_font_size = str_to_int(value)?,
        "languageid" => language.language_id = u16::try_from(str_to_int(value)?).ok()?,
        "languagename" => language.language_name = convert_language_name(value)?,
        "righttoleft" => language.right_to_left = str_to_bool(value)?,
        "welcomefontname" => trim(value).clone_into(&mut language.welcome_font_name),
        "welcomefontsize" => language.welcome_font_size = str_to_int(value)?,
        // `LanguageCodePage`, which has been read already.
        _ => {
            str_to_int(value)?;
        }
    }
    Some(())
}

/// Replaces characters written as `<nnnn>`, where `nnnn` is a UTF-16 code unit in hexadecimal.
fn convert_language_name(name: &str) -> Option<String> {
    let mut rest = trim(name);
    if rest.is_empty() {
        return None;
    }
    let mut units = Vec::new();
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            let digits = rest.get(1..5)?;
            if rest.as_bytes().get(5) != Some(&b'>')
                || !digits.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return None;
            }
            units.push(u16::from_str_radix(digits, 16).ok()?);
            rest = &rest[6..];
        } else {
            units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(String::from_utf16_lossy(&units))
}

/// Whether a text has `%1` to `%9`.
fn has_arguments(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '%' && matches!(chars.next(), Some('1'..='9')) {
            return true;
        }
    }
    false
}

/// Replaces `%n` with a line break, unless the percent sign is the second of two.
fn expand_line_breaks(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, chars.as_str().chars().next()) {
            ('%', Some('n')) => {
                result.push_str("\r\n");
                chars.next();
            }
            ('%', Some(next)) => {
                result.extend(['%', next]);
                chars.next();
            }
            _ => result.push(c),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_line_breaks() {
        assert_eq!(expand_line_breaks("a%nb%%n%1%"), "a\r\nb%%n%1%");
        assert!(has_arguments("x %1"));
        assert!(!has_arguments("%%1 %n"));
    }

    #[test]
    fn converts_language_names() {
        assert_eq!(
            convert_language_name(" Espa<00F1>ol ").as_deref(),
            Some("Español")
        );
        assert_eq!(
            convert_language_name("<65E5><672C>").as_deref(),
            Some("日本")
        );
        assert_eq!(convert_language_name("<00F>"), None);
        assert_eq!(convert_language_name(""), None);
    }

    #[test]
    fn finds_the_language_of_a_name() {
        let names = ["en", "de"];
        assert_eq!(
            split_target("DE.Name", Target::All, &names).unwrap(),
            ("Name", Target::One(1))
        );
        assert_eq!(
            split_target("Name", Target::All, &names).unwrap(),
            ("Name", Target::All)
        );
        assert!(split_target("fr.Name", Target::All, &names).is_err());
        assert!(split_target("de.Name", Target::One(0), &names).is_err());
    }
}
