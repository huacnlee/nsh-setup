// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The settings and entries of a compiled script.
//!
//! Texts keep their constants, which the installer expands. Conditions (`components`, `tasks`, `languages`, `check`)
//! are expressions, and an empty one is always met.

use bitflags::bitflags;
pub use iss::version::{VersionData, WindowsVersion};
use serde::{Deserialize, Serialize};

/// Declares an enum whose default is its first variant.
macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident),+ $(,)? }) => {
        choice!(@define [$(#[$meta])*] $name; $($(#[$vmeta])* $variant),+);
    };
    (@define [$($meta:tt)*] $name:ident; $(#[$fmeta:meta])* $first:ident $(, $(#[$vmeta:meta])* $variant:ident)*) => {
        $($meta)*
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
        pub enum $name {
            #[default]
            $(#[$fmeta])*
            $first,
            $($(#[$vmeta])* $variant,)*
        }
    };
}

bitflags! {
    /// Yes-or-no settings of the `[Setup]` section.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct HeaderOptions: u64 {
        /// `DisableStartupPrompt`
        const DISABLE_STARTUP_PROMPT = 1;
        /// `CreateAppDir`
        const CREATE_APP_DIR = 1 << 1;
        /// `AllowNoIcons`
        const ALLOW_NO_ICONS = 1 << 2;
        /// `AlwaysRestart`
        const ALWAYS_RESTART = 1 << 3;
        /// `AlwaysUsePersonalGroup`
        const ALWAYS_USE_PERSONAL_GROUP = 1 << 4;
        /// `EnableDirDoesntExistWarning`
        const ENABLE_DIR_DOESNT_EXIST_WARNING = 1 << 5;
        /// A password is set.
        const PASSWORD = 1 << 6;
        /// `AllowRootDirectory`
        const ALLOW_ROOT_DIRECTORY = 1 << 7;
        /// `DisableFinishedPage`
        const DISABLE_FINISHED_PAGE = 1 << 8;
        /// `UpdateUninstallLogAppName`
        const UPDATE_UNINSTALL_LOG_APP_NAME = 1 << 9;
        /// `DisableReadyMemo`
        const DISABLE_READY_MEMO = 1 << 10;
        /// `AlwaysShowComponentsList`
        const ALWAYS_SHOW_COMPONENTS_LIST = 1 << 11;
        /// `FlatComponentsList`
        const FLAT_COMPONENTS_LIST = 1 << 12;
        /// `ShowComponentSizes`
        const SHOW_COMPONENT_SIZES = 1 << 13;
        /// `DisableReadyPage`
        const DISABLE_READY_PAGE = 1 << 14;
        /// `AlwaysShowDirOnReadyPage`
        const ALWAYS_SHOW_DIR_ON_READY_PAGE = 1 << 15;
        /// `AlwaysShowGroupOnReadyPage`
        const ALWAYS_SHOW_GROUP_ON_READY_PAGE = 1 << 16;
        /// `AllowUNCPath`
        const ALLOW_UNC_PATH = 1 << 17;
        /// `UserInfoPage`
        const USER_INFO_PAGE = 1 << 18;
        /// `UninstallRestartComputer`
        const UNINSTALL_RESTART_COMPUTER = 1 << 19;
        /// `RestartIfNeededByRun`
        const RESTART_IF_NEEDED_BY_RUN = 1 << 20;
        /// `ShowTasksTreeLines`
        const SHOW_TASKS_TREE_LINES = 1 << 21;
        /// `AllowCancelDuringInstall`
        const ALLOW_CANCEL_DURING_INSTALL = 1 << 22;
        /// `WizardImageStretch`
        const WIZARD_IMAGE_STRETCH = 1 << 23;
        /// `AppendDefaultDirName`
        const APPEND_DEFAULT_DIR_NAME = 1 << 24;
        /// `AppendDefaultGroupName`
        const APPEND_DEFAULT_GROUP_NAME = 1 << 25;
        /// `SetupLogging`
        const SETUP_LOGGING = 1 << 26;
        /// `SignedUninstaller`
        const SIGNED_UNINSTALLER = 1 << 27;
        /// `UsePreviousLanguage`
        const USE_PREVIOUS_LANGUAGE = 1 << 28;
        /// `DisableWelcomePage`
        const DISABLE_WELCOME_PAGE = 1 << 29;
        /// `CloseApplications`
        const CLOSE_APPLICATIONS = 1 << 30;
        /// `RestartApplications`
        const RESTART_APPLICATIONS = 1 << 31;
        /// `AllowNetworkDrive`
        const ALLOW_NETWORK_DRIVE = 1 << 32;
        /// `CloseApplications=force`
        const FORCE_CLOSE_APPLICATIONS = 1 << 33;
        /// `AppName` has constants.
        const APP_NAME_HAS_CONSTS = 1 << 34;
        /// `UsePreviousPrivileges`
        const USE_PREVIOUS_PRIVILEGES = 1 << 35;
        /// `UninstallLogging`
        const UNINSTALL_LOGGING = 1 << 36;
        /// `WizardStyle=modern`
        const WIZARD_MODERN = 1 << 37;
        /// The wizard has a styled border.
        const WIZARD_BORDER_STYLED = 1 << 38;
        /// `WizardKeepAspectRatio`
        const WIZARD_KEEP_ASPECT_RATIO = 1 << 39;
        /// `RedirectionGuard`
        const REDIRECTION_GUARD = 1 << 40;
        /// `WizardStyle=hidebevels`
        const WIZARD_BEVELS_HIDDEN = 1 << 41;
    }

    /// The privilege overrides that `PrivilegesRequiredOverridesAllowed` allows.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct PrivilegesOverrides: u8 {
        /// `/ALLUSERS` and `/CURRENTUSER`
        const COMMAND_LINE = 1;
        /// A dialog asks the user.
        const DIALOG = 1 << 1;
    }

    /// Flags of a `[Components]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct ComponentOptions: u8 {
        /// `fixed`
        const FIXED = 1;
        /// `restart`
        const RESTART = 1 << 1;
        /// `disablenouninstallwarning`
        const DISABLE_NO_UNINSTALL_WARNING = 1 << 2;
        /// `exclusive`
        const EXCLUSIVE = 1 << 3;
        /// `dontinheritcheck`
        const DONT_INHERIT_CHECK = 1 << 4;
    }

    /// Flags of a `[Tasks]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct TaskOptions: u8 {
        /// `exclusive`
        const EXCLUSIVE = 1;
        /// `unchecked`
        const UNCHECKED = 1 << 1;
        /// `restart`
        const RESTART = 1 << 2;
        /// `checkedonce`
        const CHECKED_ONCE = 1 << 3;
        /// `dontinheritcheck`
        const DONT_INHERIT_CHECK = 1 << 4;
    }

    /// Flags of a `[Dirs]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct DirOptions: u8 {
        /// `uninsneveruninstall`
        const UNINS_NEVER_UNINSTALL = 1;
        /// `deleteafterinstall`
        const DELETE_AFTER_INSTALL = 1 << 1;
        /// `uninsalwaysuninstall`
        const UNINS_ALWAYS_UNINSTALL = 1 << 2;
        /// `setntfscompression`
        const SET_NTFS_COMPRESSION = 1 << 3;
        /// `unsetntfscompression`
        const UNSET_NTFS_COMPRESSION = 1 << 4;
    }

    /// Flags of a `[Files]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct FileOptions: u64 {
        /// `confirmoverwrite`
        const CONFIRM_OVERWRITE = 1;
        /// `uninsneveruninstall`
        const UNINS_NEVER_UNINSTALL = 1 << 1;
        /// `restartreplace`
        const RESTART_REPLACE = 1 << 2;
        /// `deleteafterinstall`
        const DELETE_AFTER_INSTALL = 1 << 3;
        /// `regserver`
        const REGISTER_SERVER = 1 << 4;
        /// `regtypelib`
        const REGISTER_TYPE_LIB = 1 << 5;
        /// `sharedfile`
        const SHARED_FILE = 1 << 6;
        /// `comparetimestamp`
        const COMPARE_TIME_STAMP = 1 << 7;
        /// `fontisnttruetype`
        const FONT_ISNT_TRUE_TYPE = 1 << 8;
        /// `skipifsourcedoesntexist`
        const SKIP_IF_SOURCE_DOESNT_EXIST = 1 << 9;
        /// `overwritereadonly`
        const OVERWRITE_READ_ONLY = 1 << 10;
        /// Overwrites a file of the same version; for the uninstaller.
        const OVERWRITE_SAME_VERSION = 1 << 11;
        /// `DestName` is set.
        const CUSTOM_DEST_NAME = 1 << 12;
        /// `onlyifdestfileexists`
        const ONLY_IF_DEST_FILE_EXISTS = 1 << 13;
        /// `noregerror`
        const NO_REG_ERROR = 1 << 14;
        /// `uninsrestartdelete`
        const UNINS_RESTART_DELETE = 1 << 15;
        /// `onlyifdoesntexist`
        const ONLY_IF_DOESNT_EXIST = 1 << 16;
        /// `ignoreversion`
        const IGNORE_VERSION = 1 << 17;
        /// `promptifolder`
        const PROMPT_IF_OLDER = 1 << 18;
        /// `dontcopy`
        const DONT_COPY = 1 << 19;
        /// `uninsremovereadonly`
        const UNINS_REMOVE_READ_ONLY = 1 << 20;
        /// `recursesubdirs`, for an external file.
        const RECURSE_SUB_DIRS_EXTERNAL = 1 << 21;
        /// `replacesameversion`
        const REPLACE_SAME_VERSION_IF_CONTENTS_DIFFER = 1 << 22;
        /// `dontverifychecksum`
        const DONT_VERIFY_CHECKSUM = 1 << 23;
        /// `uninsnosharedfileprompt`
        const UNINS_NO_SHARED_FILE_PROMPT = 1 << 24;
        /// `createallsubdirs`
        const CREATE_ALL_SUB_DIRS = 1 << 25;
        /// `ExternalSize` is set.
        const EXTERNAL_SIZE_PRESET = 1 << 26;
        /// `setntfscompression`
        const SET_NTFS_COMPRESSION = 1 << 27;
        /// `unsetntfscompression`
        const UNSET_NTFS_COMPRESSION = 1 << 28;
        /// `gacinstall`
        const GAC_INSTALL = 1 << 29;
        /// `download`
        const DOWNLOAD = 1 << 30;
        /// `extractarchive`
        const EXTRACT_ARCHIVE = 1 << 31;
    }

    /// How the data of a file is stored.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct LocationFlags: u8 {
        /// The file has a version number.
        const VERSION_INFO_VALID = 1;
        /// The time stamp is in UTC rather than local time.
        const TIME_STAMP_IN_UTC = 1 << 1;
        /// The chunk is encrypted.
        const CHUNK_ENCRYPTED = 1 << 2;
        /// The chunk is compressed.
        const CHUNK_COMPRESSED = 1 << 3;
    }

    /// Flags of an `[Icons]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct IconOptions: u8 {
        /// `uninsneveruninstall`
        const UNINS_NEVER_UNINSTALL = 1;
        /// `createonlyiffileexists`
        const CREATE_ONLY_IF_FILE_EXISTS = 1 << 1;
        /// `useapppaths`
        const USE_APP_PATHS = 1 << 2;
        /// `excludefromshowinnewinstall`
        const EXCLUDE_FROM_SHOW_IN_NEW_INSTALL = 1 << 3;
        /// `preventpinning`
        const PREVENT_PINNING = 1 << 4;
    }

    /// Flags of an `[INI]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct IniOptions: u8 {
        /// `createkeyifdoesntexist`
        const CREATE_KEY_IF_DOESNT_EXIST = 1;
        /// `uninsdeleteentry`
        const UNINS_DELETE_ENTRY = 1 << 1;
        /// `uninsdeletesection`
        const UNINS_DELETE_ENTIRE_SECTION = 1 << 2;
        /// `uninsdeletesectionifempty`
        const UNINS_DELETE_SECTION_IF_EMPTY = 1 << 3;
        /// `String` is set.
        const HAS_VALUE = 1 << 4;
    }

    /// Flags of a `[Registry]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct RegistryOptions: u16 {
        /// `createvalueifdoesntexist`
        const CREATE_VALUE_IF_DOESNT_EXIST = 1;
        /// `uninsdeletevalue`
        const UNINS_DELETE_VALUE = 1 << 1;
        /// `uninsclearvalue`
        const UNINS_CLEAR_VALUE = 1 << 2;
        /// `uninsdeletekey`
        const UNINS_DELETE_ENTIRE_KEY = 1 << 3;
        /// `uninsdeletekeyifempty`
        const UNINS_DELETE_ENTIRE_KEY_IF_EMPTY = 1 << 4;
        /// `preservestringtype`
        const PRESERVE_STRING_TYPE = 1 << 5;
        /// `deletekey`
        const DELETE_KEY = 1 << 6;
        /// `deletevalue`
        const DELETE_VALUE = 1 << 7;
        /// `noerror`
        const NO_ERROR = 1 << 8;
        /// `dontcreatekey`
        const DONT_CREATE_KEY = 1 << 9;
    }

    /// Flags of a `[Run]` or `[UninstallRun]` entry.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
    pub struct RunOptions: u16 {
        /// `shellexec`
        const SHELL_EXEC = 1;
        /// `skipifdoesntexist`
        const SKIP_IF_DOESNT_EXIST = 1 << 1;
        /// `postinstall`
        const POST_INSTALL = 1 << 2;
        /// `unchecked`
        const UNCHECKED = 1 << 3;
        /// `skipifsilent`
        const SKIP_IF_SILENT = 1 << 4;
        /// `skipifnotsilent`
        const SKIP_IF_NOT_SILENT = 1 << 5;
        /// `hidewizard`
        const HIDE_WIZARD = 1 << 6;
        /// `runasoriginaluser`, or implied by `postinstall`.
        const RUN_AS_ORIGINAL_USER = 1 << 7;
        /// `dontlogparameters`
        const DONT_LOG_PARAMETERS = 1 << 8;
        /// `logoutput`
        const LOG_OUTPUT = 1 << 9;
    }
}

choice!(
    /// `LanguageDetectionMethod`
    LanguageDetection {
        /// The language of the user interface.
        UiLanguage,
        /// The user's locale.
        Locale,
        /// Always the first language.
        None,
    }
);
choice!(
    /// `Compression`
    CompressMethod {
        /// Not compressed.
        Stored,
        /// Deflate.
        Zip,
        /// bzip2.
        Bzip,
        /// LZMA.
        Lzma,
        /// LZMA2.
        Lzma2,
        /// Zstandard.
        Zstd,
    }
);
choice!(
    /// `DisableDirPage` and `DisableProgramGroupPage`
    DisablePage {
        /// Hidden when a previous version is found.
        Auto,
        /// Always shown.
        No,
        /// Never shown.
        Yes,
    }
);
choice!(
    /// `PrivilegesRequired`
    PrivilegesRequired {
        /// `none`, or `poweruser` in old scripts.
        None,
        /// `admin`
        Admin,
        /// `lowest`
        Lowest,
    }
);
choice!(
    /// Whether the wizard is dark.
    DarkStyle {
        /// Always light.
        Light,
        /// Always dark.
        Dark,
        /// As Windows is set.
        Dynamic,
    }
);
choice!(
    /// Which controls a custom style applies to in light mode.
    LightControlStyling {
        /// Every control.
        All,
        /// Every control but buttons.
        AllButButtons,
        /// Those that need it.
        OnlyRequired,
    }
);
choice!(
    /// `WizardImageAlphaFormat`
    AlphaFormat {
        /// `none`
        Ignored,
        /// `defined`
        Defined,
        /// `premultiplied`
        Premultiplied,
    }
);
choice!(
    /// `UninstallLogMode`
    UninstallLogMode {
        /// `append`
        Append,
        /// `new`
        New,
        /// `overwrite`
        Overwrite,
    }
);
choice!(
    /// `DirExistsWarning`
    DirExistsWarning {
        /// `auto`
        Auto,
        /// `no`
        No,
        /// `yes`
        Yes,
    }
);
choice!(
    /// `ShowLanguageDialog`
    ShowLanguageDialog {
        /// `yes`
        Yes,
        /// `no`
        No,
        /// `auto`
        Auto,
    }
);
choice!(
    /// The registry view and file system redirection of an entry.
    Bitness {
        /// As the install mode is.
        InstallDefault,
        /// `32bit`
        Bit32,
        /// `64bit`
        Bit64,
        /// As Windows is.
        Native,
        /// As the installer's process is.
        CurrentProcess,
    }
);
choice!(
    /// The kind of a setup type.
    TypeKind {
        /// Defined by the script.
        User,
        /// The default `full` type.
        DefaultFull,
        /// The default `compact` type.
        DefaultCompact,
        /// The default `custom` type.
        DefaultCustom,
    }
);
choice!(
    /// How the source of a file is verified.
    VerificationKind {
        /// Not verified.
        None,
        /// By the `Hash` parameter.
        Hash,
        /// By an `.issig` signature.
        IsSig,
    }
);
choice!(
    /// The kind of a file entry.
    FileKind {
        /// A file of the script.
        User,
        /// The uninstaller.
        Uninstaller,
    }
);
choice!(
    /// Whether a shortcut to a DOS program closes its window.
    CloseOnExit {
        /// Not set.
        NoSetting,
        /// `closeonexit`
        Yes,
        /// `dontcloseonexit`
        No,
    }
);
choice!(
    /// The type of a registry value.
    ValueType {
        /// `none`
        None,
        /// `string`
        String,
        /// `expandsz`
        ExpandString,
        /// `dword`
        DWord,
        /// `binary`
        Binary,
        /// `multisz`
        MultiString,
        /// `qword`
        QWord,
    }
);
choice!(
    /// The `Type` of an `[InstallDelete]` or `[UninstallDelete]` entry.
    DeleteType {
        /// `files`
        Files,
        /// `filesandordirs`
        FilesAndOrSubdirs,
        /// `dirifempty`
        DirIfEmpty,
    }
);
choice!(
    /// What the installer waits for after it starts a program.
    RunWait {
        /// `waituntilterminated`
        UntilTerminated,
        /// `nowait`
        NoWait,
        /// `waituntilidle`
        UntilIdle,
    }
);

/// The Windows versions that an entry or the installer runs on.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct VersionRange {
    /// `MinVersion`
    pub min: VersionData,
    /// `OnlyBelowVersion`
    pub only_below: VersionData,
}

/// The conditions and events that most entries have.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Conditions {
    /// `Components`
    pub components: String,
    /// `Tasks`
    pub tasks: String,
    /// `Languages`
    pub languages: String,
    /// `Check`
    pub check: String,
    /// `BeforeInstall`
    pub before_install: String,
    /// `AfterInstall`
    pub after_install: String,
    /// `MinVersion` and `OnlyBelowVersion`
    pub versions: VersionRange,
}

/// The settings of the `[Setup]` section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the directive of its name")]
pub struct Header {
    pub app_name: String,
    pub app_ver_name: String,
    pub app_id: String,
    pub app_copyright: String,
    pub app_publisher: String,
    pub app_publisher_url: String,
    pub app_support_phone: String,
    pub app_support_url: String,
    pub app_updates_url: String,
    pub app_version: String,
    pub default_dir_name: String,
    pub default_group_name: String,
    pub uninstall_files_dir: String,
    pub uninstall_display_name: String,
    pub uninstall_display_icon: String,
    pub app_mutex: String,
    pub default_user_info_name: String,
    pub default_user_info_org: String,
    pub default_user_info_serial: String,
    pub app_readme_file: String,
    pub app_contact: String,
    pub app_comments: String,
    pub app_modify_path: String,
    pub create_uninstall_reg_key: String,
    pub uninstallable: String,
    pub close_applications_filter: String,
    pub close_applications_filter_excludes: String,
    pub setup_mutex: String,
    pub changes_environment: String,
    pub changes_associations: String,
    pub architectures_allowed: String,
    pub architectures_install_in_64bit_mode: String,
    pub seven_zip_library_name: String,
    pub use_previous_app_dir: String,
    pub use_previous_group: String,
    pub use_previous_setup_type: String,
    pub use_previous_tasks: String,
    pub use_previous_user_info: String,
    /// The text of `LicenseFile`, as RTF or plain text.
    pub license_text: Vec<u8>,
    pub info_before_text: Vec<u8>,
    pub info_after_text: Vec<u8>,
    /// The compiled `[Code]` section.
    pub compiled_code: Vec<u8>,
    /// Whether the installer behaves as a 64-bit program outside of 64-bit mode, as `SetupArchitecture=x64` asks for.
    pub is_64bit: bool,
    pub versions: VersionRange,
    pub wizard_size_percent_x: i32,
    pub wizard_size_percent_y: i32,
    pub wizard_dark_style: DarkStyle,
    /// The name of the style that `WizardStyle` asks for, such as `slate`, or an empty text.
    pub wizard_style: String,
    /// The same, for when Windows is in dark mode and the style is dynamic.
    pub wizard_style_dynamic_dark: String,
    /// The theme of `WizardStyleFile`, as JSON, or an empty text.
    pub wizard_theme: String,
    pub wizard_image_alpha_format: AlphaFormat,
    pub wizard_image_back_color: i32,
    pub wizard_small_image_back_color: i32,
    pub wizard_back_color: i32,
    pub wizard_image_back_color_dynamic_dark: i32,
    pub wizard_small_image_back_color_dynamic_dark: i32,
    pub wizard_back_color_dynamic_dark: i32,
    pub wizard_image_opacity: u8,
    pub wizard_back_image_opacity: u8,
    pub wizard_light_control_styling: LightControlStyling,
    pub extra_disk_space_required: i64,
    pub slices_per_disk: u32,
    pub uninstall_log_mode: UninstallLogMode,
    pub dir_exists_warning: DirExistsWarning,
    pub privileges_required: PrivilegesRequired,
    pub privileges_overrides: PrivilegesOverrides,
    pub show_language_dialog: ShowLanguageDialog,
    pub language_detection: LanguageDetection,
    pub compress_method: CompressMethod,
    pub disable_dir_page: DisablePage,
    pub disable_program_group_page: DisablePage,
    pub uninstall_display_size: i64,
    pub options: HeaderOptions,
}

/// Images that the wizard shows, as the script's files hold them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Images {
    /// `WizardImageFile`, one for each size.
    pub wizard: Vec<Vec<u8>>,
    /// `WizardSmallImageFile`
    pub wizard_small: Vec<Vec<u8>>,
    /// `WizardBackImageFile`
    pub wizard_back: Vec<Vec<u8>>,
    /// `WizardImageFileDynamicDark`
    pub wizard_dynamic_dark: Vec<Vec<u8>>,
    /// `WizardSmallImageFileDynamicDark`
    pub wizard_small_dynamic_dark: Vec<Vec<u8>>,
    /// `WizardBackImageFileDynamicDark`
    pub wizard_back_dynamic_dark: Vec<Vec<u8>>,
}

/// A security identifier that a permission is granted to.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Sid {
    /// The identifier authority.
    pub authority: [u8; 6],
    /// How many of `sub_authorities` are in use.
    pub sub_authority_count: u8,
    /// The sub-authorities.
    pub sub_authorities: [u32; 2],
}

/// Access that `Permissions` grants.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Permission {
    /// Who is granted access.
    pub sid: Sid,
    /// The access mask.
    pub access_mask: u32,
}

/// A language, with all of its messages.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[allow(
    missing_docs,
    reason = "each field is the parameter or [LangOptions] directive of its name"
)]
pub struct Language {
    pub name: String,
    pub language_name: String,
    pub language_id: u16,
    pub dialog_font_name: String,
    pub dialog_font_size: i32,
    pub dialog_font_base_scale_width: i32,
    pub dialog_font_base_scale_height: i32,
    pub welcome_font_name: String,
    pub welcome_font_size: i32,
    pub right_to_left: bool,
    /// The texts, in the order of [`MESSAGE_NAMES`](iss::message_ids::MESSAGE_NAMES).
    pub messages: Vec<String>,
    pub license_text: Vec<u8>,
    pub info_before_text: Vec<u8>,
    pub info_after_text: Vec<u8>,
}

/// A message of the `[CustomMessages]` section.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CustomMessage {
    /// The name.
    pub name: String,
    /// The text.
    pub value: String,
    /// The language it is for, or `None` for all of them. The last match counts.
    pub language: Option<u32>,
}

/// A `[Types]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct SetupType {
    pub name: String,
    pub description: String,
    pub languages: String,
    pub check: String,
    pub versions: VersionRange,
    /// `iscustom`
    pub is_custom: bool,
    pub kind: TypeKind,
}

/// A `[Components]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Component {
    pub name: String,
    pub description: String,
    pub types: String,
    pub languages: String,
    pub check: String,
    pub extra_disk_space_required: i64,
    /// The depth in the tree.
    pub level: u8,
    /// Whether an entry refers to it, or `checkablealone` is set.
    pub used: bool,
    pub versions: VersionRange,
    pub options: ComponentOptions,
}

/// A `[Tasks]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Task {
    pub name: String,
    pub description: String,
    pub group_description: String,
    pub components: String,
    pub languages: String,
    pub check: String,
    /// The depth in the tree.
    pub level: u8,
    /// Whether an entry refers to it, or `checkablealone` is set.
    pub used: bool,
    pub versions: VersionRange,
    pub options: TaskOptions,
}

/// A `[Dirs]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Dir {
    pub name: String,
    pub conditions: Conditions,
    pub attribs: u32,
    /// Index into [`Setup::permissions`].
    pub permissions: Option<u32>,
    pub options: DirOptions,
}

/// An `[ISSigKeys]` entry: a key that signatures are checked with.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct IsSigKey {
    /// `PublicX`
    pub public_x: String,
    /// `PublicY`
    pub public_y: String,
    /// `RuntimeID`
    pub runtime_id: String,
}

/// How a file's source is verified.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Verification {
    /// The kind of verification.
    pub kind: VerificationKind,
    /// The expected SHA-256 digest.
    pub hash: [u8; 32],
    /// Indexes of the allowed keys. All keys are allowed when it is empty.
    pub allowed_keys: Vec<u32>,
}

/// A `[Files]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct File {
    /// The source, for an external file.
    pub source: String,
    pub dest_name: String,
    pub install_font_name: String,
    pub strong_assembly_name: String,
    pub excludes: String,
    pub download_issig_source: String,
    pub download_user_name: String,
    pub download_password: String,
    pub extract_archive_password: String,
    pub conditions: Conditions,
    pub verification: Verification,
    /// Index into [`Setup::locations`], or `None` for an external file.
    pub location: Option<u32>,
    pub attribs: u32,
    pub external_size: i64,
    /// Index into [`Setup::permissions`].
    pub permissions: Option<u32>,
    pub bitness: Bitness,
    pub options: FileOptions,
    pub kind: FileKind,
}

/// Where the data of a file is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Location {
    /// The slice in which the chunk starts.
    pub first_slice: u32,
    /// The slice in which the chunk ends.
    pub last_slice: u32,
    /// Where the chunk starts in its first slice.
    pub start_offset: u64,
    /// Where the file starts in the uncompressed chunk.
    pub chunk_suboffset: u64,
    /// The size of the file.
    pub original_size: u64,
    /// The size of the chunk as it is stored.
    pub chunk_compressed_size: u64,
    /// The SHA-256 digest of the file.
    pub sha256: [u8; 32],
    /// The time stamp, as a Windows `FILETIME`.
    pub time_stamp: u64,
    /// The version number: major, minor, build and revision, 16 bits each from the highest.
    pub file_version: u64,
    /// How the data is stored.
    pub flags: LocationFlags,
}

/// An `[Icons]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Icon {
    pub name: String,
    pub filename: String,
    pub parameters: String,
    pub working_dir: String,
    pub icon_filename: String,
    pub comment: String,
    pub app_user_model_id: String,
    /// A GUID as a number, whose textual form is its hexadecimal digits.
    pub app_user_model_toast_activator_clsid: Option<u128>,
    pub conditions: Conditions,
    pub icon_index: i32,
    pub show_cmd: i32,
    pub close_on_exit: CloseOnExit,
    pub hot_key: u16,
    pub options: IconOptions,
}

/// An `[INI]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Ini {
    pub filename: String,
    pub section: String,
    pub key: String,
    /// `String`
    pub value: String,
    pub conditions: Conditions,
    pub options: IniOptions,
}

/// A `[Registry]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Registry {
    /// The value of the predefined `HKEY`, or [`HKEY_AUTO`].
    pub root: u32,
    pub subkey: String,
    pub value_name: String,
    /// For a binary value, each character is a byte.
    pub value_data: String,
    pub value_type: ValueType,
    pub conditions: Conditions,
    /// Index into [`Setup::permissions`].
    pub permissions: Option<u32>,
    pub bitness: Bitness,
    pub options: RegistryOptions,
}

/// The root key that `HKA` stands for: `HKLM` or `HKCU`, by the install mode.
pub const HKEY_AUTO: u32 = 1;

/// An `[InstallDelete]` or `[UninstallDelete]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Delete {
    pub name: String,
    pub conditions: Conditions,
    pub delete_type: DeleteType,
}

/// A `[Run]` or `[UninstallRun]` entry.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "each field is the parameter of its name")]
pub struct Run {
    pub filename: String,
    pub parameters: String,
    pub working_dir: String,
    pub run_once_id: String,
    pub status_msg: String,
    pub verb: String,
    pub description: String,
    pub on_log: String,
    pub conditions: Conditions,
    pub show_cmd: i32,
    pub wait: RunWait,
    pub bitness: Bitness,
    pub options: RunOptions,
}

/// A compiled script.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[allow(
    missing_docs,
    reason = "each field holds the entries of the section of its name"
)]
pub struct Setup {
    pub header: Header,
    pub images: Images,
    /// The library with the name of [`Header::seven_zip_library_name`].
    pub seven_zip_library: Vec<u8>,
    pub languages: Vec<Language>,
    pub custom_messages: Vec<CustomMessage>,
    /// The sets of permissions that entries refer to.
    pub permissions: Vec<Vec<Permission>>,
    pub types: Vec<SetupType>,
    pub components: Vec<Component>,
    pub tasks: Vec<Task>,
    pub dirs: Vec<Dir>,
    pub issig_keys: Vec<IsSigKey>,
    pub files: Vec<File>,
    pub icons: Vec<Icon>,
    pub ini: Vec<Ini>,
    pub registry: Vec<Registry>,
    pub install_delete: Vec<Delete>,
    pub uninstall_delete: Vec<Delete>,
    pub run: Vec<Run>,
    pub uninstall_run: Vec<Run>,
    /// The data of the files that are not external.
    pub locations: Vec<Location>,
}
