// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The `[Setup]` section.

use std::io;

use iss::{
    color,
    number::{str_to_bool, str_to_int, str_to_int64, str_to_size},
    text::{join_comma_text, trim, unescape_braces},
    version::VersionData,
};
use setup_format::{
    crypto::EncryptionUse,
    model::{
        AlphaFormat, CompressMethod, DarkStyle, DirExistsWarning, DisablePage, Header,
        HeaderOptions, LanguageDetection, LightControlStyling, PrivilegesOverrides,
        PrivilegesRequired, ShowLanguageDialog, UninstallLogMode,
    },
};

use crate::{
    compiler::{
        CodeKind, Compiler, WINDOWS_7, is_below_windows_7, next_flag, same_text, wildcards,
    },
    error::{Result, abort, message},
    path,
    settings::{Architecture, ArchiveExtraction, Level, LzmaLevel, Touch},
};

/// Directives that are read, warned about and ignored.
const OBSOLETE: [&str; 12] = [
    "backcolor",
    "backcolor2",
    "backcolordirection",
    "backsolid",
    "showundisplayablelanguages",
    "uninstalliconfile",
    "uninstallstyle",
    "windowresizable",
    "windowshowcaption",
    "windowstartmaximized",
    "windowvisible",
    "wizardresizable",
];

/// The files that `DisablePrecompiledFileVerifications` names.
const PRECOMPILED_FILES: [&str; 8] = [
    "setup",
    "setupcustomstyle",
    "setupldr",
    "is7z",
    "isbunzip",
    "isunzlib",
    "islzma",
    "isunzstd",
];

impl Compiler<'_> {
    /// Sets the values that `[Setup]` directives have when the script does not set them.
    pub(crate) fn set_default_header(&mut self) {
        use HeaderOptions as O;
        let yes = || "yes".to_owned();
        self.setup.header = Header {
            versions: setup_format::model::VersionRange {
                min: VersionData {
                    nt: WINDOWS_7,
                    nt_service_pack: 0x100,
                    ..VersionData::default()
                },
                only_below: VersionData::default(),
            },
            options: O::DISABLE_STARTUP_PROMPT
                | O::CREATE_APP_DIR
                | O::ALWAYS_SHOW_COMPONENTS_LIST
                | O::FLAT_COMPONENTS_LIST
                | O::SHOW_COMPONENT_SIZES
                | O::UPDATE_UNINSTALL_LOG_APP_NAME
                | O::ALLOW_UNC_PATH
                | O::RESTART_IF_NEEDED_BY_RUN
                | O::ALLOW_CANCEL_DURING_INSTALL
                | O::WIZARD_IMAGE_STRETCH
                | O::APPEND_DEFAULT_DIR_NAME
                | O::APPEND_DEFAULT_GROUP_NAME
                | O::USE_PREVIOUS_LANGUAGE
                | O::CLOSE_APPLICATIONS
                | O::RESTART_APPLICATIONS
                | O::ALLOW_NETWORK_DRIVE
                | O::DISABLE_WELCOME_PAGE
                | O::USE_PREVIOUS_PRIVILEGES
                | O::WIZARD_KEEP_ASPECT_RATIO
                | O::REDIRECTION_GUARD,
            privileges_required: PrivilegesRequired::Admin,
            uninstall_files_dir: "{app}".to_owned(),
            default_user_info_name: "{sysuserinfoname}".to_owned(),
            default_user_info_org: "{sysuserinfoorg}".to_owned(),
            create_uninstall_reg_key: yes(),
            uninstallable: yes(),
            use_previous_app_dir: yes(),
            use_previous_group: yes(),
            use_previous_setup_type: yes(),
            use_previous_tasks: yes(),
            use_previous_user_info: yes(),
            changes_environment: "no".to_owned(),
            changes_associations: "no".to_owned(),
            close_applications_filter: "*.exe,*.dll,*.chm".to_owned(),
            wizard_size_percent_x: 120,
            wizard_size_percent_y: 120,
            wizard_image_opacity: 255,
            wizard_back_image_opacity: 255,
            wizard_back_color: color::NONE,
            wizard_back_color_dynamic_dark: color::NONE,
            slices_per_disk: 1,
            ..Header::default()
        };
    }

    /// Reads one directive of the `[Setup]` section.
    pub(crate) fn setup_directive(&mut self, line: &str) -> Result<()> {
        let Some((key, value)) = separate_directive(line)? else {
            return Ok(());
        };
        let lower = key.to_ascii_lowercase();
        // `SignTool` may be repeated.
        if lower != "signtool" && self.directives.contains_key(&lower) {
            abort!(ENTRY_ALREADY_SPECIFIED, "Setup", key);
        }
        let Some(valid) = self.apply_directive(&lower, key, value)? else {
            abort!(UNKNOWN_DIRECTIVE, "Setup", key)
        };
        if !valid {
            abort!(ENTRY_INVALID2, "Setup", key);
        }
        self.directives.insert(lower, self.position.clone());
        Ok(())
    }

    /// Applies a directive. Returns whether its value is valid, or `None` for a directive that does not exist.
    fn apply_directive(&mut self, lower: &str, key: &str, value: &str) -> Result<Option<bool>> {
        if let Some(option) = header_option(lower) {
            // `SignedUninstaller` is not even checked when signing is off.
            if lower == "signeduninstaller" && self.settings.no_signing {
                return Ok(Some(true));
            }
            let enabled = str_to_bool(value);
            self.setup.header.options.set(option, enabled == Some(true));
            return Ok(Some(enabled.is_some()));
        }
        if let Some(field) = header_text(&mut self.setup.header, lower) {
            let trims = matches!(lower, "appmutex" | "setupmutex");
            (if trims { trim(value) } else { value }).clone_into(field);
            let required = matches!(
                lower,
                "appid" | "appname" | "appvername" | "uninstallfilesdir"
            );
            return Ok(Some(!required || !value.is_empty()));
        }
        if OBSOLETE.contains(&lower) {
            self.warn(message!(ENTRY_OBSOLETE, "Setup", key));
            return Ok(Some(true));
        }
        if let Some(valid) = self.apply_flag_or_file(lower, value) {
            return Ok(Some(valid));
        }
        if let Some(valid) = self.apply_wizard_directive(lower, value) {
            return Ok(Some(valid));
        }
        if let Some(valid) = self.apply_compression_directive(lower, key, value)? {
            return Ok(Some(valid));
        }
        self.apply_other_directive(lower, key, value)
    }

    /// Directives that set one value of the compiler to a boolean or a text.
    fn apply_flag_or_file(&mut self, lower: &str, value: &str) -> Option<bool> {
        let s = &mut self.settings;
        let flag = match lower {
            "aslrcompatible" => &mut s.aslr_compatible,
            "depcompatible" => &mut s.dep_compatible,
            "terminalservicesaware" => &mut s.terminal_services_aware,
            "diskspanning" => &mut s.disk_spanning,
            "mergeduplicatefiles" => &mut s.merge_duplicate_files,
            "missingmessageswarning" => &mut s.warn_missing_messages,
            "missingrunonceidswarning" => &mut s.warn_missing_run_once_ids,
            "notrecognizedmessageswarning" => &mut s.warn_not_recognized_messages,
            "useduserareaswarning" => &mut s.warn_used_user_areas,
            "signtoolrunminimized" => &mut s.sign_run_minimized,
            "solidcompression" => &mut s.solid,
            "timestampsinutc" => &mut s.time_stamps_in_utc,
            "output" if s.fixed_output => return Some(true),
            "output" => &mut s.output,
            _ => {
                let info = &mut s.version_info;
                let (text, value) = match lower {
                    "infoafterfile" => (&mut s.info_after_file, value),
                    "infobeforefile" => (&mut s.info_before_file, value),
                    "licensefile" => (&mut s.license_file, value),
                    "outputbasefilename" if s.fixed_output_base_filename => return Some(true),
                    "outputbasefilename" => (&mut s.output_base_filename, value),
                    "outputdir" if s.fixed_output_dir => return Some(true),
                    "outputdir" => (&mut s.output_dir, value),
                    "outputmanifestfile" => (&mut s.output_manifest_file, value),
                    "password" => (&mut s.password, value),
                    "setupiconfile" => (&mut s.setup_icon_file, value),
                    "defaultdialogfontname" => (&mut s.default_dialog_font_name, trim(value)),
                    "versioninfocompany" => (&mut info.company, value),
                    "versioninfocopyright" => (&mut info.copyright, value),
                    "versioninfodescription" => (&mut info.description, value),
                    "versioninfooriginalfilename" => (&mut info.original_file_name, value),
                    "versioninfoproductname" => (&mut info.product_name, value),
                    "versioninfoproducttextversion" => (&mut info.product_text_version, value),
                    "versioninfotextversion" => (&mut info.text_version, value),
                    "wizardimagefile" => (&mut s.wizard.image, value),
                    "wizardsmallimagefile" => (&mut s.wizard.small_image, value),
                    "wizardbackimagefile" => (&mut s.wizard.back_image, value),
                    "wizardstylefile" => (&mut s.wizard.style, value),
                    "wizardimagefiledynamicdark" => (&mut s.wizard_dark.image, value),
                    "wizardsmallimagefiledynamicdark" => (&mut s.wizard_dark.small_image, value),
                    "wizardbackimagefiledynamicdark" => (&mut s.wizard_dark.back_image, value),
                    "wizardstylefiledynamicdark" => (&mut s.wizard_dark.style, value),
                    _ => return None,
                };
                value.clone_into(text);
                return Some(true);
            }
        };
        match str_to_bool(value) {
            Some(value) => *flag = value,
            None => return Some(false),
        }
        Some(true)
    }

    fn apply_wizard_directive(&mut self, lower: &str, value: &str) -> Option<bool> {
        let header = &mut self.setup.header;
        let color = match lower {
            "wizardbackcolor" => &mut header.wizard_back_color,
            "wizardbackcolordynamicdark" => &mut header.wizard_back_color_dynamic_dark,
            "wizardimagebackcolor" => &mut header.wizard_image_back_color,
            "wizardimagebackcolordynamicdark" => &mut header.wizard_image_back_color_dynamic_dark,
            "wizardsmallimagebackcolor" => &mut header.wizard_small_image_back_color,
            "wizardsmallimagebackcolordynamicdark" => {
                &mut header.wizard_small_image_back_color_dynamic_dark
            }
            "wizardbackimageopacity" | "wizardimageopacity" => {
                let opacity = in_range(value, 0, 255);
                let field = if lower == "wizardimageopacity" {
                    &mut header.wizard_image_opacity
                } else {
                    &mut header.wizard_back_image_opacity
                };
                *field = opacity.unwrap_or(0) as u8;
                return Some(opacity.is_some());
            }
            "wizardimagealphaformat" => {
                let format = choose(
                    value,
                    &[
                        ("none", AlphaFormat::Ignored),
                        ("defined", AlphaFormat::Defined),
                        ("premultiplied", AlphaFormat::Premultiplied),
                    ],
                );
                header.wizard_image_alpha_format = format.unwrap_or_default();
                return Some(format.is_some());
            }
            "wizardsizepercent" => {
                let (x, y) = value.split_once(',').unwrap_or((value, value));
                let (Some(x), Some(y)) = (in_range(x, 100, 150), in_range(y, 100, 150)) else {
                    return Some(false);
                };
                (header.wizard_size_percent_x, header.wizard_size_percent_y) = (x, y);
                return Some(true);
            }
            "wizardstyle" => return Some(self.apply_wizard_style(value).is_some()),
            _ => return None,
        };
        let parsed = color::parse(value);
        *color = parsed.unwrap_or(color::NONE);
        Some(parsed.is_some())
    }

    /// Applies `WizardStyle`, a list with at most one item of each group.
    fn apply_wizard_style(&mut self, value: &str) -> Option<()> {
        const STYLES: [&str; 14] = [
            "classic",
            "modern",
            "light",
            "dark",
            "dynamic",
            "excludelightbuttons",
            "excludelightcontrols",
            "hidebevels",
            "includetitlebar",
            "polar",
            "slate",
            "stellar",
            "windows11",
            "zircon",
        ];
        const GROUPS: [usize; 14] = [0, 0, 1, 1, 1, 2, 2, 3, 4, 5, 5, 5, 5, 5];
        let header = &mut self.setup.header;
        let mut seen = [false; 6];
        let mut list = value;
        while let Some(style) = next_flag(&mut list, &STYLES) {
            let style = style?;
            if std::mem::replace(&mut seen[GROUPS[style]], true) {
                return None;
            }
            match style {
                0 => header.options.remove(HeaderOptions::WIZARD_MODERN),
                1 => header.options.insert(HeaderOptions::WIZARD_MODERN),
                2 => header.wizard_dark_style = DarkStyle::Light,
                3 => header.wizard_dark_style = DarkStyle::Dark,
                4 => header.wizard_dark_style = DarkStyle::Dynamic,
                5 => header.wizard_light_control_styling = LightControlStyling::AllButButtons,
                6 => header.wizard_light_control_styling = LightControlStyling::OnlyRequired,
                7 => header.options.insert(HeaderOptions::WIZARD_BEVELS_HIDDEN),
                8 => header.options.insert(HeaderOptions::WIZARD_BORDER_STYLED),
                _ => self.settings.special_style = Some(STYLES[style]),
            }
        }
        Some(())
    }

    fn apply_compression_directive(
        &mut self,
        lower: &str,
        key: &str,
        value: &str,
    ) -> Result<Option<bool>> {
        let s = &mut self.settings;
        let valid = match lower {
            "compression" => {
                if s.no_compression {
                    return Ok(Some(true));
                }
                let parsed = parse_compression(value);
                if let Some((method, level)) = parsed {
                    (s.method, s.level) = (method, level);
                }
                parsed.is_some()
            }
            "internalcompresslevel" => {
                if s.no_compression {
                    return Ok(Some(true));
                }
                let value = trim(value);
                if value == "0" || same_text(value, "none") {
                    s.internal_level = None;
                    true
                } else {
                    s.internal_level = LzmaLevel::parse(value);
                    s.internal_level.is_some()
                }
            }
            "compressionthreads" => {
                if same_text(value, "auto") {
                    return Ok(Some(true));
                }
                let threads = in_range(value, 1, 64);
                // Two or more are the same as `auto`.
                s.single_thread |= threads == Some(1);
                threads.is_some()
            }
            "zstdnumthreads" => {
                let threads = in_range(value, -1, 64).filter(|threads| *threads != 0);
                s.zstd_threads = match threads {
                    Some(-1) => 1,
                    Some(1) | None => 0,
                    Some(threads) => threads as u32,
                };
                threads.is_some()
            }
            "lzmaalgorithm" => {
                s.lzma.fast_algorithm = in_range(value, 0, 1).map(|algorithm| algorithm == 0);
                s.lzma.fast_algorithm.is_some()
            }
            "lzmablocksize" => {
                s.lzma.block_size = in_range(value, 1024, 262_144).map(|size| size as u32 * 1024);
                s.lzma.block_size.is_some()
            }
            "lzmadictionarysize" => {
                s.lzma.dictionary_size =
                    in_range(value, 4, 15 << 18).map(|size| size as u32 * 1024);
                s.lzma.dictionary_size.is_some()
            }
            "lzmamatchfinder" => {
                s.lzma.binary_tree = choose(value, &[("BT", true), ("HC", false)]);
                s.lzma.binary_tree.is_some()
            }
            "lzmanumblockthreads" => {
                s.lzma.block_threads = in_range(value, 1, 256).map(|threads| threads as u32);
                s.lzma.block_threads.is_some()
            }
            "lzmanumfastbytes" => {
                s.lzma.fast_bytes = in_range(value, 5, 273).map(|bytes| bytes as u32);
                s.lzma.fast_bytes.is_some()
            }
            // As in the original's 64-bit compiler, compression has no process of its own.
            "lzmauseseparateprocess" => {
                self.warn(message!(ENTRY_OBSOLETE, "Setup", key));
                true
            }
            "dontmergeduplicatefiles" => {
                self.warn(message!(
                    ENTRY_SUPERSEDED2,
                    "Setup",
                    key,
                    "MergeDuplicateFiles"
                ));
                if self.has_directive("MergeDuplicateFiles") {
                    return Ok(Some(true));
                }
                let dont = str_to_bool(value);
                self.settings.merge_duplicate_files = dont != Some(true);
                dont.is_some()
            }
            "diskclustersize" => {
                let Some(size) = str_to_int(value) else {
                    return Ok(Some(false));
                };
                if !(1..=32768).contains(&size) {
                    abort!(DISK_CLUSTER_SIZE_INVALID);
                }
                s.disk_cluster_size = size as u64;
                true
            }
            "diskslicesize" => {
                const MIN: i64 = 262_144;
                const MAX: i64 = 9_223_372_036_800_000_000;
                let size = if same_text(value, "max") {
                    Some(MAX)
                } else {
                    str_to_int64(value)
                };
                let Some(size) = size else {
                    return Ok(Some(false));
                };
                if !(MIN..=MAX).contains(&size) {
                    abort!(DISK_SLICE_SIZE_INVALID, MIN, MAX);
                }
                s.disk_slice_size = size as u64;
                true
            }
            "reservebytes" => {
                let bytes = str_to_int(value).and_then(|bytes| u64::try_from(bytes).ok());
                s.reserve_bytes = bytes.unwrap_or(0);
                bytes.is_some()
            }
            "slicesperdisk" => {
                let slices = in_range(value, 1, 26);
                s.slices_per_disk = slices.unwrap_or(1) as u32;
                slices.is_some()
            }
            _ => return Ok(None),
        };
        Ok(Some(valid))
    }

    #[allow(clippy::too_many_lines, reason = "one arm for each directive")]
    fn apply_other_directive(
        &mut self,
        lower: &str,
        key: &str,
        value: &str,
    ) -> Result<Option<bool>> {
        let valid = match lower {
            "architecturesallowed" => {
                self.setup.header.architectures_allowed = self.architectures(key, value)?;
                true
            }
            "architecturesinstallin64bitmode" => {
                self.setup.header.architectures_install_in_64bit_mode =
                    self.architectures(key, value)?;
                true
            }
            "archiveextraction" => {
                let extraction = choose(
                    trim(value),
                    &[
                        ("auto", ArchiveExtraction::Auto),
                        ("basic", ArchiveExtraction::Basic),
                        ("enhanced/nopassword", ArchiveExtraction::EnhancedNoPassword),
                        ("enhanced", ArchiveExtraction::Enhanced),
                        ("full", ArchiveExtraction::Full),
                    ],
                );
                self.settings.archive_extraction = extraction.unwrap_or_default();
                extraction.is_some()
            }
            "closeapplications" => {
                let force = same_text(value, "force");
                let close = if force {
                    Some(true)
                } else {
                    str_to_bool(value)
                };
                let options = &mut self.setup.header.options;
                options.set(HeaderOptions::CLOSE_APPLICATIONS, close == Some(true));
                options.set(HeaderOptions::FORCE_CLOSE_APPLICATIONS, force);
                close.is_some()
            }
            "closeapplicationsfilter" | "closeapplicationsfilterexcludes" => {
                if value.is_empty() {
                    return Ok(Some(false));
                }
                let filter = wildcards(value, || message!(DIRECTIVE_PATTERN_TOO_LONG, key))?;
                let filter = join_comma_text(&filter);
                if lower == "closeapplicationsfilter" {
                    self.setup.header.close_applications_filter = filter;
                } else {
                    self.setup.header.close_applications_filter_excludes = filter;
                }
                true
            }
            "direxistswarning" => {
                let warning = auto_or_bool(
                    value,
                    DirExistsWarning::Auto,
                    DirExistsWarning::Yes,
                    DirExistsWarning::No,
                );
                self.setup.header.dir_exists_warning = warning.unwrap_or_default();
                warning.is_some()
            }
            "disabledirpage" | "disableprogramgrouppage" => {
                let disable =
                    auto_or_bool(value, DisablePage::Auto, DisablePage::Yes, DisablePage::No);
                let header = &mut self.setup.header;
                let field = if lower == "disabledirpage" {
                    &mut header.disable_dir_page
                } else {
                    &mut header.disable_program_group_page
                };
                *field = disable.unwrap_or_default();
                disable.is_some()
            }
            "disableprecompiledfileverifications" => {
                let mut list = value;
                let mut has_lzma = false;
                while let Some(file) = next_flag(&mut list, &PRECOMPILED_FILES) {
                    match file {
                        None => return Ok(Some(false)),
                        Some(file) => has_lzma |= PRECOMPILED_FILES[file] == "islzma",
                    }
                }
                if has_lzma {
                    self.warn(message!(ENTRY_OBSOLETE, "Setup", format!("{key}=islzma")));
                }
                true
            }
            "encryption" => {
                let usage = if same_text(value, "full") {
                    Some(EncryptionUse::Full)
                } else {
                    str_to_bool(value).map(|on| {
                        if on {
                            EncryptionUse::Files
                        } else {
                            EncryptionUse::None
                        }
                    })
                };
                self.settings.encryption = usage.unwrap_or_default();
                usage.is_some()
            }
            "encryptionkeyderivation" => {
                let value = value.to_ascii_lowercase();
                if value == "pbkdf2" {
                    return Ok(Some(true));
                }
                let iterations = value
                    .strip_prefix("pbkdf2/")
                    .and_then(|n| in_range(n, 1, i32::MAX));
                self.settings.encryption_iterations = iterations.unwrap_or(1) as u32;
                iterations.is_some()
            }
            "extradiskspacerequired" => {
                let size = str_to_size(value);
                self.setup.header.extra_disk_space_required = size.unwrap_or(0);
                size.is_some()
            }
            "uninstalldisplaysize" => {
                let size = str_to_size(value).filter(|size| *size != 0);
                self.setup.header.uninstall_display_size = size.unwrap_or(0);
                size.is_some()
            }
            "languagedetectionmethod" => {
                let method = choose(
                    value,
                    &[
                        ("uilanguage", LanguageDetection::UiLanguage),
                        ("locale", LanguageDetection::Locale),
                        ("none", LanguageDetection::None),
                    ],
                );
                self.setup.header.language_detection = method.unwrap_or_default();
                method.is_some()
            }
            "messagesfile" => abort!(MESSAGES_FILE_OBSOLETE),
            "minversion" => {
                let Some(version) = VersionData::parse(value) else {
                    return Ok(Some(false));
                };
                if version.win != Default::default() {
                    abort!(MIN_VERSION_WIN_MUST_BE_ZERO);
                }
                if version.nt < WINDOWS_7 {
                    abort!(MIN_VERSION_NT_TOO_LOW, "6.1");
                }
                self.setup.header.versions.min = version;
                true
            }
            "onlybelowversion" => {
                let Some(version) = VersionData::parse(value) else {
                    return Ok(Some(false));
                };
                if is_below_windows_7(version.nt) {
                    abort!(ONLY_BELOW_VERSION_NT_TOO_LOW, "6.1");
                }
                self.setup.header.versions.only_below = version;
                true
            }
            "privilegesrequired" => {
                let privileges = choose(
                    value,
                    &[
                        ("none", PrivilegesRequired::None),
                        ("admin", PrivilegesRequired::Admin),
                        ("lowest", PrivilegesRequired::Lowest),
                    ],
                );
                self.setup.header.privileges_required = privileges.unwrap_or_default();
                privileges.is_some()
            }
            "privilegesrequiredoverridesallowed" => {
                let mut overrides = PrivilegesOverrides::empty();
                let mut list = value;
                while let Some(flag) = next_flag(&mut list, &["commandline", "dialog"]) {
                    match flag {
                        Some(0) => overrides |= PrivilegesOverrides::COMMAND_LINE,
                        Some(_) => overrides = PrivilegesOverrides::all(),
                        None => return Ok(Some(false)),
                    }
                }
                self.setup.header.privileges_overrides = overrides;
                true
            }
            "setuparchitecture" => {
                let architecture = choose(
                    value,
                    &[("x64", Architecture::X64), ("x86", Architecture::X86)],
                );
                self.settings.architecture = architecture.unwrap_or_default();
                architecture.is_some()
            }
            "usesetupldr" => {
                let loader = choose(
                    value,
                    &[("x64", Architecture::X64), ("x86", Architecture::X86)],
                );
                let enabled = if loader.is_some() {
                    Some(true)
                } else {
                    str_to_bool(value)
                };
                self.settings.loader_architecture =
                    (enabled == Some(true)).then_some(loader.unwrap_or(Architecture::X86));
                enabled.is_some()
            }
            "showlanguagedialog" => {
                let show = auto_or_bool(
                    value,
                    ShowLanguageDialog::Auto,
                    ShowLanguageDialog::Yes,
                    ShowLanguageDialog::No,
                );
                self.setup.header.show_language_dialog = show.unwrap_or_default();
                show.is_some()
            }
            "uninstalllogmode" => {
                let mode = choose(
                    value,
                    &[
                        ("append", UninstallLogMode::Append),
                        ("new", UninstallLogMode::New),
                        ("overwrite", UninstallLogMode::Overwrite),
                    ],
                );
                self.setup.header.uninstall_log_mode = mode.unwrap_or_default();
                mode.is_some()
            }
            "signeduninstallerdir" => {
                value.clone_into(&mut self.settings.signed_uninstaller_dir);
                !value.is_empty()
            }
            "signtool" => {
                if self.settings.no_signing {
                    return Ok(Some(true));
                }
                let (name, parameters) = value.split_once(' ').unwrap_or((value, ""));
                self.settings
                    .sign_with
                    .push((name.to_owned(), parameters.to_owned()));
                self.settings
                    .sign_tools
                    .iter()
                    .any(|tool| tool.name == name)
            }
            "signtoolminimumtimebetween" | "signtoolretrycount" | "signtoolretrydelay" => {
                let s = &mut self.settings;
                let number = in_range(value, 0, i32::MAX);
                let field = match lower {
                    "signtoolretrycount" => &mut s.sign_retry_count,
                    "signtoolretrydelay" => &mut s.sign_retry_delay,
                    _ => &mut s.sign_minimum_time_between,
                };
                *field = number.unwrap_or(0) as u32;
                number.is_some()
            }
            "sourcedir" => {
                if value.is_empty() {
                    return Ok(Some(false));
                }
                self.settings.source_dir =
                    self.in_dir(value, &self.settings.original_source_dir, false)?;
                true
            }
            "timestamprounding" => {
                let seconds = in_range(value, 0, 60);
                self.settings.time_stamp_rounding = seconds.unwrap_or(0) as u32;
                seconds.is_some()
            }
            "touchdate" => {
                let touch = parse_touch(value, parse_date);
                self.settings.touch_date = touch.unwrap_or_default();
                touch.is_some()
            }
            "touchtime" => {
                let touch = parse_touch(value, parse_time);
                self.settings.touch_time = touch.unwrap_or_default();
                touch.is_some()
            }
            "versioninfoversion" | "versioninfoproductversion" => {
                let info = &mut self.settings.version_info;
                let version = parse_file_version(value);
                let (number, text) = if lower == "versioninfoversion" {
                    (&mut info.version, &mut info.version_text)
                } else {
                    (&mut info.product_version, &mut info.product_version_text)
                };
                *number = version.unwrap_or(0);
                value.clone_into(text);
                version.is_some()
            }
            _ => return Ok(None),
        };
        Ok(Some(valid))
    }

    /// Checks the directives together, once all have been read, and fills in those that depend on others.
    #[allow(
        clippy::too_many_lines,
        reason = "the checks report the first problem in a fixed order"
    )]
    pub(crate) fn verify_setup_section(&mut self) -> Result<()> {
        if self.settings.method == CompressMethod::Zstd
            && self.settings.zstd_threads != 0
            && matches!(self.settings.level, Level::Number(level) if level > 20)
        {
            self.at_directive("ZstdNumThreads");
            abort!(MUST_NOT_USE_ZSTD_NUM_THREADS);
        }
        if !self.has_directive("UseSetupLdr") {
            self.settings.loader_architecture = Some(self.settings.architecture);
        }
        let default_architecture = match self.settings.architecture {
            Architecture::X86 => {
                if self
                    .settings
                    .lzma
                    .dictionary_size
                    .is_some_and(|size| size > 1 << 30)
                {
                    self.at_directive("LZMADictionarySize");
                    abort!(ENTRY_INVALID2, "Setup", "LZMADictionarySize");
                }
                "x86compatible"
            }
            Architecture::X64 => {
                if !self.has_directive("ArchitecturesInstallIn64BitMode") {
                    self.setup.header.architectures_install_in_64bit_mode =
                        "x64compatible".to_owned();
                }
                "x64compatible"
            }
        };
        if !self.has_directive("ArchitecturesAllowed") {
            self.setup.header.architectures_allowed = default_architecture.to_owned();
        }
        if !self.has_directive("AppName") {
            abort!(ENTRY_MISSING2, "Setup", "AppName");
        }
        if self.setup.header.app_ver_name.is_empty() && self.setup.header.app_version.is_empty() {
            abort!(APP_VERSION_OR_APP_VER_NAME_REQUIRED);
        }

        let app_name_has_constants = self.check_text("AppName")?;
        if app_name_has_constants {
            self.setup.header.options |= HeaderOptions::APP_NAME_HAS_CONSTS;
            if !self
                .setup
                .header
                .options
                .contains(HeaderOptions::DISABLE_STARTUP_PROMPT)
            {
                self.at_directive("DisableStartupPrompt");
                abort!(MUST_USE_DISABLE_STARTUP_PROMPT);
            }
        }
        if self.setup.header.app_id.is_empty() {
            self.setup.header.app_id = self.setup.header.app_name.clone();
        }
        if self.check_text("AppId")? {
            let header = &self.setup.header;
            if header
                .options
                .contains(HeaderOptions::USE_PREVIOUS_LANGUAGE)
            {
                self.at_directive("UsePreviousLanguage");
                abort!(MUST_NOT_USE_PREVIOUS_LANGUAGE);
            }
            if header
                .privileges_overrides
                .contains(PrivilegesOverrides::DIALOG)
                && header
                    .options
                    .contains(HeaderOptions::USE_PREVIOUS_PRIVILEGES)
            {
                self.at_directive("UsePreviousPrivileges");
                abort!(MUST_NOT_USE_PREVIOUS_PRIVILEGES);
            }
        }
        for name in ["AppVerName", "AppComments", "AppContact"] {
            self.check_text(name)?;
        }
        let copyright_has_constants = self.check_text("AppCopyright")?;
        self.check_text("AppModifyPath")?;
        let publisher_has_constants = self.check_text("AppPublisher")?;
        for name in [
            "AppPublisherURL",
            "AppReadmeFile",
            "AppSupportPhone",
            "AppSupportURL",
            "AppUpdatesURL",
        ] {
            self.check_text(name)?;
        }
        let version_has_constants = self.check_text("AppVersion")?;
        self.check_text("AppMutex")?;
        self.check_text("SetupMutex")?;
        self.check_text("DefaultDirName")?;
        if self.setup.header.default_dir_name.is_empty() {
            if self
                .setup
                .header
                .options
                .contains(HeaderOptions::CREATE_APP_DIR)
            {
                abort!(ENTRY_MISSING2, "Setup", "DefaultDirName");
            }
            self.setup.header.default_dir_name = "?ERROR?".to_owned();
        }
        self.check_text("DefaultGroupName")?;
        if self.setup.header.default_group_name.is_empty() {
            self.setup.header.default_group_name = "(Default)".to_owned();
        }
        for name in [
            "UninstallDisplayName",
            "UninstallDisplayIcon",
            "UninstallFilesDir",
            "DefaultUserInfoName",
            "DefaultUserInfoOrg",
            "DefaultUserInfoSerial",
        ] {
            self.check_text(name)?;
        }

        let s = &mut self.settings;
        if !s.disk_spanning {
            // Windows cannot run a program of 4 GB or more.
            s.disk_slice_size = 4_200_000_000;
            s.disk_cluster_size = 1;
            s.slices_per_disk = 1;
            s.reserve_bytes = 0;
        }
        self.setup.header.slices_per_disk = s.slices_per_disk;

        self.derive_version_info(
            app_name_has_constants,
            publisher_has_constants,
            copyright_has_constants,
            version_has_constants,
        );

        if self.settings.encryption != EncryptionUse::None && self.settings.password.is_empty() {
            self.at_directive("Encryption");
            abort!(ENTRY_MISSING2, "Setup", "Password");
        }
        let signs = !self.settings.sign_with.is_empty();
        if signs && !self.has_directive("SignedUninstaller") {
            self.setup.header.options |= HeaderOptions::SIGNED_UNINSTALLER;
        }
        if self.settings.loader_architecture.is_none()
            && (signs
                || self
                    .setup
                    .header
                    .options
                    .contains(HeaderOptions::SIGNED_UNINSTALLER))
        {
            self.at_directive("UseSetupLdr");
            abort!(NO_SETUP_LDR_SIGN_ERROR);
        }
        for name in [
            "CreateUninstallRegKey",
            "Uninstallable",
            "UsePreviousAppDir",
            "UsePreviousGroup",
            "UsePreviousSetupType",
            "UsePreviousTasks",
            "UsePreviousUserInfo",
            "ChangesEnvironment",
            "ChangesAssociations",
        ] {
            self.at_directive(name);
            let value = self.header_text(name);
            self.check_code(name, &value, CodeKind::DirectiveCheck)?;
        }

        self.verify_output_names()?;
        if self
            .setup
            .header
            .options
            .contains(HeaderOptions::ALWAYS_USE_PERSONAL_GROUP)
        {
            self.use_user_area("AlwaysUsePersonalGroup");
        }
        self.verify_wizard_style()?;
        let min = self.setup.header.versions.min;
        if (min.nt.major, min.nt.minor) == (6, 1) && min.nt_service_pack < 0x100 {
            self.warn(message!(MIN_VERSION_RECOMMENDATION, "6.1", "6.1sp1"));
        }
        self.at_no_line();
        Ok(())
    }

    fn header_text(&mut self, name: &str) -> String {
        header_text(&mut self.setup.header, &name.to_ascii_lowercase())
            .map(|text| text.clone())
            .unwrap_or_default()
    }

    /// Checks the constants of a directive's text, and returns whether it has any.
    fn check_text(&mut self, name: &str) -> Result<bool> {
        // The default of `AppId` is `AppName`, whose line stays the current one.
        if name != "AppId" || self.has_directive(name) {
            self.at_directive(name);
        }
        let text = self.header_text(name);
        self.check_constants(&text, Default::default())
    }

    /// Fills in the version information that the script does not set.
    fn derive_version_info(&mut self, name: bool, publisher: bool, copyright: bool, version: bool) {
        let app_name = unescape_braces(&self.setup.header.app_name);
        let defaults = [
            (
                "VersionInfoDescription",
                "AppName",
                name,
                format!("{app_name} Setup"),
            ),
            (
                "VersionInfoCompany",
                "AppPublisher",
                publisher,
                unescape_braces(&self.setup.header.app_publisher),
            ),
            (
                "VersionInfoCopyright",
                "AppCopyright",
                copyright,
                unescape_braces(&self.setup.header.app_copyright),
            ),
            ("VersionInfoProductName", "AppName", name, app_name),
        ];
        for (at, (directive, source, has_constants, value)) in defaults.into_iter().enumerate() {
            if at == 3 && !self.has_directive("VersionInfoTextVersion") {
                self.settings.version_info.text_version =
                    self.settings.version_info.version_text.clone();
            }
            if self.has_directive(directive) {
                continue;
            }
            if has_constants {
                self.warn(message!(DIRECTIVE_NOT_USING_DEFAULT, directive, source));
                continue;
            }
            let info = &mut self.settings.version_info;
            *match at {
                0 => &mut info.description,
                1 => &mut info.company,
                2 => &mut info.copyright,
                _ => &mut info.product_name,
            } = value;
        }
        let has_product_version = !self.settings.version_info.product_version_text.is_empty();
        if !has_product_version {
            self.settings.version_info.product_version = self.settings.version_info.version;
        }
        if self.has_directive("VersionInfoProductTextVersion") {
            return;
        }
        let info = &mut self.settings.version_info;
        if has_product_version {
            info.product_text_version = info.product_version_text.clone();
            return;
        }
        info.product_text_version = info.text_version.clone();
        if self.setup.header.app_version.is_empty() {
            return;
        }
        if version {
            self.warn(message!(
                DIRECTIVE_NOT_USING_PREFERRED_DEFAULT,
                "VersionInfoProductTextVersion",
                "VersionInfoTextVersion",
                "AppVersion"
            ));
        } else {
            info.product_text_version = unescape_braces(&self.setup.header.app_version);
        }
    }

    fn verify_output_names(&mut self) -> Result<()> {
        const BAD_IN_PATH: [char; 7] = ['/', '*', '?', '"', '<', '>', '|'];
        let output = self.settings.output;
        if output && self.settings.output_dir.is_empty() {
            self.at_directive("OutputDir");
            abort!(ENTRY_INVALID2, "Setup", "OutputDir");
        }
        let base = &self.settings.output_base_filename;
        if output && base.is_empty() || base.contains(BAD_IN_PATH) || base.contains([':', '\\']) {
            self.at_directive("OutputBaseFilename");
            abort!(ENTRY_INVALID2, "Setup", "OutputBaseFileName");
        }
        if base == "setup" {
            self.warn(message!(OUTPUT_BASE_FILE_NAME_SETUP));
        }
        let manifest = &self.settings.output_manifest_file;
        let is_bad = |c: char| BAD_IN_PATH.contains(&c) && (cfg!(windows) || c != '/');
        if self.has_directive("OutputManifestFile")
            && (output && manifest.is_empty() || manifest.contains(is_bad))
        {
            self.at_directive("OutputManifestFile");
            abort!(ENTRY_INVALID2, "Setup", "OutputManifestFile");
        }
        Ok(())
    }

    fn verify_wizard_style(&mut self) -> Result<()> {
        for (color_name, dark) in [
            ("WizardBackColor", false),
            ("WizardBackColorDynamicDark", true),
        ] {
            let has_color = self.has_directive(color_name);
            let (files, header) = (&self.settings, &mut self.setup.header);
            let (image, color) = if dark {
                (
                    &files.wizard_dark.back_image,
                    &mut header.wizard_back_color_dynamic_dark,
                )
            } else {
                (&files.wizard.back_image, &mut header.wizard_back_color)
            };
            if image.is_empty() {
                if *color == color::WINDOW {
                    *color = color::NONE;
                }
            } else if !has_color {
                *color = color::WINDOW;
            } else if *color == color::NONE {
                self.at_directive(color_name);
                abort!(ENTRY_INVALID2, "Setup", color_name);
            }
        }
        let has_back_image = self.has_directive("WizardBackImageFile");
        let (s, header) = (&mut self.settings, &mut self.setup.header);
        let has_back_color = header.wizard_back_color != color::NONE
            || header.wizard_back_color_dynamic_dark != color::NONE;
        if has_back_color && s.special_style.is_none() && s.wizard.style.is_empty() {
            s.special_style = Some("windows11");
            header.wizard_light_control_styling = LightControlStyling::OnlyRequired;
            header.options.set(
                HeaderOptions::WIZARD_BEVELS_HIDDEN,
                has_back_image || header.options.contains(HeaderOptions::WIZARD_BEVELS_HIDDEN),
            );
        }
        if let Some(style) = s.special_style {
            for file in [&mut s.wizard.style, &mut s.wizard_dark.style] {
                if file.is_empty() {
                    *file = format!("builtin:{style}");
                }
            }
        }
        if header.wizard_dark_style != DarkStyle::Dynamic {
            s.wizard_dark.style.clear();
        }
        Ok(())
    }

    /// Makes the directories absolute, and creates those that are written to.
    pub(crate) fn prepare_directories(&mut self) -> Result<()> {
        self.settings.source_dir = path::add_separator(&path::expand(&self.settings.source_dir));
        if !self.settings.fixed_output_dir {
            self.settings.output_dir = self.in_source_dir(&self.settings.output_dir)?;
        }
        self.at_directive("OutputDir");
        self.settings.output_dir = self
            .create_output_dir(&self.settings.output_dir.clone(), |dir| {
                message!(STATUS_CREATING_OUTPUT_DIR, dir)
            })?;
        self.at_no_line();
        self.settings.signed_uninstaller_dir = if self.settings.signed_uninstaller_dir.is_empty() {
            self.settings.output_dir.clone()
        } else {
            let dir = self.in_source_dir(&self.settings.signed_uninstaller_dir)?;
            self.create_output_dir(&dir, |dir| {
                message!(STATUS_CREATING_SIGNED_UNINSTALLER_DIR, dir)
            })?
        };
        Ok(())
    }

    fn create_output_dir(&mut self, dir: &str, status: impl Fn(&str) -> String) -> Result<String> {
        let dir = path::expand(dir);
        let dir = path::remove_separator(&dir);
        let on_disk = path::on_disk(dir);
        if dir.is_empty() || !on_disk.is_dir() {
            self.status(&status(dir))?;
            create_dirs(&on_disk)?;
        }
        Ok(path::add_separator(dir))
    }
}

/// Creates a directory and those that it is in. The messages are those of the original's `MkDir`, which only has texts
/// for some of the errors.
fn create_dirs(dir: &std::path::Path) -> Result<()> {
    // The root has no parent, and neither has an empty path.
    let Some(parent) = dir.parent().filter(|_| !dir.is_dir()) else {
        return Ok(());
    };
    create_dirs(parent)?;
    std::fs::create_dir(dir).map_err(|error| {
        match (error.kind(), error.raw_os_error()) {
            (io::ErrorKind::AlreadyExists, _) => "I/O error 183.".to_owned(),
            (io::ErrorKind::PermissionDenied, _) => "File access denied.".to_owned(),
            (io::ErrorKind::NotFound, _) => "File not found.".to_owned(),
            (_, Some(code)) if cfg!(windows) => format!("I/O error {code}."),
            _ => ispp::system_message(&error),
        }
        .into()
    })
}

/// Splits a directive into its name and value. A blank line has none.
///
/// Quotes around the value are removed, but quotes in it need not be doubled.
pub(crate) fn separate_directive(line: &str) -> Result<Option<(&str, &str)>> {
    let line = trim(line);
    if line.is_empty() {
        return Ok(None);
    }
    let (name, value) = match line.split_once('=') {
        Some((name, value)) => (trim(name), Some(trim(value))),
        None => (line, None),
    };
    if name.is_empty() {
        abort!(DIRECTIVE_NAME_MISSING);
    }
    let Some(value) = value else {
        abort!(DIRECTIVE_HAS_NO_VALUE, name)
    };
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    Ok(Some((name, value)))
}

/// The option that a yes-or-no directive sets.
fn header_option(lower: &str) -> Option<HeaderOptions> {
    use HeaderOptions as O;
    Some(match lower {
        "allowcancelduringinstall" => O::ALLOW_CANCEL_DURING_INSTALL,
        "allownetworkdrive" => O::ALLOW_NETWORK_DRIVE,
        "allownoicons" => O::ALLOW_NO_ICONS,
        "allowrootdirectory" => O::ALLOW_ROOT_DIRECTORY,
        "allowuncpath" => O::ALLOW_UNC_PATH,
        "alwaysrestart" => O::ALWAYS_RESTART,
        "alwaysusepersonalgroup" => O::ALWAYS_USE_PERSONAL_GROUP,
        "alwaysshowcomponentslist" => O::ALWAYS_SHOW_COMPONENTS_LIST,
        "alwaysshowdironreadypage" => O::ALWAYS_SHOW_DIR_ON_READY_PAGE,
        "alwaysshowgrouponreadypage" => O::ALWAYS_SHOW_GROUP_ON_READY_PAGE,
        "appenddefaultdirname" => O::APPEND_DEFAULT_DIR_NAME,
        "appenddefaultgroupname" => O::APPEND_DEFAULT_GROUP_NAME,
        "createappdir" => O::CREATE_APP_DIR,
        "disablefinishedpage" => O::DISABLE_FINISHED_PAGE,
        "disablereadymemo" => O::DISABLE_READY_MEMO,
        "disablereadypage" => O::DISABLE_READY_PAGE,
        "disablestartupprompt" => O::DISABLE_STARTUP_PROMPT,
        "disablewelcomepage" => O::DISABLE_WELCOME_PAGE,
        "enabledirdoesntexistwarning" => O::ENABLE_DIR_DOESNT_EXIST_WARNING,
        "flatcomponentslist" => O::FLAT_COMPONENTS_LIST,
        "redirectionguard" => O::REDIRECTION_GUARD,
        "restartapplications" => O::RESTART_APPLICATIONS,
        "restartifneededbyrun" => O::RESTART_IF_NEEDED_BY_RUN,
        "setuplogging" => O::SETUP_LOGGING,
        "showcomponentsizes" => O::SHOW_COMPONENT_SIZES,
        "showtaskstreelines" => O::SHOW_TASKS_TREE_LINES,
        "signeduninstaller" => O::SIGNED_UNINSTALLER,
        "uninstalllogging" => O::UNINSTALL_LOGGING,
        "uninstallrestartcomputer" => O::UNINSTALL_RESTART_COMPUTER,
        "updateuninstalllogappname" => O::UPDATE_UNINSTALL_LOG_APP_NAME,
        "usepreviouslanguage" => O::USE_PREVIOUS_LANGUAGE,
        "usepreviousprivileges" => O::USE_PREVIOUS_PRIVILEGES,
        "userinfopage" => O::USER_INFO_PAGE,
        "wizardimagestretch" => O::WIZARD_IMAGE_STRETCH,
        "wizardkeepaspectratio" => O::WIZARD_KEEP_ASPECT_RATIO,
        _ => return None,
    })
}

/// The text of the header that a directive sets.
fn header_text<'a>(header: &'a mut Header, lower: &str) -> Option<&'a mut String> {
    Some(match lower {
        "appcopyright" => &mut header.app_copyright,
        "appcomments" => &mut header.app_comments,
        "appcontact" => &mut header.app_contact,
        "appid" => &mut header.app_id,
        "appmodifypath" => &mut header.app_modify_path,
        "appmutex" => &mut header.app_mutex,
        "appname" => &mut header.app_name,
        "apppublisher" => &mut header.app_publisher,
        "apppublisherurl" => &mut header.app_publisher_url,
        "appreadmefile" => &mut header.app_readme_file,
        "appsupportphone" => &mut header.app_support_phone,
        "appsupporturl" => &mut header.app_support_url,
        "appupdatesurl" => &mut header.app_updates_url,
        "appvername" => &mut header.app_ver_name,
        "appversion" => &mut header.app_version,
        "changesassociations" => &mut header.changes_associations,
        "changesenvironment" => &mut header.changes_environment,
        "createuninstallregkey" => &mut header.create_uninstall_reg_key,
        "defaultdirname" => &mut header.default_dir_name,
        "defaultgroupname" => &mut header.default_group_name,
        "defaultuserinfoname" => &mut header.default_user_info_name,
        "defaultuserinfoorg" => &mut header.default_user_info_org,
        "defaultuserinfoserial" => &mut header.default_user_info_serial,
        "setupmutex" => &mut header.setup_mutex,
        "uninstallable" => &mut header.uninstallable,
        "uninstalldisplayicon" => &mut header.uninstall_display_icon,
        "uninstalldisplayname" => &mut header.uninstall_display_name,
        "uninstallfilesdir" => &mut header.uninstall_files_dir,
        "usepreviousappdir" => &mut header.use_previous_app_dir,
        "usepreviousgroup" => &mut header.use_previous_group,
        "useprevioussetuptype" => &mut header.use_previous_setup_type,
        "useprevioustasks" => &mut header.use_previous_tasks,
        "useprevioususerinfo" => &mut header.use_previous_user_info,
        _ => return None,
    })
}

fn choose<T: Copy>(value: &str, choices: &[(&str, T)]) -> Option<T> {
    choices
        .iter()
        .find(|(name, _)| same_text(name, value))
        .map(|(_, choice)| *choice)
}

fn auto_or_bool<T>(value: &str, auto: T, yes: T, no: T) -> Option<T> {
    if same_text(value, "auto") {
        return Some(auto);
    }
    str_to_bool(value).map(|value| if value { yes } else { no })
}

fn in_range(value: &str, min: i32, max: i32) -> Option<i32> {
    str_to_int(value).filter(|number| (min..=max).contains(number))
}

fn parse_compression(value: &str) -> Option<(CompressMethod, Level)> {
    let value = trim(value).to_ascii_lowercase();
    if value == "none" {
        return Some((CompressMethod::Stored, Level::Number(0)));
    }
    let (method, level) = value
        .split_once('/')
        .map_or((value.as_str(), None), |(method, level)| {
            (method, Some(level))
        });
    let number = |default, max| match level {
        Some(level) => in_range(level, 1, max).map(Level::Number),
        None => Some(Level::Number(default)),
    };
    let lzma = || match level {
        Some(level) => LzmaLevel::parse(level).map(Level::Lzma),
        None => Some(Level::Lzma(LzmaLevel::Max)),
    };
    Some(match method {
        "zip" => (CompressMethod::Zip, number(7, 9)?),
        "bzip" => (CompressMethod::Bzip, number(9, 9)?),
        "lzma" => (CompressMethod::Lzma, lzma()?),
        "lzma2" => (CompressMethod::Lzma2, lzma()?),
        "zstd" => (CompressMethod::Zstd, number(19, 22)?),
        _ => return None,
    })
}

fn parse_touch(value: &str, explicit: fn(&str) -> Option<Touch>) -> Option<Touch> {
    choose(value, &[("current", Touch::Current), ("none", Touch::None)]).or_else(|| explicit(value))
}

/// Reads a number of one to four digits.
fn digits(text: &str) -> Option<u16> {
    let valid = (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    if valid { text.parse().ok() } else { None }
}

fn parse_date(value: &str) -> Option<Touch> {
    let parts: Vec<u16> = value.split('-').map(digits).collect::<Option<_>>()?;
    let [year, month, day] = parts[..] else {
        return None;
    };
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u16::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1980..=2107).contains(&year) && (1..=days).contains(&day))
        .then_some(Touch::Explicit(year, month, day))
}

fn parse_time(value: &str) -> Option<Touch> {
    let parts: Vec<u16> = value.split(':').map(digits).collect::<Option<_>>()?;
    let (hour, minute, second) = match parts[..] {
        [hour, minute] => (hour, minute, 0),
        [hour, minute, second] => (hour, minute, second),
        _ => return None,
    };
    (hour <= 23 && minute <= 59 && second <= 59).then_some(Touch::Explicit(hour, minute, second))
}

/// Reads a file version of up to four numbers, with the first in the highest bits.
pub(crate) fn parse_file_version(text: &str) -> Option<u64> {
    let mut rest = text;
    let mut version = 0;
    for _ in 0..4 {
        let mut number = 0;
        if !trim(rest).is_empty() {
            let (first, more) = rest.split_once('.').unwrap_or((rest, ""));
            number = str_to_int(trim(first)).and_then(|number| u16::try_from(number).ok())?;
            rest = more;
        }
        version = version << 16 | u64::from(number);
    }
    Some(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compiler::Host, error::Failure, settings::Settings};

    struct Quiet;

    impl Host for Quiet {
        fn status(&mut self, _: &str, _: bool) -> bool {
            true
        }
    }

    fn read<T>(lines: &[&str], check: impl FnOnce(&mut Compiler<'_>, Result<()>) -> T) -> T {
        let mut host = Quiet;
        let mut compiler = Compiler::new(&mut host, Settings::default());
        let result = lines
            .iter()
            .try_for_each(|line| compiler.setup_directive(line));
        let result = result.and_then(|()| compiler.verify_setup_section());
        check(&mut compiler, result)
    }

    const BASE: [&str; 3] = [
        "AppName=My App",
        "AppVersion=1.5",
        "DefaultDirName={autopf}\\My App",
    ];

    fn error(line: &str) -> String {
        read(&[&BASE[..], &[line]].concat(), |_, result| match result {
            Err(Failure::Message(message)) => message,
            other => panic!("{line}: {other:?}"),
        })
    }

    #[test]
    fn fills_in_defaults() {
        read(&BASE, |compiler, result| {
            result.unwrap();
            let header = &compiler.setup.header;
            assert_eq!(header.app_id, "My App");
            assert_eq!(header.default_group_name, "(Default)");
            assert_eq!(header.architectures_allowed, "x86compatible");
            let info = &compiler.settings.version_info;
            assert_eq!(info.description, "My App Setup");
            assert_eq!(info.product_text_version, "1.5");
            assert!(compiler.warnings.is_empty());
        });
    }

    #[test]
    fn reads_values() {
        let lines = [
            "Compression=lzma2/ultra64",
            "SolidCompression=yes",
            "WizardStyle=modern dynamic windows11",
            "CloseApplications=force",
            "TouchTime=12:30",
            "VersionInfoVersion=1.2.3",
            "MinVersion=10.0.17763",
            "ArchitecturesAllowed=x64compatible and not arm64",
            "AppPublisher=\"A \"\"B\"\"\"",
        ];
        read(&[&BASE[..], &lines].concat(), |compiler, result| {
            result.unwrap();
            let (s, header) = (&compiler.settings, &compiler.setup.header);
            assert_eq!(
                (s.method, s.level),
                (CompressMethod::Lzma2, Level::Lzma(LzmaLevel::Ultra64))
            );
            assert_eq!(s.wizard.style, "builtin:windows11");
            assert_eq!(s.wizard_dark.style, "builtin:windows11");
            assert_eq!(s.touch_time, Touch::Explicit(12, 30, 0));
            assert_eq!(s.version_info.version, 0x0001_0002_0003_0000);
            assert_eq!(header.versions.min.nt.build, 17763);
            assert!(
                header.options.contains(
                    HeaderOptions::FORCE_CLOSE_APPLICATIONS | HeaderOptions::WIZARD_MODERN
                )
            );
            assert_eq!(header.app_publisher, "A \"\"B\"\"");
        });
    }

    #[test]
    fn reports_errors() {
        assert_eq!(
            error("Nonsense=1"),
            message!(UNKNOWN_DIRECTIVE, "Setup", "Nonsense")
        );
        assert_eq!(
            error("appname=x"),
            message!(ENTRY_ALREADY_SPECIFIED, "Setup", "appname")
        );
        assert_eq!(
            error("Compression"),
            message!(DIRECTIVE_HAS_NO_VALUE, "Compression")
        );
        assert_eq!(
            error("AppCopyright={nope}"),
            message!(UNKNOWN_CONST, "nope")
        );
        assert_eq!(
            error("AppId={cm:Name}"),
            message!(MUST_NOT_USE_PREVIOUS_LANGUAGE)
        );
        assert_eq!(
            error("Encryption=yes"),
            message!(ENTRY_MISSING2, "Setup", "Password")
        );
        assert_eq!(
            error("MinVersion=5.1"),
            message!(MIN_VERSION_NT_TOO_LOW, "6.1")
        );
        for line in [
            "Compression=lzma3",
            "Compression=zip/10",
            "WizardStyle=modern classic",
            "WizardSizePercent=200",
            "WizardSizePercent=120,",
            "TouchDate=2023-02-29",
            "TouchTime=24:00",
            "SignTool=missing",
            "SlicesPerDisk=27",
            "AllowNoIcons=maybe",
            "OutputBaseFilename=a:b",
            "UninstallDisplaySize=0",
            "VersionInfoVersion=1..2",
        ] {
            let name = line
                .split('=')
                .next()
                .unwrap()
                .replace("OutputBaseFilename", "OutputBaseFileName");
            assert_eq!(
                error(line),
                message!(ENTRY_INVALID2, "Setup", name),
                "{line}"
            );
        }
    }
}
