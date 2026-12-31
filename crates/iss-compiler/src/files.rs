// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The `[Files]` section, and the search for the files that its entries name.

use std::path::Path;

use iss::{
    number::str_to_size,
    params::{Param, Values},
    text::{const_pos, escape_braces, extract_str, is_excluded, trim},
};
use setup_format::{
    crypto::EncryptionUse,
    issig,
    model::{
        Bitness, CompressMethod, Dir, File, FileKind, FileOptions, Location, LocationFlags, Run,
        RunOptions, RunWait, Verification, VerificationKind,
    },
};

use crate::{
    compiler::{CodeKind, Compiler, exclude_both, next_flag, same_text, wildcards},
    entries::{FILE_ACCESS, SW_SHOW_NORMAL, attributes, set_bitness, with_common},
    error::{Result, abort, message},
    path,
    settings::{Architecture, ArchiveExtraction},
};

/// Whether a source file is signed before it is compressed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Sign {
    #[default]
    None,
    Yes,
    /// Unless it is signed already.
    Once,
    /// The file must be signed already.
    Check,
}

/// What becomes of the time stamp of a source file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum TimeStamp {
    #[default]
    Keep,
    Touch,
    /// There is none.
    None,
}

impl Sign {
    fn flag(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Yes => "sign",
            Self::Once => "signonce",
            Self::Check => "signcheck",
        }
    }
}

impl TimeStamp {
    fn flag(self) -> &'static str {
        match self {
            Self::Keep => "",
            Self::Touch => "touch",
            Self::None => "notimestamp",
        }
    }
}

/// A file to compress, which one or more entries install.
#[derive(Clone, Debug, Default)]
pub(crate) struct SourceFile {
    pub path: String,
    pub size: u64,
    pub sign: Sign,
    pub time_stamp: TimeStamp,
    pub verification: Verification,
    /// Whether a new chunk starts with this file.
    pub solid_break: bool,
    /// The ID of the key that the signature file was made with.
    pub key_id: String,
    compare_time_stamp: bool,
    /// Whether a look at the file has shown that it has no version number.
    no_version: bool,
}

/// What a `[Files]` line says beyond the entries that it makes.
#[derive(Default)]
struct Spec {
    /// The entry that those of the found files are copies of.
    entry: File,
    dest_dir: String,
    dest_name: String,
    is_readme: bool,
    external: bool,
    recurse: bool,
    allow_unsafe: bool,
    no_compression: bool,
    no_encryption: bool,
    solid_break: bool,
    sort_by_extension: bool,
    sort_by_name: bool,
    sign: Sign,
    time_stamp: TimeStamp,
}

const PARAMS: &[Param] = with_common![
    Param::new("Flags"),
    Param::new("Source").required().no_empty().no_quotes(),
    Param::new("DestDir").no_empty().no_quotes(),
    Param::new("DestName").no_empty().no_quotes(),
    Param::new("CopyMode"),
    Param::new("Attribs"),
    Param::new("Permissions"),
    Param::new("FontInstall").no_empty(),
    Param::new("Excludes"),
    Param::new("ExternalSize"),
    Param::new("ExtractArchivePassword"),
    Param::new("StrongAssemblyName").no_empty(),
    Param::new("Hash").no_empty(),
    Param::new("ISSigAllowedKeys").no_empty(),
    Param::new("DownloadISSigSource"),
    Param::new("DownloadUserName").no_empty(),
    Param::new("DownloadPassword").no_empty(),
];

/// The flags that only set an option.
const OPTIONS: [(&str, FileOptions); 28] = [
    ("confirmoverwrite", FileOptions::CONFIRM_OVERWRITE),
    ("uninsneveruninstall", FileOptions::UNINS_NEVER_UNINSTALL),
    ("regserver", FileOptions::REGISTER_SERVER),
    ("sharedfile", FileOptions::SHARED_FILE),
    ("restartreplace", FileOptions::RESTART_REPLACE),
    ("deleteafterinstall", FileOptions::DELETE_AFTER_INSTALL),
    ("comparetimestamp", FileOptions::COMPARE_TIME_STAMP),
    ("fontisnttruetype", FileOptions::FONT_ISNT_TRUE_TYPE),
    ("regtypelib", FileOptions::REGISTER_TYPE_LIB),
    (
        "skipifsourcedoesntexist",
        FileOptions::SKIP_IF_SOURCE_DOESNT_EXIST,
    ),
    ("overwritereadonly", FileOptions::OVERWRITE_READ_ONLY),
    (
        "onlyifdestfileexists",
        FileOptions::ONLY_IF_DEST_FILE_EXISTS,
    ),
    ("noregerror", FileOptions::NO_REG_ERROR),
    ("uninsrestartdelete", FileOptions::UNINS_RESTART_DELETE),
    ("onlyifdoesntexist", FileOptions::ONLY_IF_DOESNT_EXIST),
    ("ignoreversion", FileOptions::IGNORE_VERSION),
    ("promptifolder", FileOptions::PROMPT_IF_OLDER),
    ("dontcopy", FileOptions::DONT_COPY),
    ("uninsremovereadonly", FileOptions::UNINS_REMOVE_READ_ONLY),
    (
        "replacesameversion",
        FileOptions::REPLACE_SAME_VERSION_IF_CONTENTS_DIFFER,
    ),
    ("dontverifychecksum", FileOptions::DONT_VERIFY_CHECKSUM),
    (
        "uninsnosharedfileprompt",
        FileOptions::UNINS_NO_SHARED_FILE_PROMPT,
    ),
    ("createallsubdirs", FileOptions::CREATE_ALL_SUB_DIRS),
    ("setntfscompression", FileOptions::SET_NTFS_COMPRESSION),
    ("unsetntfscompression", FileOptions::UNSET_NTFS_COMPRESSION),
    ("gacinstall", FileOptions::GAC_INSTALL),
    ("download", FileOptions::DOWNLOAD),
    ("extractarchive", FileOptions::EXTRACT_ARCHIVE),
];

/// The flags with another effect.
const FLAGS: [&str; 17] = [
    "isreadme",
    "external",
    "recursesubdirs",
    "allowunsafefiles",
    "sortfilesbyextension",
    "sortfilesbyname",
    "noencryption",
    "nocompression",
    "solidbreak",
    "32bit",
    "64bit",
    "sign",
    "signonce",
    "signcheck",
    "issigverify",
    "touch",
    "notimestamp",
];

impl Compiler<'_> {
    /// Adds the entry of the uninstaller, which comes before those of the script.
    pub(crate) fn uninstaller_entry(&mut self) {
        let mut entry = File {
            kind: FileKind::Uninstaller,
            bitness: Bitness::CurrentProcess,
            // The version of an uninstaller says nothing, as the installer changes the file after it extracts it.
            options: FileOptions::OVERWRITE_SAME_VERSION,
            ..File::default()
        };
        entry.conditions.versions = self.setup.header.versions;
        self.setup.files.push(entry);
    }

    pub(crate) fn file_entry(&mut self, line: &str) -> Result<()> {
        self.idle()?;
        let values = Values::parse(line, PARAMS)?;
        let mut spec = Spec::default();
        spec.read_flags(&values)?;
        let excludes = self.read_file_params(&values, &mut spec)?;
        self.verify_file(&values, &mut spec)?;

        let source = values.get("Source");
        if spec.external {
            spec.entry
                .options
                .set(FileOptions::RECURSE_SUB_DIRS_EXTERNAL, spec.recurse);
            spec.entry.excludes = join_delimited(&excludes);
            self.check_all_constants(&[source])?;
        }
        let source = if spec.external {
            source.to_owned()
        } else {
            path::expand(&self.in_dir(source, &self.settings.source_dir, true)?)
        };
        let is_wildcard = !spec.external && path::name(&source).contains(['*', '?']);
        let is_archive = spec.entry.options.contains(FileOptions::EXTRACT_ARCHIVE);
        let is_download = spec.entry.options.contains(FileOptions::DOWNLOAD);
        if !spec.dest_name.is_empty() && (is_wildcard || is_archive && !is_download) {
            abort!(FILES_DEST_NAME_CANT_BE_SPECIFIED);
        }
        self.check_all_constants(&[&spec.dest_dir])?;
        if !spec.dest_dir.ends_with('\\') {
            spec.dest_dir.push('\\');
        }
        self.check_all_constants(&[&spec.dest_name])?;
        let entry = &spec.entry;
        self.check_code("Check", &entry.conditions.check, CodeKind::Check)?;
        self.check_code(
            "BeforeInstall",
            &entry.conditions.before_install,
            CodeKind::Install,
        )?;
        self.check_code(
            "AfterInstall",
            &entry.conditions.after_install,
            CodeKind::Install,
        )?;
        self.check_all_constants(&[
            &entry.download_issig_source,
            &entry.download_user_name,
            &entry.download_password,
            &entry.extract_archive_password,
        ])?;

        if spec.external {
            return self.add_file(
                &mut spec,
                "",
                &Found {
                    name: source,
                    size: 0,
                },
            );
        }
        let mut search = Search {
            dir: path::directory(&source),
            wildcard: path::name(&source),
            is_wildcard,
            recurse: spec.recurse,
            create_all_dirs: spec
                .entry
                .options
                .contains(FileOptions::CREATE_ALL_SUB_DIRS),
            excludes: &excludes,
            files: Vec::new(),
            dirs: Vec::new(),
        };
        search.run("", &mut || self.idle())?;
        let Search {
            dir,
            mut files,
            dirs,
            ..
        } = search;
        if files.is_empty()
            && dirs.is_empty()
            && !spec
                .entry
                .options
                .contains(FileOptions::SKIP_IF_SOURCE_DOESNT_EXIST)
        {
            if is_wildcard {
                abort!(FILES_WILDCARD_NOT_MATCHED, source);
            }
            abort!(SOURCE_FILE_DOESNT_EXIST, source);
        }
        files.sort_by_cached_key(|file| {
            sort_key(&file.name, spec.sort_by_extension, spec.sort_by_name)
        });
        for file in &files {
            self.add_file(&mut spec, dir, file)?;
        }
        if !spec.entry.options.contains(FileOptions::DONT_COPY) {
            for name in dirs {
                let mut conditions = spec.entry.conditions.clone();
                conditions.before_install.clear();
                conditions.after_install.clear();
                self.setup.dirs.push(Dir {
                    name: format!("{}{}", spec.dest_dir, escape_braces(&name)),
                    conditions,
                    ..Dir::default()
                });
            }
        }
        Ok(())
    }

    /// Reads the parameters other than `Flags`, and returns the wildcards of `Excludes`.
    fn read_file_params(&mut self, values: &Values, spec: &mut Spec) -> Result<Vec<String>> {
        use FileOptions as O;
        let text = |name| values.get(name).to_owned();
        spec.dest_dir = match values.find("DestDir") {
            Some(dir) => dir.to_owned(),
            // The directory of a file that is not copied does not matter.
            None if spec.entry.options.contains(O::DONT_COPY) => "{tmp}".to_owned(),
            None => abort!(PARAM_NOT_SPECIFIED, "DestDir"),
        };
        spec.dest_name = text("DestName");
        if const_pos('\\', &spec.dest_name).is_some() {
            abort!(PARAM_NO_BACKSLASH, "DestName");
        }
        if let Some(mode) = values.find("CopyMode") {
            let mode = trim(mode).to_ascii_lowercase();
            let (option, flag) = match mode.as_str() {
                "normal" => (O::PROMPT_IF_OLDER, "promptifolder"),
                "onlyifdoesntexist" => (O::ONLY_IF_DOESNT_EXIST, "onlyifdoesntexist"),
                "alwaysoverwrite" => (O::IGNORE_VERSION, "ignoreversion"),
                "dontcopy" => (O::DONT_COPY, "dontcopy"),
                "alwaysskipifsameorolder" => (O::empty(), ""),
                _ => abort!(PARAM_INVALID2, "CopyMode"),
            };
            spec.entry.options |= option;
            self.warn(if flag.is_empty() {
                message!(FILES_WARNING_ASISOO)
            } else {
                message!(FILES_WARNING_COPY_MODE, mode, flag, flag)
            });
        }
        spec.entry.attribs = attributes(values)?;
        spec.entry.permissions = self.permissions(values.get("Permissions"), FILE_ACCESS)?;
        spec.entry.install_font_name = text("FontInstall");
        spec.entry.strong_assembly_name = text("StrongAssemblyName");
        let excludes = wildcards(values.get("Excludes"), || message!(FILES_EXCLUDE_TOO_LONG))?;
        if let Some(size) = values.find("ExternalSize") {
            if !spec.external {
                abort!(FILES_PARAM_REQUIRES_FLAG, "ExternalSize", "external");
            }
            spec.entry.external_size = match str_to_size(size) {
                Some(size) => size,
                None => abort!(PARAM_INVALID2, "ExternalSize"),
            };
            spec.entry.options |= O::EXTERNAL_SIZE_PRESET;
        }
        spec.entry.download_issig_source = text("DownloadISSigSource");
        spec.entry.download_user_name = text("DownloadUserName");
        spec.entry.download_password = text("DownloadPassword");
        spec.entry.extract_archive_password = text("ExtractArchivePassword");
        if let Some(hash) = values.find("Hash") {
            if spec.entry.verification.kind == VerificationKind::IsSig {
                abort!(FILES_PARAM_FLAG_CONFLICT, "Hash", "issigverify");
            }
            spec.entry.verification.kind = VerificationKind::Hash;
            spec.entry.verification.hash = issig::parse_hash(hash)?;
        }
        let mut list = values.get("ISSigAllowedKeys");
        loop {
            let name = extract_str(&mut list, ' ');
            if name.is_empty() {
                break;
            }
            let count = spec.entry.verification.allowed_keys.len();
            let mut found = false;
            for (index, key) in (0..).zip(&self.key_names) {
                if same_text(&key.name, name) || key.in_group(name) {
                    found = true;
                    if !spec.entry.verification.allowed_keys[..count].contains(&index) {
                        spec.entry.verification.allowed_keys.push(index);
                    }
                }
            }
            if !found {
                abort!(
                    FILES_UNKNOWN_IS_SIG_KEY_NAME_OR_GROUP_NAME,
                    "ISSigAllowedKeys"
                );
            }
        }
        spec.entry.verification.allowed_keys.sort_unstable();
        spec.entry.conditions = self.conditions(values)?;
        Ok(excludes)
    }

    /// Checks the flags and parameters against each other, and adds the options that follow from them.
    fn verify_file(&mut self, values: &Values, spec: &mut Spec) -> Result<()> {
        use FileOptions as O;
        if spec.dest_dir == "{tmp}" || spec.dest_dir.starts_with("{tmp}\\") {
            spec.entry.options |= O::DELETE_AFTER_INSTALL;
        }
        if spec.entry.options.contains(O::DELETE_AFTER_INSTALL) {
            if spec.is_readme {
                abort!(FILES_TMP_BAD_FLAG, "isreadme");
            }
            for (option, flag) in [
                (O::RESTART_REPLACE, "restartreplace"),
                (O::UNINS_NEVER_UNINSTALL, "uninsneveruninstall"),
                (O::REGISTER_SERVER, "regserver"),
                (O::REGISTER_TYPE_LIB, "regtypelib"),
                (O::SHARED_FILE, "sharedfile"),
                (O::GAC_INSTALL, "gacinstall"),
            ] {
                if spec.entry.options.contains(option) {
                    abort!(FILES_TMP_BAD_FLAG, flag);
                }
            }
            spec.entry.options |= O::UNINS_NEVER_UNINSTALL;
        }
        let options = spec.entry.options;
        let has = |option| options.contains(option);

        if has(O::REGISTER_TYPE_LIB) {
            // This finds only the plain cases. The installer finds the others.
            let mode = self
                .setup
                .header
                .architectures_install_in_64bit_mode
                .as_str();
            let bitness = spec.entry.bitness;
            let is_64bit = matches!(bitness, Bitness::Bit64 | Bitness::Native);
            match self.settings.architecture {
                Architecture::X86
                    if bitness != Bitness::Bit32 && (is_64bit || mode == "x64compatible") =>
                {
                    abort!(REG_TYPE_LIB_ARCHITECTURE_MISMATCH, 32, 64)
                }
                Architecture::X64
                    if !is_64bit && (bitness == Bitness::Bit32 || mode.is_empty()) =>
                {
                    abort!(REG_TYPE_LIB_ARCHITECTURE_MISMATCH, 64, 32)
                }
                _ => {}
            }
        }
        if !spec.entry.install_font_name.is_empty() && !has(O::FONT_ISNT_TRUE_TYPE) {
            spec.entry.install_font_name.push_str(" (TrueType)");
        }
        if has(O::GAC_INSTALL) && spec.entry.strong_assembly_name.is_empty() {
            abort!(PARAM_FLAG_MISSING_PARAM, "StrongAssemblyName", "gacinstall");
        }
        let need = |present: bool, flag: &str, by: &str| -> Result<()> {
            if !present {
                abort!(PARAM_FLAG_MISSING, flag, by);
            }
            Ok(())
        };
        if has(O::DONT_VERIFY_CHECKSUM) {
            need(spec.no_compression, "nocompression", "dontverifychecksum")?;
        }
        if spec.external {
            if spec.is_readme && spec.dest_name.is_empty() {
                abort!(
                    PARAM_FLAG_MISSING_PARAM2,
                    "DestName",
                    "external",
                    "isreadme"
                );
            }
            exclude_both(spec.sign != Sign::None, "external", spec.sign.flag())?;
        }
        let compare_time_stamp = has(O::COMPARE_TIME_STAMP);
        exclude_both(
            spec.time_stamp == TimeStamp::None && compare_time_stamp,
            "notimestamp",
            "comparetimestamp",
        )?;
        if has(O::DOWNLOAD) {
            need(spec.external, "external", "download")?;
            need(has(O::IGNORE_VERSION), "ignoreversion", "download")?;
            exclude_both(compare_time_stamp, "download", "comparetimestamp")?;
            exclude_both(
                has(O::SKIP_IF_SOURCE_DOESNT_EXIST),
                "download",
                "skipifsourcedoesntexist",
            )?;
            exclude_both(
                !has(O::EXTRACT_ARCHIVE) && spec.recurse,
                "recursesubdirs",
                "download",
            )?;
            if spec.dest_name.is_empty() {
                abort!(PARAM_FLAG_MISSING_PARAM, "DestName", "download");
            }
            if !has(O::EXTERNAL_SIZE_PRESET) {
                abort!(PARAM_FLAG_MISSING_PARAM, "ExternalSize", "download");
            }
        }
        if has(O::EXTRACT_ARCHIVE) {
            need(spec.external, "external", "extractarchive")?;
            need(has(O::IGNORE_VERSION), "ignoreversion", "extractarchive")?;
            if self.settings.archive_extraction == ArchiveExtraction::Basic {
                abort!(
                    ENTRY_VALUE_UNSUPPORTED,
                    "Setup",
                    "ArchiveExtraction",
                    "basic",
                    "extractarchive"
                );
            }
            let name = if has(O::DOWNLOAD) {
                &spec.dest_name
            } else {
                values.get("Source")
            };
            let needed = if !same_text(extension(path::name(name)), ".7z") {
                ArchiveExtraction::Full
            } else if spec.entry.extract_archive_password.is_empty() {
                ArchiveExtraction::EnhancedNoPassword
            } else {
                ArchiveExtraction::Enhanced
            };
            self.min_archive_extraction = self.min_archive_extraction.max(needed);
        }
        exclude_both(
            has(O::IGNORE_VERSION | O::REPLACE_SAME_VERSION_IF_CONTENTS_DIFFER),
            "ignoreversion",
            "replacesameversion",
        )?;
        let verification = &spec.entry.verification;
        if self.setup.issig_keys.is_empty() && verification.kind == VerificationKind::IsSig {
            abort!(FILES_IS_SIG_VERIFY_MISSING_IS_SIG_KEYS);
        }
        if !verification.allowed_keys.is_empty() && verification.kind != VerificationKind::IsSig {
            abort!(FILES_IS_SIG_ALLOWED_KEYS_MISSING_IS_SIG_VERIFY);
        }
        if matches!(spec.sign, Sign::Yes | Sign::Once) {
            match verification.kind {
                VerificationKind::Hash => {
                    abort!(FILES_PARAM_FLAG_CONFLICT, "Hash", spec.sign.flag())
                }
                VerificationKind::IsSig => exclude_both(true, spec.sign.flag(), "issigverify")?,
                VerificationKind::None => {}
            }
            if self.settings.sign_with.is_empty() {
                spec.sign = Sign::None;
            }
        }
        if has(O::CREATE_ALL_SUB_DIRS) {
            need(spec.recurse, "recursesubdirs", "createallsubdirs")?;
        }
        exclude_both(
            has(O::SET_NTFS_COMPRESSION | O::UNSET_NTFS_COMPRESSION),
            "setntfscompression",
            "unsetntfscompression",
        )?;
        if has(O::SHARED_FILE) && spec.dest_dir.starts_with("{syswow64}") {
            self.warn(message!(FILES_WARNING_SHARED_FILE_SYS_WOW64));
        }
        Ok(())
    }

    /// Adds the entry of a found file.
    fn add_file(&mut self, spec: &mut Spec, base: &str, file: &Found) -> Result<()> {
        let mut entry = spec.entry.clone();
        let name = if spec.external {
            String::new()
        } else {
            escape_braces(&file.name)
        };
        entry.dest_name = if spec.dest_name.is_empty() {
            // The installer adds the names of external files.
            format!("{}{name}", spec.dest_dir)
        } else {
            entry.options |= FileOptions::CUSTOM_DEST_NAME;
            let dir = &name[..name.rfind('\\').map_or(0, |at| at + 1)];
            format!("{}{dir}{}", spec.dest_dir, spec.dest_name)
        };
        let source = path::join(base, &file.name);
        if spec.external {
            entry.source.clone_from(&file.name);
        } else {
            entry.location = Some(self.add_source(spec, &source, file.size)?);
        }

        let name = file.name.rsplit('\\').next().unwrap_or("");
        let name = if spec.dest_name.is_empty() {
            name
        } else {
            &spec.dest_name
        };
        check_unsafe(spec, name, &source)?;
        if spec.dest_dir == "{sys}\\"
            && entry.options.contains(FileOptions::IGNORE_VERSION)
            && !same_text(extension(name), ".scr")
        {
            self.warn(message!(FILES_IGNORE_VERSION_USED_UNSAFELY, name));
        }

        if spec.is_readme {
            let mut conditions = entry.conditions.clone();
            conditions.before_install.clear();
            conditions.after_install.clear();
            let run = Run {
                filename: entry.dest_name.clone(),
                conditions,
                options: RunOptions::SHELL_EXEC
                    | RunOptions::SKIP_IF_DOESNT_EXIST
                    | RunOptions::POST_INSTALL
                    | RunOptions::SKIP_IF_SILENT
                    | RunOptions::RUN_AS_ORIGINAL_USER,
                show_cmd: SW_SHOW_NORMAL,
                wait: RunWait::NoWait,
                ..Run::default()
            };
            self.setup.run.insert(0, run);
        }
        self.setup.files.push(entry);
        self.idle()
    }

    /// Finds or adds a file to compress, and returns its index.
    fn add_source(&mut self, spec: &mut Spec, source: &str, size: u64) -> Result<u32> {
        let key = source.to_lowercase();
        let existing = self
            .source_indexes
            .get(&key)
            .copied()
            .filter(|_| self.settings.merge_duplicate_files);
        let verification = &spec.entry.verification;
        let index = if let Some(index) = existing {
            let known = &mut self.sources[index as usize].verification;
            match (known.kind, verification.kind) {
                (VerificationKind::Hash, VerificationKind::Hash)
                    if known.hash != verification.hash =>
                {
                    abort!(FILES_VALUE_CONFLICT, "Hash")
                }
                (VerificationKind::IsSig, VerificationKind::IsSig)
                    if known.allowed_keys != verification.allowed_keys =>
                {
                    abort!(FILES_VALUE_CONFLICT, "ISSigAllowedKeys")
                }
                (VerificationKind::None, _) => known.clone_from(verification),
                (_, VerificationKind::None) => {}
                (old, new) if old != new => {
                    abort!(FILES_PARAM_FLAG_CONFLICT_SAME_SOURCE, "Hash", "issigverify")
                }
                _ => {}
            }
            index
        } else {
            let index = u32::try_from(self.sources.len()).map_err(|_| "Too many files")?;
            self.setup.header.compress_method = self.settings.method;
            let mut flags = LocationFlags::empty();
            flags.set(
                LocationFlags::CHUNK_COMPRESSED,
                self.settings.method != CompressMethod::Stored,
            );
            flags.set(
                LocationFlags::CHUNK_ENCRYPTED,
                self.settings.encryption != EncryptionUse::None,
            );
            self.setup.locations.push(Location {
                flags,
                ..Location::default()
            });
            self.sources.push(SourceFile {
                path: source.to_owned(),
                size,
                verification: verification.clone(),
                // Only the first file of an entry starts a new chunk.
                solid_break: self.settings.solid && std::mem::take(&mut spec.solid_break),
                ..SourceFile::default()
            });
            self.source_indexes.insert(key, index);
            index
        };

        let location = &mut self.setup.locations[index as usize];
        let known = &mut self.sources[index as usize];
        // One entry that wants neither has it so for all entries of the file.
        if spec.no_compression {
            location.flags.remove(LocationFlags::CHUNK_COMPRESSED);
        }
        if spec.no_encryption {
            location.flags.remove(LocationFlags::CHUNK_ENCRYPTED);
        }
        let conflict = |both: bool, first: &str, second: &str| -> Result<()> {
            if both {
                abort!(PARAM_ERROR_BAD_COMBO2_SAME_SOURCE, "Flags", first, second);
            }
            Ok(())
        };
        if spec.sign != Sign::None {
            conflict(
                known.sign != Sign::None && known.sign != spec.sign,
                known.sign.flag(),
                spec.sign.flag(),
            )?;
            known.sign = spec.sign;
        }
        if spec.time_stamp != TimeStamp::Keep {
            let differs =
                known.time_stamp != TimeStamp::Keep && known.time_stamp != spec.time_stamp;
            conflict(differs, known.time_stamp.flag(), spec.time_stamp.flag())?;
            known.time_stamp = spec.time_stamp;
        }
        known.compare_time_stamp |= spec.entry.options.contains(FileOptions::COMPARE_TIME_STAMP);
        let compares_none = known.time_stamp == TimeStamp::None && known.compare_time_stamp;
        conflict(compares_none, "notimestamp", "comparetimestamp")?;

        if !spec.entry.options.contains(FileOptions::IGNORE_VERSION)
            && !location.flags.contains(LocationFlags::VERSION_INFO_VALID)
            && !known.no_version
        {
            self.status(&message!(STATUS_FILES_VER_INFO, source))?;
            match file_version(&path::on_disk(source)) {
                Some(version) => {
                    let location = &mut self.setup.locations[index as usize];
                    location.file_version = version;
                    location.flags |= LocationFlags::VERSION_INFO_VALID;
                }
                None => self.sources[index as usize].no_version = true,
            }
        }
        Ok(index)
    }
}

impl Spec {
    fn read_flags(&mut self, values: &Values) -> Result<()> {
        let names: Vec<&str> = OPTIONS.iter().map(|(name, _)| *name).chain(FLAGS).collect();
        let mut list = values.get("Flags");
        while let Some(flag) = next_flag(&mut list, &names) {
            let Some(flag) = flag else {
                abort!(PARAM_UNKNOWN_FLAG2, "Flags")
            };
            if let Some((_, option)) = OPTIONS.get(flag) {
                self.entry.options |= *option;
                continue;
            }
            match names[flag] {
                "isreadme" => self.is_readme = true,
                "external" => self.external = true,
                "recursesubdirs" => self.recurse = true,
                "allowunsafefiles" => self.allow_unsafe = true,
                "sortfilesbyextension" => self.sort_by_extension = true,
                "sortfilesbyname" => self.sort_by_name = true,
                "noencryption" => self.no_encryption = true,
                "nocompression" => self.no_compression = true,
                "solidbreak" => self.solid_break = true,
                "32bit" => set_bitness(&mut self.entry.bitness, Bitness::Bit32)?,
                "64bit" => set_bitness(&mut self.entry.bitness, Bitness::Bit64)?,
                "sign" => self.set_sign(Sign::Yes)?,
                "signonce" => self.set_sign(Sign::Once)?,
                "signcheck" => self.set_sign(Sign::Check)?,
                "touch" => self.set_time_stamp(TimeStamp::Touch)?,
                "notimestamp" => self.set_time_stamp(TimeStamp::None)?,
                _ => self.entry.verification.kind = VerificationKind::IsSig,
            }
        }
        Ok(())
    }

    fn set_sign(&mut self, sign: Sign) -> Result<()> {
        exclude_both(
            self.sign != Sign::None && self.sign != sign,
            self.sign.flag(),
            sign.flag(),
        )?;
        self.sign = sign;
        Ok(())
    }

    fn set_time_stamp(&mut self, new: TimeStamp) -> Result<()> {
        let old = self.time_stamp;
        exclude_both(old != TimeStamp::Keep && old != new, old.flag(), new.flag())?;
        self.time_stamp = new;
        Ok(())
    }
}

/// Refuses files that must not, or must only, be in the system directory.
fn check_unsafe(spec: &Spec, name: &str, source: &str) -> Result<()> {
    const NOT_IN_SYSTEM: [&str; 14] = [
        "ADVAPI32.DLL",
        "COMCTL32.DLL",
        "COMDLG32.DLL",
        "GDI32.DLL",
        "KERNEL32.DLL",
        "MSCOREE.DLL",
        "RICHED32.DLL",
        "SHDOCVW.DLL",
        "SHELL32.DLL",
        "SHLWAPI.DLL",
        "URLMON.DLL",
        "USER32.DLL",
        "UXTHEME.DLL",
        "WININET.DLL",
    ];
    const ONLY_IN_SYSTEM: [&str; 6] = [
        "COMCAT.DLL",
        "MSVBVM50.DLL",
        "MSVBVM60.DLL",
        "OLEAUT32.DLL",
        "OLEPRO32.DLL",
        "STDOLE2.TLB",
    ];
    if spec.allow_unsafe {
        return Ok(());
    }
    if spec.dest_dir == "{sys}\\" {
        if !spec.external
            && same_text(extension(name), ".dll")
            && is_system_dir(path::directory(source))
        {
            abort!(FILES_SYSTEM_DIR_USED);
        }
        if !spec.external
            && same_text(name, "CTL3D32.DLL")
            && spec.entry.conditions.versions.min.win != iss::version::WindowsVersion::default()
            && std::fs::read(path::on_disk(source))
                .is_ok_and(|data| data.len() == 27136 && crc32fast::hash(&data) == 0x28a6_6c20)
        {
            abort!(
                FILES_UNSAFE_FILE,
                "CTL3D32.DLL, Windows NT-specific version"
            );
        }
        if let Some(name) = NOT_IN_SYSTEM
            .iter()
            .find(|unsafe_name| same_text(unsafe_name, name))
        {
            abort!(FILES_UNSAFE_FILE, name);
        }
    } else if spec
        .entry
        .options
        .intersects(FileOptions::REGISTER_SERVER | FileOptions::REGISTER_TYPE_LIB)
        && let Some(name) = ONLY_IN_SYSTEM
            .iter()
            .find(|unsafe_name| same_text(unsafe_name, name))
    {
        abort!(FILES_SYSTEM_DIR_NOT_USED, name);
    }
    Ok(())
}

/// Whether a directory is a system directory of the Windows that the compiler runs on.
fn is_system_dir(dir: &str) -> bool {
    let Some(windows) = std::env::var("SystemRoot").ok().filter(|_| cfg!(windows)) else {
        return false;
    };
    ["System32", "SysWOW64"]
        .iter()
        .any(|name| path::same(path::remove_separator(dir), &format!("{windows}\\{name}")))
}

/// The version number of a program, or `None` when it has none.
pub(crate) fn file_version(path: &Path) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let version = ispp::read_version_info(&mut file).ok()??.file_version?;
    Some(
        version
            .into_iter()
            .fold(0, |all, part| all << 16 | u64::from(part)),
    )
}

/// The extension of a file name, with its dot.
fn extension(name: &str) -> &str {
    name.rfind('.').map_or("", |at| &name[at..])
}

/// Joins texts with commas, and quotes those with a comma or quote in them.
fn join_delimited(texts: &[String]) -> String {
    let quote = |text: &String| {
        if text.contains([',', '"']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text.clone()
        }
    };
    texts.iter().map(quote).collect::<Vec<_>>().join(",")
}

/// A file that a search found.
#[derive(Debug, Eq, PartialEq)]
struct Found {
    /// The path from the directory of the search, with backslashes.
    name: String,
    size: u64,
}

struct Search<'a> {
    dir: &'a str,
    wildcard: &'a str,
    is_wildcard: bool,
    recurse: bool,
    create_all_dirs: bool,
    excludes: &'a [String],
    files: Vec<Found>,
    /// Directories in which nothing was found, which end with a backslash.
    dirs: Vec<String>,
}

impl Search<'_> {
    /// Searches a subdirectory, which is empty or ends with a backslash.
    fn run(&mut self, subdir: &str, idle: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let counts = (self.files.len(), self.dirs.len());
        let dir = path::on_disk(&format!("{}{subdir}", self.dir));
        if self.is_wildcard {
            for (name, metadata) in list(&dir) {
                if metadata.is_dir() || is_hidden(&metadata) || !matches_dos(&name, self.wildcard) {
                    continue;
                }
                self.add(format!("{subdir}{name}"), metadata.len());
                idle()?;
            }
        } else {
            // The name keeps the case that the script has.
            let name = format!("{subdir}{}", self.wildcard);
            let metadata = std::fs::metadata(path::on_disk(&format!("{}{name}", self.dir)));
            if let Some(metadata) = metadata.ok().filter(|metadata| !metadata.is_dir()) {
                self.add(name, metadata.len());
            }
            idle()?;
        }
        if self.recurse {
            for (name, metadata) in list(&dir) {
                let name = format!("{subdir}{name}");
                if metadata.is_dir() && !is_hidden(&metadata) && !is_excluded(&name, self.excludes)
                {
                    self.run(&format!("{name}\\"), idle)?;
                }
            }
        }
        if !subdir.is_empty()
            && self.create_all_dirs
            && counts == (self.files.len(), self.dirs.len())
        {
            self.dirs.push(subdir.to_owned());
        }
        Ok(())
    }

    fn add(&mut self, name: String, size: u64) {
        if !is_excluded(&name, self.excludes) {
            self.files.push(Found { name, size });
        }
    }
}

/// The files that match a path with wildcards in its name. Hidden files do not count.
pub(crate) fn matching_files(pattern: &str) -> Vec<String> {
    let (dir, wildcard) = path::split_name(pattern);
    list(&path::on_disk(dir))
        .into_iter()
        .filter(|(name, metadata)| {
            !metadata.is_dir() && !is_hidden(metadata) && matches_dos(name, wildcard)
        })
        .map(|(name, _)| format!("{dir}{name}"))
        .collect()
}

/// The content of a directory, in the order that NTFS has.
fn list(dir: &Path) -> Vec<(String, std::fs::Metadata)> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut entries: Vec<_> = entries
        .filter_map(|entry| {
            Some((
                entry.file_name().into_string().ok()?,
                std::fs::metadata(entry.path()).ok()?,
            ))
        })
        .collect();
    entries.sort_by_cached_key(|(name, _)| name.to_uppercase());
    entries
}

#[cfg(windows)]
fn is_hidden(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x2 != 0
}

/// Other systems have no such attribute, and a leading dot does not hide a file on Windows.
#[cfg(not(windows))]
fn is_hidden(_: &std::fs::Metadata) -> bool {
    false
}

/// Whether a file name matches a wildcard as the Windows API has it.
fn matches_dos(name: &str, pattern: &str) -> bool {
    fn matches(name: &[char], pattern: &[char]) -> bool {
        match pattern {
            [] => name.is_empty(),
            ['*', rest @ ..] => (0..=name.len()).any(|at| matches(&name[at..], rest)),
            // A question mark also matches nothing, before a dot and at the end.
            ['?', rest @ ..] => match name {
                [] | ['.', ..] => matches(name, rest),
                [_, name @ ..] => matches(name, rest),
            },
            // A dot before a wildcard, or at the end, also matches the end of a name.
            ['.', rest @ ..] if name.is_empty() => {
                matches!(rest, [] | ['*' | '?', ..]) && matches(name, rest)
            }
            [c, rest @ ..] => name.first() == Some(c) && matches(&name[1..], rest),
        }
    }
    if pattern == "*.*" {
        return true;
    }
    let chars = |text: &str| text.to_uppercase().chars().collect::<Vec<_>>();
    let (name, pattern) = (chars(name), chars(pattern));
    // `*.` stands for names without an extension.
    if let Some(front) = pattern.strip_suffix(&['*', '.']) {
        return !name.contains(&'.') && matches(&name, &[front, &['*']].concat());
    }
    matches(&name, &pattern)
}

/// What to sort files by: the extension and name when wanted, then the directory and the whole path.
fn sort_key(name: &str, by_extension: bool, by_name: bool) -> [Vec<u16>; 4] {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let upper = name.to_uppercase();
    let (dir, file) = upper.split_at(upper.rfind('\\').map_or(0, |at| at + 1));
    [
        if by_extension {
            units(extension(file))
        } else {
            Vec::new()
        },
        if by_name { units(file) } else { Vec::new() },
        // A directory comes before those whose names start with its name.
        units(&dir.replace('\\', "\u{1}")),
        units(&upper),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_wildcards_as_windows_does() {
        assert!(matches_dos("file", "*.*"));
        assert!(matches_dos("File.TXT", "*.txt"));
        assert!(matches_dos("a", "a???"));
        assert!(matches_dos("ab.c", "a??.c"));
        assert!(matches_dos("readme", "readme.*"));
        assert!(matches_dos("readme", "*."));
        assert!(!matches_dos("readme.txt", "*."));
        assert!(!matches_dos("readme", "readme.txt"));
        assert!(!matches_dos("abc", "??"));
    }

    #[test]
    fn excludes_paths() {
        let excludes = |list: &[&str]| list.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        assert!(is_excluded("Dir\\File.TMP", &excludes(&["*.tmp"])));
        assert!(is_excluded("a\\b\\c", &excludes(&["b\\c"])));
        assert!(!is_excluded("a\\b\\c", &excludes(&["\\b\\c"])));
        assert!(is_excluded("a\\b\\c", &excludes(&["\\a\\*"])));
        assert!(is_excluded("a\\b\\c", &excludes(&["\\a"])));
        assert!(!is_excluded("c", &excludes(&["b\\c"])));
    }

    #[test]
    fn sorts_directories_before_longer_names() {
        let mut names = ["ab\\b.a", "a\\c.b", "z.a", "a\\b.c"];
        names.sort_by_key(|name| sort_key(name, false, false));
        assert_eq!(names, ["z.a", "a\\b.c", "a\\c.b", "ab\\b.a"]);
        names.sort_by_key(|name| sort_key(name, true, false));
        assert_eq!(names, ["z.a", "ab\\b.a", "a\\c.b", "a\\b.c"]);
        names.sort_by_key(|name| sort_key(name, false, true));
        assert_eq!(names, ["ab\\b.a", "a\\b.c", "a\\c.b", "z.a"]);
    }
}
