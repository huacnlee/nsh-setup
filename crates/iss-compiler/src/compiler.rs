// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The state of a compile, and what the readers of all sections share.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
    time::{Instant, SystemTime},
};

use iss::{
    constants::{self, Allowed, Visitor},
    expression::{self, ExpressionError, Value},
    number::str_to_bool,
    params::Values,
    text::{extract_str, trim},
    version::{VersionData, WindowsVersion},
};
use setup_format::model::{Conditions, Permission, Setup, Sid, VersionRange};

use crate::{
    entries::KeyNames,
    error::{Failure, Position, Result, abort, message},
    files::SourceFile,
    languages::LanguageCode,
    path,
    script::Line,
    settings::{ArchiveExtraction, Settings},
};

/// Windows 7, the oldest supported version.
pub(crate) const WINDOWS_7: WindowsVersion = WindowsVersion {
    major: 6,
    minor: 1,
    build: 0,
};

/// Receives what a compile reports.
pub trait Host {
    /// Shows a line of the log. Returns whether to go on.
    fn status(&mut self, message: &str, warning: bool) -> bool;

    /// Called often during long work. Returns whether to go on.
    fn progress(&mut self, _progress: Progress) -> bool {
        true
    }

    /// Why the compile should not go on, after one of the others returned `false`. Without a reason, the user stopped
    /// it. With one, the compile fails with that message, at the line that it had reached.
    fn failure(&mut self) -> Option<String> {
        None
    }
}

/// A file that the script includes.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct IncludedFile {
    /// The full path.
    pub path: String,
    /// When it was last changed, as it was read, or `None` if that is not known.
    pub modified: Option<SystemTime>,
}

/// How far the compression of files is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Progress {
    /// The bytes that have been compressed.
    pub done: u64,
    /// The bytes to compress.
    pub total: u64,
}

/// A function or procedure that the script's code must have.
#[derive(Clone, Debug)]
pub(crate) struct Export {
    pub name: String,
    /// The types: the result, or `0` for a procedure, and then each parameter, with `@` for one passed by value.
    pub declaration: String,
    /// Whether an event attribute may name another function for it.
    pub allow_naming_attribute: bool,
    /// Where it is required, or `None` when the code need not have it.
    pub required_at: Option<Position>,
}

/// How a parameter or directive calls the script's code.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CodeKind {
    /// A `Check` parameter: an expression of functions.
    Check,
    /// A directive that is `yes`, `no` or a check.
    DirectiveCheck,
    /// A `BeforeInstall` or `AfterInstall` parameter: a call of one procedure.
    Install,
    /// An `OnLog` parameter: the name of a procedure.
    OnLog,
}

pub(crate) struct Compiler<'h> {
    pub host: &'h mut dyn Host,
    /// The line that errors are reported at.
    pub position: Position,
    pub warnings: Vec<String>,
    /// The directives of the `[Setup]` section by their lowercase name, and where each is.
    pub directives: HashMap<String, Position>,
    pub settings: Settings,
    pub setup: Setup,
    pub exports: Vec<Export>,
    /// The custom messages that constants use, and where each is used first.
    pub expected_messages: Vec<(String, Position)>,
    /// The per-user constants, root keys and directives in use, by their lowercase name.
    pub used_user_areas: BTreeMap<String, String>,
    /// The names of the keys in [`Setup::issig_keys`].
    pub key_names: Vec<KeyNames>,
    /// Whether an `[UninstallRun]` entry has no `RunOnceId`.
    pub missing_run_once_ids: bool,
    /// The files to compress, one for each of [`Setup::locations`].
    pub sources: Vec<SourceFile>,
    /// The index of each of [`Self::sources`], by its path in lower case.
    pub source_indexes: HashMap<String, u32>,
    /// The least archive support that the `[Files]` entries need.
    pub min_archive_extraction: ArchiveExtraction,
    /// The languages with their code pages, which are read before the rest of them.
    pub language_codes: Vec<LanguageCode>,
    /// The messages of `Default.isl`, by their index in [`iss::message_ids::MESSAGE_NAMES`].
    pub default_messages: Vec<Option<String>>,
    /// The messages that each of [`Setup::languages`] defines.
    pub messages: Vec<Vec<Option<String>>>,
    /// The `[Code]` section.
    pub code: Vec<Line>,
    /// What the preprocessor made of the script.
    pub preprocessed: Option<ispp::Output>,
    pub script: Option<Rc<[Line]>>,
    pub messages_files: Vec<(String, Rc<[Line]>)>,
    /// The files that the preprocessor read.
    pub included_files: Vec<IncludedFile>,
    /// Whether the installer has the 64-bit program in place of a 32-bit one that the compiler does not have.
    pub uses_64bit_program: bool,
    /// When a sign tool was last started.
    pub last_signed: Option<Instant>,
}

impl<'h> Compiler<'h> {
    pub(crate) fn new(host: &'h mut dyn Host, settings: Settings) -> Self {
        let mut compiler = Self {
            host,
            position: Position::default(),
            warnings: Vec::new(),
            directives: HashMap::new(),
            settings,
            setup: Setup::default(),
            exports: Vec::new(),
            expected_messages: Vec::new(),
            used_user_areas: BTreeMap::new(),
            key_names: Vec::new(),
            missing_run_once_ids: false,
            sources: Vec::new(),
            source_indexes: HashMap::new(),
            min_archive_extraction: ArchiveExtraction::Basic,
            language_codes: Vec::new(),
            default_messages: Vec::new(),
            messages: Vec::new(),
            code: Vec::new(),
            uses_64bit_program: false,
            preprocessed: None,
            script: None,
            messages_files: Vec::new(),
            included_files: Vec::new(),
            last_signed: None,
        };
        compiler.set_default_header();
        compiler
    }

    pub(crate) fn status(&mut self, message: &str) -> Result<()> {
        if self.host.status(message, false) {
            Ok(())
        } else {
            Err(Failure::Aborted)
        }
    }

    pub(crate) fn idle(&mut self) -> Result<()> {
        if self.host.progress(Progress::default()) {
            Ok(())
        } else {
            Err(Failure::Aborted)
        }
    }

    /// Adds a warning, once.
    pub(crate) fn warn(&mut self, warning: String) {
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    pub(crate) fn has_directive(&self, name: &str) -> bool {
        self.directives.contains_key(&name.to_ascii_lowercase())
    }

    /// Reports the errors that follow at a directive, or at no line when the script does not have it.
    pub(crate) fn at_directive(&mut self, name: &str) {
        self.position = self
            .directives
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();
    }

    pub(crate) fn at_no_line(&mut self) {
        self.position = Position::default();
    }

    pub(crate) fn use_user_area(&mut self, name: &str) {
        self.used_user_areas
            .entry(name.to_lowercase())
            .or_insert_with(|| name.to_owned());
    }

    /// Resolves a file name against a directory, and expands a prefix such as `compiler:`.
    pub(crate) fn in_dir(&self, file: &str, dir: &str, is_source: bool) -> Result<String> {
        if file.is_empty() || path::is_rooted(file) {
            return Ok(file.to_owned());
        }
        let Some((prefix, rest)) = file.split_once(':') else {
            return Ok(format!("{dir}{file}"));
        };
        match prefix {
            "builtin" => Ok(file.to_owned()),
            "compiler" => Ok(format!("{}{rest}", self.settings.compiler_dir)),
            "userdocs" => match user_documents() {
                Some(dir) => Ok(format!(
                    "{}{rest}",
                    path::add_separator(&path::expand(&dir))
                )),
                None => Err("Failed to get shell folder path (0x0005)".into()),
            },
            _ => {
                let constant = prefix
                    .strip_prefix('{')
                    .filter(|name| constants::WITH_PARAMETER.contains(name));
                if let Some(name) = constant.filter(|_| is_source) {
                    abort!(
                        UNKNOWN_FILENAME_PREFIX_SUGGEST_EXTERNAL,
                        "Source",
                        name,
                        "external"
                    );
                }
                abort!(UNKNOWN_FILENAME_PREFIX, prefix)
            }
        }
    }

    pub(crate) fn in_source_dir(&self, file: &str) -> Result<String> {
        self.in_dir(file, &self.settings.source_dir, false)
    }

    /// Checks the constants of a text, and returns whether it has any.
    pub(crate) fn check_constants(&mut self, text: &str, allowed: Allowed) -> Result<bool> {
        Ok(constants::check(text, allowed, self)?)
    }

    /// Checks the constants of texts that allow no special ones.
    pub(crate) fn check_all_constants(&mut self, texts: &[&str]) -> Result<()> {
        texts
            .iter()
            .try_for_each(|text| self.check_constants(text, Allowed::default()).map(drop))
    }

    /// Requires that the code has a function.
    pub(crate) fn require_export(&mut self, name: &str, declaration: &str) {
        let at = self.position.clone();
        self.add_export(name, declaration, false, Some(at));
    }

    pub(crate) fn add_export(
        &mut self,
        name: &str,
        declaration: &str,
        naming: bool,
        required_at: Option<Position>,
    ) {
        let same = |export: &&mut Export| {
            (name.is_empty() || export.name.eq_ignore_ascii_case(name))
                && (declaration.is_empty() || export.declaration.eq_ignore_ascii_case(declaration))
        };
        if let Some(export) = self.exports.iter_mut().find(same) {
            export.allow_naming_attribute &= naming;
            if export.required_at.is_none() {
                export.required_at = required_at;
            }
            return;
        }
        self.exports.push(Export {
            name: name.to_owned(),
            declaration: declaration.to_owned(),
            allow_naming_attribute: naming,
            required_at,
        });
    }

    /// Checks a parameter or directive that calls the script's code.
    pub(crate) fn check_code(&mut self, name: &str, text: &str, kind: CodeKind) -> Result<()> {
        if text.is_empty() {
            if kind == CodeKind::DirectiveCheck {
                abort!(ENTRY_INVALID2, "Setup", name);
            }
            return Ok(());
        }
        if kind == CodeKind::DirectiveCheck && str_to_bool(text).is_some() {
            return Ok(());
        }
        let options = expression::Options::default()
            .parameters(kind != CodeKind::OnLog)
            .single_identifier(matches!(kind, CodeKind::Install | CodeKind::OnLog));
        let mut eval = |function: &str, parameters: &[Value]| {
            let mut declaration = match kind {
                CodeKind::Check | CodeKind::DirectiveCheck => "Boolean",
                CodeKind::OnLog => "0 @String @Boolean @Boolean",
                CodeKind::Install => "0",
            }
            .to_owned();
            for parameter in parameters {
                declaration.push_str(match parameter {
                    Value::String(_) => " @String",
                    Value::Integer(_) => " @LongInt",
                    Value::Boolean(_) => " @Boolean",
                });
            }
            self.require_export(function, &declaration);
            Ok(true)
        };
        match expression::evaluate(text, options, &mut eval) {
            Ok(_) => Ok(()),
            Err(error) => abort!(EXPRESSION_ERROR, name, error),
        }
    }

    /// Checks an expression of names, and returns it as the installer evaluates it.
    pub(crate) fn expression(
        &mut self,
        name: &str,
        text: &str,
        eval: impl Fn(&mut Self, &str) -> std::result::Result<(), String>,
    ) -> Result<String> {
        let text = trim(text);
        if text.is_empty() {
            return Ok(String::new());
        }
        let options = expression::Options::default().silent_or(true);
        let mut scope =
            |name: &str, _: &[Value]| eval(self, name).map(|()| true).map_err(ExpressionError);
        match expression::evaluate(text, options, &mut scope) {
            Ok(_) => Ok(text.to_owned()),
            Err(error) => abort!(EXPRESSION_ERROR, name, error),
        }
    }

    pub(crate) fn components(&mut self, text: &str) -> Result<String> {
        self.expression("Components", &text.replace('/', "\\"), |compiler, name| {
            let mut found = false;
            // Several components may have the same name.
            for component in compiler
                .setup
                .components
                .iter_mut()
                .filter(|c| same_text(&c.name, name))
            {
                component.used = true;
                found = true;
            }
            if found {
                Ok(())
            } else {
                Err(message!(PARAM_UNKNOWN_COMPONENT, "Components"))
            }
        })
    }

    pub(crate) fn tasks(&mut self, text: &str) -> Result<String> {
        self.expression("Tasks", &text.replace('/', "\\"), |compiler, name| {
            let mut found = false;
            for task in compiler
                .setup
                .tasks
                .iter_mut()
                .filter(|t| same_text(&t.name, name))
            {
                task.used = true;
                found = true;
            }
            if found {
                Ok(())
            } else {
                Err(message!(PARAM_UNKNOWN_TASK, "Tasks"))
            }
        })
    }

    pub(crate) fn languages(&mut self, text: &str) -> Result<String> {
        self.expression("Languages", text, |compiler, name| {
            if compiler
                .setup
                .languages
                .iter()
                .any(|language| same_text(&language.name, name))
            {
                Ok(())
            } else {
                Err(message!(PARAM_UNKNOWN_LANGUAGE, "Languages"))
            }
        })
    }

    pub(crate) fn architectures(&mut self, name: &str, text: &str) -> Result<String> {
        const ARCHITECTURES: [&str; 9] = [
            "arm32compatible",
            "arm64",
            "win64",
            "x64",
            "x64os",
            "x64compatible",
            "x86",
            "x86os",
            "x86compatible",
        ];
        self.expression(name, &text.to_lowercase(), |compiler, name| {
            if !ARCHITECTURES.contains(&name) {
                return Err(message!(ARCHITECTURE_IDENTIFIER_INVALID, name));
            }
            if name == "x64" {
                compiler.warn(message!(
                    ARCHITECTURE_IDENTIFIER_DEPRECATED_WARNING,
                    "x64",
                    "x64os",
                    "x64compatible"
                ));
            }
            Ok(())
        })
    }

    /// Reads the versions of Windows that an entry is for.
    pub(crate) fn versions(&mut self, values: &Values) -> Result<VersionRange> {
        let mut versions = VersionRange {
            min: self.setup.header.versions.min,
            only_below: VersionData::default(),
        };
        if let Some(text) = values.find("MinVersion") {
            versions.min = match VersionData::parse(text) {
                Some(version) => version,
                None => abort!(PARAM_INVALID2, "MinVersion"),
            };
        }
        if let Some(text) = values.find("OnlyBelowVersion") {
            versions.only_below = match VersionData::parse(text) {
                Some(version) => version,
                None => abort!(PARAM_INVALID2, "OnlyBelowVersion"),
            };
            if is_below_windows_7(versions.only_below.nt) {
                self.warn(message!(
                    ONLY_BELOW_VERSION_PARAMETER_NT_TOO_LOW_WARNING,
                    "6.1"
                ));
            }
        }
        Ok(versions)
    }

    /// Reads the parameters that most entries have. [`check_conditions`](Self::check_conditions) checks the rest of them.
    pub(crate) fn conditions(&mut self, values: &Values) -> Result<Conditions> {
        Ok(Conditions {
            components: self.components(values.get("Components"))?,
            tasks: self.tasks(values.get("Tasks"))?,
            languages: self.languages(values.get("Languages"))?,
            check: values.get("Check").to_owned(),
            before_install: values.get("BeforeInstall").to_owned(),
            after_install: values.get("AfterInstall").to_owned(),
            versions: self.versions(values)?,
        })
    }

    /// Checks the calls of the script's code that [`conditions`](Self::conditions) read.
    pub(crate) fn check_conditions(&mut self, conditions: &Conditions) -> Result<()> {
        self.check_code("Check", &conditions.check, CodeKind::Check)?;
        self.check_code(
            "BeforeInstall",
            &conditions.before_install,
            CodeKind::Install,
        )?;
        self.check_code("AfterInstall", &conditions.after_install, CodeKind::Install)
    }

    /// Reads a `Permissions` parameter, and returns the index of the set of permissions.
    pub(crate) fn permissions(&mut self, text: &str, masks: &[(&str, u32)]) -> Result<Option<u32>> {
        /// The most permissions that one entry may grant.
        const LIMIT: usize = 32;
        let mut list = text;
        let mut permissions = Vec::new();
        loop {
            let item = extract_str(&mut list, ' ');
            if item.is_empty() {
                break;
            }
            let Some((name, access)) = item.split_once('-') else {
                abort!(PERMISSIONS_INVALID_VALUE, item)
            };
            let Some(sid) = known_sid(name) else {
                abort!(PERMISSIONS_UNKNOWN_SID, name)
            };
            let Some((_, access_mask)) = masks.iter().find(|(mask, _)| same_text(mask, access))
            else {
                abort!(PERMISSIONS_UNKNOWN_MASK, access)
            };
            permissions.push(Permission {
                sid,
                access_mask: *access_mask,
            });
            if permissions.len() > LIMIT {
                abort!(PERMISSIONS_VALUE_LIMIT_EXCEEDED, LIMIT);
            }
        }
        if permissions.is_empty() {
            return Ok(None);
        }
        let sets = &mut self.setup.permissions;
        let index = sets
            .iter()
            .position(|set| *set == permissions)
            .unwrap_or_else(|| {
                sets.push(permissions);
                sets.len() - 1
            });
        if index > i16::MAX as usize {
            abort!(PERMISSIONS_TOO_MANY);
        }
        Ok(Some(index as u32))
    }
}

impl Visitor for Compiler<'_> {
    fn renamed(&mut self, old: &str, new: &'static str) {
        self.warn(if new.contains("common") {
            message!(COMMON_CONSTANT_RENAMED, old, new)
        } else {
            message!(CONSTANT_RENAMED, old, new)
        });
    }

    fn user_area(&mut self, name: &str) {
        self.use_user_area(name);
    }

    fn code_function(&mut self, name: &str) -> std::result::Result<(), String> {
        self.require_export(name, "String @String");
        Ok(())
    }

    fn custom_message(&mut self, name: &str) {
        if !self
            .expected_messages
            .iter()
            .any(|(expected, _)| same_text(expected, name))
        {
            self.expected_messages
                .push((name.to_owned(), self.position.clone()));
        }
    }
}

/// Whether two texts are the same but for the case of ASCII letters, as Delphi's `CompareText` has it.
pub(crate) fn same_text(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether a version condition is set, and no supported version meets it.
pub(crate) fn is_below_windows_7(version: WindowsVersion) -> bool {
    version != WindowsVersion::default() && version <= WINDOWS_7
}

/// The next flag of a list, by its index in `names`. `Some(None)` is an unknown flag, and `None` the end.
pub(crate) fn next_flag(list: &mut &str, names: &[&str]) -> Option<Option<usize>> {
    let flag = extract_str(list, ' ');
    (!flag.is_empty()).then(|| names.iter().position(|name| same_text(name, flag)))
}

/// Reads a list of flags, by their index in `names`.
pub(crate) fn flags(
    values: &Values,
    parameter: &'static str,
    names: &[&str],
) -> Result<Vec<usize>> {
    let mut list = values.get(parameter);
    let mut found = Vec::new();
    while let Some(flag) = next_flag(&mut list, names) {
        match flag {
            Some(flag) => found.push(flag),
            None => abort!(PARAM_UNKNOWN_FLAG2, parameter),
        }
    }
    Ok(found)
}

/// Stops the compile when two flags that exclude each other are both set.
pub(crate) fn exclude_both(both: bool, first: &str, second: &str) -> Result<()> {
    if both {
        abort!(PARAM_ERROR_BAD_COMBO2, "Flags", first, second);
    }
    Ok(())
}

/// Splits a comma-separated list of wildcards, in lower case.
pub(crate) fn wildcards(text: &str, too_long: impl Fn() -> String) -> Result<Vec<String>> {
    const MAX_PATH: usize = 260;
    let text = text.to_lowercase();
    let mut list = text.as_str();
    let mut found = Vec::new();
    loop {
        let wildcard = extract_str(&mut list, ',');
        if wildcard.is_empty() {
            return Ok(found);
        }
        if wildcard.encode_utf16().count() >= MAX_PATH {
            return Err(too_long().into());
        }
        found.push(wildcard.to_owned());
    }
}

fn known_sid(name: &str) -> Option<Sid> {
    const NT: u8 = 5;
    const BUILTIN: u32 = 0x20;
    let sid = |authority, sub_authorities: &[u32]| Sid {
        authority: [0, 0, 0, 0, 0, authority],
        sub_authority_count: sub_authorities.len() as u8,
        sub_authorities: [
            sub_authorities[0],
            sub_authorities.get(1).copied().unwrap_or(0),
        ],
    };
    Some(match name.to_ascii_lowercase().as_str() {
        "admins" => sid(NT, &[BUILTIN, 0x220]),
        "authusers" => sid(NT, &[0x0b]),
        "creatorowner" => sid(3, &[0]),
        "everyone" => sid(1, &[0]),
        "guests" => sid(NT, &[BUILTIN, 0x222]),
        "iisiusrs" => sid(NT, &[BUILTIN, 0x238]),
        "networkservice" => sid(NT, &[0x14]),
        "service" => sid(NT, &[0x13]),
        "system" => sid(NT, &[0x12]),
        "users" => sid(NT, &[BUILTIN, 0x221]),
        _ => return None,
    })
}

/// The user's documents directory.
fn user_documents() -> Option<String> {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok()?;
    Some(format!("{}Documents", path::add_separator(&home)))
}
