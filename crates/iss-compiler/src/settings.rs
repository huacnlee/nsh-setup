// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The settings that only the compiler uses.

use setup_format::{crypto::EncryptionUse, model::CompressMethod};

/// A sign tool that the caller defines, and scripts refer to by name.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SignTool {
    /// The name.
    pub name: String,
    /// The command, in which `$p` stands for the parameters and `$f` for the file.
    pub command: String,
}

/// What a `TouchDate` or `TouchTime` directive sets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Touch {
    #[default]
    None,
    Current,
    /// Year, month and day, or hour, minute and second.
    Explicit(u16, u16, u16),
}

/// The level of LZMA compression, from `fast` to `ultra64`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum LzmaLevel {
    Fast,
    Normal,
    #[default]
    Max,
    Ultra,
    Ultra64,
}

impl LzmaLevel {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text.to_ascii_lowercase().as_str() {
            "fast" => Self::Fast,
            "normal" => Self::Normal,
            "max" => Self::Max,
            "ultra" => Self::Ultra,
            "ultra64" => Self::Ultra64,
            _ => return None,
        })
    }
}

/// The method and level of `Compression`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Level {
    Lzma(LzmaLevel),
    /// The level in the method's own scale.
    Number(i32),
}

/// The `LZMA...` directives. `None` stands for the value of the level.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct LzmaSettings {
    pub fast_algorithm: Option<bool>,
    pub block_size: Option<u32>,
    pub dictionary_size: Option<u32>,
    /// Whether the match finder is a binary tree rather than a hash chain.
    pub binary_tree: Option<bool>,
    pub block_threads: Option<u32>,
    pub fast_bytes: Option<u32>,
}

/// `ArchiveExtraction`, ordered by what each supports.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ArchiveExtraction {
    #[default]
    Auto,
    Basic,
    EnhancedNoPassword,
    Enhanced,
    Full,
}

/// The processor architecture of a part of the installer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Architecture {
    #[default]
    X86,
    X64,
}

/// `VersionInfo...` directives.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct VersionInfo {
    pub company: String,
    pub copyright: String,
    pub description: String,
    pub original_file_name: String,
    pub product_name: String,
    pub product_version: u64,
    /// The product version as the script has it.
    pub product_version_text: String,
    pub product_text_version: String,
    pub text_version: String,
    pub version: u64,
    /// The version as the script has it.
    pub version_text: String,
}

/// The files of the wizard's images, or of its styles.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct WizardFiles {
    pub image: String,
    pub small_image: String,
    pub back_image: String,
    pub style: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub compiler_dir: String,
    pub source_dir: String,
    /// The directory of the script, which `SourceDir` is relative to.
    pub original_source_dir: String,
    /// The text of the script.
    pub script: String,
    /// Options such as `ISPP:Definitions`, with their values.
    pub preprocessor_options: Vec<(String, String)>,
    pub sign_tools: Vec<SignTool>,

    /// Values that the caller sets, which directives do not change.
    pub fixed_output: bool,
    pub fixed_output_dir: bool,
    pub fixed_output_base_filename: bool,
    pub no_compression: bool,
    pub no_signing: bool,
    pub no_sign_check: bool,

    pub output: bool,
    pub output_dir: String,
    pub output_base_filename: String,
    pub output_manifest_file: String,

    pub method: CompressMethod,
    pub level: Level,
    /// The compression of the settings and the program, or `None` to store them.
    pub internal_level: Option<LzmaLevel>,
    pub single_thread: bool,
    pub lzma: LzmaSettings,
    pub zstd_threads: u32,
    pub solid: bool,
    pub merge_duplicate_files: bool,

    pub disk_spanning: bool,
    pub disk_slice_size: u64,
    pub disk_cluster_size: u64,
    pub slices_per_disk: u32,
    pub reserve_bytes: u64,

    pub encryption: EncryptionUse,
    pub encryption_iterations: u32,
    pub password: String,

    pub time_stamps_in_utc: bool,
    pub time_stamp_rounding: u32,
    pub touch_date: Touch,
    pub touch_time: Touch,

    pub license_file: String,
    pub info_before_file: String,
    pub info_after_file: String,
    pub setup_icon_file: String,
    pub wizard: WizardFiles,
    pub wizard_dark: WizardFiles,
    /// A style that comes with the compiler.
    pub special_style: Option<&'static str>,
    pub default_dialog_font_name: String,

    pub archive_extraction: ArchiveExtraction,
    pub architecture: Architecture,
    /// The architecture of the loader, or `None` when the installer has none.
    pub loader_architecture: Option<Architecture>,
    pub aslr_compatible: bool,
    pub dep_compatible: bool,
    pub terminal_services_aware: bool,

    /// The sign tools that sign the installer, by name, with their parameters.
    pub sign_with: Vec<(String, String)>,
    pub signed_uninstaller_dir: String,
    pub sign_minimum_time_between: u32,
    pub sign_retry_count: u32,
    pub sign_retry_delay: u32,
    pub sign_run_minimized: bool,

    pub warn_missing_messages: bool,
    pub warn_missing_run_once_ids: bool,
    pub warn_not_recognized_messages: bool,
    pub warn_used_user_areas: bool,

    pub version_info: VersionInfo,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            compiler_dir: String::new(),
            source_dir: String::new(),
            original_source_dir: String::new(),
            script: String::new(),
            preprocessor_options: Vec::new(),
            sign_tools: Vec::new(),
            fixed_output: false,
            fixed_output_dir: false,
            fixed_output_base_filename: false,
            no_compression: false,
            no_signing: false,
            no_sign_check: false,
            output: true,
            output_dir: "Output".to_owned(),
            output_base_filename: "mysetup".to_owned(),
            output_manifest_file: String::new(),
            method: CompressMethod::Lzma2,
            level: Level::Lzma(LzmaLevel::Max),
            internal_level: Some(LzmaLevel::Max),
            single_thread: false,
            lzma: LzmaSettings::default(),
            zstd_threads: 0,
            solid: false,
            merge_duplicate_files: true,
            disk_spanning: false,
            disk_slice_size: 2_100_000_000,
            disk_cluster_size: 512,
            slices_per_disk: 1,
            reserve_bytes: 0,
            encryption: EncryptionUse::None,
            encryption_iterations: 220_000,
            password: String::new(),
            time_stamps_in_utc: true,
            time_stamp_rounding: 2,
            touch_date: Touch::None,
            touch_time: Touch::None,
            license_file: String::new(),
            info_before_file: String::new(),
            info_after_file: String::new(),
            setup_icon_file: String::new(),
            wizard: WizardFiles::default(),
            wizard_dark: WizardFiles::default(),
            special_style: None,
            default_dialog_font_name: "Segoe UI".to_owned(),
            archive_extraction: ArchiveExtraction::Auto,
            architecture: Architecture::X86,
            loader_architecture: Some(Architecture::X86),
            aslr_compatible: true,
            dep_compatible: true,
            terminal_services_aware: true,
            sign_with: Vec::new(),
            signed_uninstaller_dir: String::new(),
            sign_minimum_time_between: 0,
            sign_retry_count: 2,
            sign_retry_delay: 500,
            sign_run_minimized: false,
            warn_missing_messages: true,
            warn_missing_run_once_ids: true,
            warn_not_recognized_messages: true,
            warn_used_user_areas: true,
            version_info: VersionInfo::default(),
        }
    }
}
