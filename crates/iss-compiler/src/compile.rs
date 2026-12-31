// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The steps of a compile.

use std::fs;

use iss::{number::str_to_bool, text::add_period};
use pascal_script::{
    compiler::{self, CompileErrorKind, Exports, Place},
    inno_decls,
};
use setup_format::{
    crypto::EncryptionHeader,
    model::{CompressMethod, HeaderOptions, PrivilegesRequired},
};

use crate::{
    CompileError, Host, IncludedFile, SignTool,
    compiler::Compiler,
    compress::Encryption,
    error::{Failure, Position, Result, abort, message},
    path,
    script::{Section, Source},
    settings::{Architecture, ArchiveExtraction, Settings},
};

/// The license of Inno Setup requires that this text stays in the compiler.
#[used]
static COPYRIGHT: [u8; 125] = *b"\0Inno Setup Compiler, Copyright (C) 1997-2026 Jordan Russell, \
Portions Copyright (C) 2000-2026 Martijn Laan. Altered version\0";

/// What to compile, and the values that the caller sets in place of the script's.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Options {
    /// The directory of the compiler's files, such as `Default.isl` and `Setup.e64`.
    pub compiler_dir: String,
    /// The directory that `SourceDir` and relative paths start from: that of the script.
    pub source_dir: String,
    /// The text of the script.
    pub script: String,
    /// Options for the preprocessor, such as `ISPP:Definitions`, with their values.
    pub preprocessor_options: Vec<(String, String)>,
    /// The sign tools that the script may name. The first of a name counts.
    pub sign_tools: Vec<SignTool>,
    /// Replaces `Output`.
    pub output: Option<bool>,
    /// Replaces `OutputDir`, and is relative to the current directory.
    pub output_dir: Option<String>,
    /// Replaces `OutputBaseFilename`.
    pub output_base_filename: Option<String>,
    /// Stores files without compression, whatever `Compression` says.
    pub no_compression: bool,
    /// Ignores `SignTool` and `SignedUninstaller`.
    pub no_signing: bool,
    /// Does not check files with the `signcheck` flag.
    pub no_sign_check: bool,
    /// Stops after preprocessing.
    pub preprocess_only: bool,
}

/// What a compile produced.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Outcome {
    /// The path of the installer, or `None` when output is disabled.
    pub result: std::result::Result<Option<String>, CompileError>,
    /// The script after preprocessing, if it got that far.
    pub preprocessed: Option<String>,
    /// The files that the script includes, also when the compile fails.
    pub included_files: Vec<IncludedFile>,
}

impl Outcome {
    /// The outcome of a compile that failed before it read the script.
    pub fn failed(error: CompileError) -> Self {
        Self {
            result: Err(error),
            preprocessed: None,
            included_files: Vec::new(),
        }
    }
}

/// Compiles a script into an installer.
pub fn compile(options: Options, host: &mut dyn Host) -> Outcome {
    let source_dir = path::add_separator(&path::expand(&options.source_dir));
    let mut settings = Settings {
        compiler_dir: path::add_separator(&path::expand(&options.compiler_dir)),
        source_dir: source_dir.clone(),
        original_source_dir: source_dir,
        script: options.script,
        preprocessor_options: options.preprocessor_options,
        sign_tools: options.sign_tools,
        no_compression: options.no_compression,
        no_signing: options.no_signing,
        no_sign_check: options.no_sign_check,
        ..Settings::default()
    };
    if let Some(output) = options.output {
        (settings.output, settings.fixed_output) = (output, true);
    }
    if let Some(dir) = options.output_dir {
        (settings.output_dir, settings.fixed_output_dir) = (dir, true);
    }
    if let Some(name) = options.output_base_filename {
        (
            settings.output_base_filename,
            settings.fixed_output_base_filename,
        ) = (name, true);
    }
    if options.no_compression {
        settings.method = CompressMethod::Stored;
        settings.internal_level = None;
    }

    let mut compiler = Compiler::new(host, settings);
    let result = if options.preprocess_only {
        compiler.preprocess_only()
    } else {
        compiler.run()
    };
    let result = result.map_err(|failure| match failure {
        Failure::Aborted => match compiler.host.failure() {
            Some(message) => CompileError::Failed {
                message: add_period(&message),
                position: compiler.position.clone(),
            },
            None => CompileError::Aborted,
        },
        Failure::Message(message) => CompileError::Failed {
            message: add_period(&message),
            position: compiler.position.clone(),
        },
    });
    let preprocessed = compiler.preprocessed.take();
    if let Some(output) = &preprocessed {
        output.delete_temp_files(&mut ispp::StdHost::new());
    }
    Outcome {
        result,
        preprocessed: preprocessed.as_ref().map(ispp::Output::text),
        included_files: compiler.included_files,
    }
}

impl Compiler<'_> {
    fn preprocess_only(&mut self) -> Result<Option<String>> {
        self.lines(Source::Script)?;
        Ok(None)
    }

    fn section(
        &mut self,
        name: &str,
        handler: impl Fn(&mut Self, &str) -> Result<()>,
    ) -> Result<()> {
        self.for_each_line(
            Section::entries(name),
            Source::Script,
            &mut |compiler, line| handler(compiler, line),
        )?;
        self.idle()
    }

    fn run(&mut self) -> Result<Option<String>> {
        self.section("Setup", Self::setup_directive)?;
        self.at_no_line();
        self.verify_setup_section()?;
        self.at_no_line();
        self.prepare_directories()?;
        let encryption = self.create_encryption()?;
        self.read_wizard_texts()?;
        self.read_wizard_images()?;
        let program = if self.settings.output {
            self.status(&message!(STATUS_PREPARING_SETUP_EXE))?;
            Some(self.prepare_program()?)
        } else {
            self.status(&message!(STATUS_SKIPPING_PREPARING_SETUP_EXE))?;
            None
        };

        self.status(&message!(STATUS_DETERMINING_CODE_PAGES))?;
        self.read_language_codes()?;
        self.read_languages()?;
        self.status(&message!(STATUS_PARSING_MESSAGES))?;
        self.read_script_messages()?;
        self.check_message_definitions();
        self.read_code()?;
        self.read_entries()?;
        self.read_archive_support()?;
        if !self.setup.components.is_empty() && self.setup.types.is_empty() {
            self.add_default_types();
        }
        self.check_message_references()?;
        self.at_no_line();
        self.compile_code()?;
        self.idle()?;

        self.empty_output_dir(true)?;
        let manifest = self.manifest_file()?;
        if let Some(file) = &manifest {
            let _ = fs::remove_file(file);
        }
        let mut installer = None;
        if let Some(program) = program {
            self.status(&message!(STATUS_CREATE_SETUP_FILES))?;
            match self.create_installer(&program, &encryption) {
                Ok(name) => installer = Some(name),
                Err(error) => {
                    // The error that led here matters more than one while cleaning up.
                    let _ = self.empty_output_dir(false);
                    return Err(error);
                }
            }
            self.idle()?;
            if let Some(file) = &manifest {
                self.status(&message!(STATUS_CREATE_MANIFEST_FILE))?;
                self.create_manifest(file)?;
                self.idle()?;
            }
        } else {
            self.status(&message!(STATUS_SKIPPING_CREATE_SETUP_FILES))?;
        }

        self.status("")?;
        for warning in std::mem::take(&mut self.warnings) {
            if !self
                .host
                .status(&format!("{}{warning}", message!(STATUS_WARNING)), true)
            {
                return Err(Failure::Aborted);
            }
        }
        Ok(installer)
    }

    fn create_encryption(&mut self) -> Result<Encryption> {
        let s = &self.settings;
        if s.password.is_empty() {
            return Ok(Encryption::default());
        }
        let (header, key) =
            EncryptionHeader::create(s.encryption, &s.password, s.encryption_iterations)
                .map_err(|error| ispp::system_message(&error))?;
        self.setup.header.options |= HeaderOptions::PASSWORD;
        Ok(Encryption {
            header,
            key: Some(key),
        })
    }

    /// Reads the texts that the wizard shows.
    fn read_wizard_texts(&mut self) -> Result<()> {
        for name in ["LicenseFile", "InfoBeforeFile", "InfoAfterFile"] {
            let s = &self.settings;
            let file = match name {
                "LicenseFile" => &s.license_file,
                "InfoBeforeFile" => &s.info_before_file,
                _ => &s.info_after_file,
            };
            if file.is_empty() {
                continue;
            }
            let file = self.in_source_dir(file)?;
            self.at_directive(name);
            self.status(&message!(STATUS_READING_FILE, name))?;
            let text = self.read_text_file(&file, None)?;
            let header = &mut self.setup.header;
            *match name {
                "LicenseFile" => &mut header.license_text,
                "InfoBeforeFile" => &mut header.info_before_text,
                _ => &mut header.info_after_text,
            } = text;
        }
        self.at_no_line();
        self.idle()
    }

    fn read_code(&mut self) -> Result<()> {
        self.status(&message!(STATUS_READING_CODE))?;
        let section = Section {
            name: "Code",
            verbose: false,
            skip_blank: false,
        };
        self.for_each_line(section, Source::Script, &mut |compiler, line| {
            let line = crate::script::Line {
                text: line.to_owned(),
                position: compiler.position.clone(),
            };
            compiler.code.push(line);
            Ok(())
        })?;
        self.idle()
    }

    /// Reads the sections whose lines each make an entry.
    fn read_entries(&mut self) -> Result<()> {
        self.section("Types", Self::type_entry)?;
        self.section("Components", Self::component_entry)?;
        self.section("Tasks", Self::task_entry)?;
        self.section("Dirs", Self::dir_entry)?;
        self.section("Icons", Self::icon_entry)?;
        self.section("INI", Self::ini_entry)?;
        self.section("Registry", Self::registry_entry)?;
        self.section("InstallDelete", |compiler, line| {
            let entry = compiler.delete_entry(line)?;
            compiler.setup.install_delete.push(entry);
            Ok(())
        })?;
        self.section("UninstallDelete", |compiler, line| {
            let entry = compiler.delete_entry(line)?;
            compiler.setup.uninstall_delete.push(entry);
            Ok(())
        })?;
        self.section("Run", |compiler, line| {
            let entry = compiler.run_entry(line, false)?;
            compiler.setup.run.push(entry);
            Ok(())
        })?;
        self.section("UninstallRun", |compiler, line| {
            let entry = compiler.run_entry(line, true)?;
            compiler.setup.uninstall_run.push(entry);
            Ok(())
        })?;
        if self.settings.warn_missing_run_once_ids && self.missing_run_once_ids {
            self.warn(message!(
                MISSING_RUN_ONCE_IDS_WARNING,
                "UninstallRun",
                "RunOnceId"
            ));
        }
        // The files refer to the keys.
        self.section("ISSigKeys", Self::issig_key_entry)?;
        if str_to_bool(&self.setup.header.uninstallable) != Some(false) {
            self.uninstaller_entry();
        }
        self.section("Files", Self::file_entry)?;

        let is_admin = self.setup.header.privileges_required == PrivilegesRequired::Admin;
        if self.settings.warn_used_user_areas && is_admin && !self.used_user_areas.is_empty() {
            let areas: Vec<&str> = self.used_user_areas.values().map(String::as_str).collect();
            self.warn(message!(
                USED_USER_AREAS_WARNING,
                "Setup",
                "PrivilegesRequired",
                "admin",
                areas.join(",")
            ));
        }
        Ok(())
    }

    /// Settles which archives the installer can extract.
    fn read_archive_support(&mut self) -> Result<()> {
        let support = match self.settings.archive_extraction {
            ArchiveExtraction::Auto => self.min_archive_extraction,
            support => support,
        };
        let library = match support {
            ArchiveExtraction::EnhancedNoPassword => "is7zxr",
            ArchiveExtraction::Enhanced => "is7zxa",
            ArchiveExtraction::Full => "is7z",
            ArchiveExtraction::Auto | ArchiveExtraction::Basic => return Ok(()),
        };
        let suffix = if self.settings.architecture == Architecture::X64 {
            "-x64"
        } else {
            ""
        };
        let name = format!("{library}{suffix}.dll");
        self.status(&message!(STATUS_READING_FILE, name))?;
        let file = path::on_disk(&format!("{}{name}", self.settings.compiler_dir));
        self.setup.seven_zip_library =
            fs::read(file).map_err(|error| format!("{name}: {error}"))?;
        self.setup.header.seven_zip_library_name = name;
        Ok(())
    }

    fn compile_code(&mut self) -> Result<()> {
        if self.code.is_empty() && self.exports.is_empty() {
            return Ok(());
        }
        if !self.code.is_empty() {
            self.status(&message!(STATUS_COMPILING_CODE))?;
        }
        let place = |position: &Position| Place {
            file: position.file.clone(),
            line: position.line,
        };
        let mut exports = Exports::inno_setup();
        for export in &self.exports {
            exports.add(
                &export.name,
                &export.declaration,
                export.allow_naming_attribute,
                export.required_at.as_ref().map(place),
            );
        }
        let lines: Vec<&str> = self.code.iter().map(|line| line.text.as_str()).collect();
        let registry = inno_decls::registry(
            self.settings.architecture == Architecture::X64 || self.uses_64bit_program,
        );
        let compiled = match compiler::compile(&registry, &lines.join("\r\n"), &exports) {
            Ok(compiled) => compiled,
            Err(error) => {
                self.position = match &error.kind {
                    CompileErrorKind::Source(message) => self.code_position(message.pos.row),
                    CompileErrorKind::Unplaced(_) => Position::default(),
                    CompileErrorKind::Export { place, .. } => Position {
                        file: place.file.clone(),
                        line: place.line,
                    },
                };
                return Err(error.to_string().into());
            }
        };
        if compiled
            .program
            .script_procs()
            .any(|(_, function)| function.name.eq_ignore_ascii_case("SkipCurPage"))
        {
            abort!(
                CODE_UNSUPPORTED_EVENT_FUNCTION,
                "SkipCurPage",
                "ShouldSkipPage"
            );
        }
        for message in &compiled.messages {
            let position = self.code_position(message.pos.row);
            let line = self.code.get(message.pos.row.saturating_sub(1) as usize);
            if line.is_some_and(|line| line.text.to_ascii_uppercase().contains("{$NOWARN}")) {
                continue;
            }
            let file = if position.file.is_empty() {
                String::new()
            } else {
                format!("{}, ", position.file)
            };
            self.warnings.push(format!(
                "{file}Line {}, Column {}: [{}] {}",
                position.line, message.pos.col, message.kind, message.text
            ));
        }
        self.setup.header.compiled_code = compiled.program.to_bytes();
        Ok(())
    }

    /// Where a line of the `[Code]` section is in the script.
    fn code_position(&self, row: u32) -> Position {
        row.checked_sub(1)
            .and_then(|index| self.code.get(index as usize))
            .map_or_else(
                || Position {
                    file: String::new(),
                    line: row,
                },
                |line| line.position.clone(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_copyright_notice() {
        assert!(COPYRIGHT.starts_with(
            b"\0Inno Setup Compiler, Copyright (C) 1997-2026 Jordan Russell, Portions"
        ));
    }
}
