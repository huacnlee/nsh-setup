// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Texts of the compiler's status messages, warnings and errors.
//!
//! They are the texts of Inno Setup's `Compiler.Messages`, because tools match on them. Placeholders are
//! Delphi `Format` placeholders; fill them in with [`format`](crate::format::format).

#![allow(missing_docs)]

pub const NEW_LINE: &str = "\r\n";
pub const NEW_LINE2: &str = "\r\n\r\n";
pub const STATUS_PREPROCESSING: &str = "Preprocessing";
pub const STATUS_PREPROCESSOR_STATUS: &str = "   %s";
pub const BUILTIN_PREPROCESS_STATUS_INCLUDING_FILE: &str = "Including file: %s";
pub const STATUS_CREATING_OUTPUT_DIR: &str = "Creating output directory: %s";
pub const STATUS_CREATING_SIGNED_UNINSTALLER_DIR: &str =
    "Creating signed uninstaller directory: %s";
pub const STATUS_DELETING_PREVIOUS: &str = "Deleting %s from output directory";
pub const STATUS_PARSING_SECTION_LINE: &str = "Parsing [%s] section, line %d";
pub const STATUS_PARSING_SECTION_LINE_FILE: &str = "Parsing [%s] section, line %d of %s";
pub const STATUS_FILES_VER_INFO: &str = "   Reading version info: %s";
pub const STATUS_READING_FILE: &str = "Reading file (%s)";
pub const STATUS_PREPARING_SETUP_EXE: &str = "Preparing Setup program executable";
pub const STATUS_SKIPPING_PREPARING_SETUP_EXE: &str =
    "Skipping preparing Setup program executable, output is disabled";
pub const STATUS_SIGNED_UNINSTALLER_NEW: &str = "   Creating new signed uninstaller file: %s";
pub const STATUS_SIGNED_UNINSTALLER_EXISTING: &str =
    "   Using existing signed uninstaller file: %s";
pub const STATUS_DETERMINING_CODE_PAGES: &str = "Determining language code pages";
pub const STATUS_CONVERT_CODE_PAGE: &str = "   Conversion code page: %d";
pub const STATUS_READING_DEFAULT_MESSAGES: &str = "Reading default messages from Default.isl";
pub const STATUS_PARSING_MESSAGES: &str =
    "Parsing [LangOptions], [Messages], and [CustomMessages] sections";
pub const STATUS_READING_CODE: &str = "Reading [Code] section";
pub const STATUS_COMPILING_CODE: &str = "Compiling [Code] section";
pub const STATUS_READING_IN_FILE: &str = "   Reading file: %s";
pub const STATUS_READING_IN_SCRIPT_MSGS: &str = "   Messages in script file";
pub const STATUS_CREATE_SETUP_FILES: &str = "Creating setup files";
pub const STATUS_SKIPPING_CREATE_SETUP_FILES: &str =
    "Skipping creating setup files, output is disabled";
pub const STATUS_CREATE_MANIFEST_FILE: &str = "Creating manifest file";
pub const STATUS_FILES_COMPRESSING: &str = "   Compressing: %s";
pub const STATUS_FILES_COMPRESSING_VERSION: &str = "   Compressing: %s   (%u.%u.%u.%u)";
pub const STATUS_FILES_STORING: &str = "   Storing: %s";
pub const STATUS_FILES_STORING_VERSION: &str = "   Storing: %s   (%u.%u.%u.%u)";
pub const STATUS_VERIFIED: &str = "   Verification successful";
pub const STATUS_VERIFICATION_DISABLED: &str = "   Verification disabled!";
pub const STATUS_COMPRESSING_SETUP_EXE: &str = "   Compressing Setup program executable";
pub const STATUS_UPDATING_VERSION_INFO: &str = "   Updating version info (%s)";
pub const STATUS_UPDATING_ICONS: &str = "   Updating icons (%s)";
pub const STATUS_UPDATING_ICONS_AND_VSF: &str = "   Updating icons and style (%s)";
pub const STATUS_OUTPUT_FILE_IN_USE: &str =
    "   The output file appears to be in use (%d). Retrying: %s";
pub const STATUS_WARNING: &str = "Warning: ";
pub const STATUS_SIGNING_SETUP: &str = "   Signing Setup program executable";
pub const STATUS_SIGNING_SOURCE_FILE: &str = "   Signing: %s";
pub const STATUS_SOURCE_FILE_ALREADY_SIGNED: &str = "   Skipping signing, already signed: %s";
pub const STATUS_SIGNING: &str = "   Running Sign Tool %s: %s";
pub const STATUS_SIGNING_WITH_DELAY: &str = "   Running Sign Tool %s in %d milliseconds: %s";
pub const STATUS_WILL_RETRY_SIGNING: &str =
    "   Sign Tool command failed (%s). Will retry (%d tries left).";
pub const STATUS_SIZE_OF_RESULTING_EXE: &str = "   Size of resulting EXE: %.1n MB / %.0n bytes";
pub const STATUS_SIZE_OF_RESULTING_EXE_FAILED: &str =
    "   Size of resulting EXE: Failed to query (%u)";
pub const UNKNOWN_FILENAME_PREFIX: &str = "Unknown filename prefix \"%s\"";
pub const UNKNOWN_FILENAME_PREFIX_SUGGEST_EXTERNAL: &str =
    "Parameter \"%s\" may only include a \"%s\" constant when the \"%s\" flag is used";
pub const SOURCE_FILE_DOESNT_EXIST: &str = "Source file \"%s\" does not exist";
pub const SOURCE_FILE_NOT_SIGNED: &str = "Source file \"%s\" is not signed";
pub const SOURCE_FILE_VERIFICATION_FAILED: &str = "Verification of source file \"%s\" failed: %s";
pub const VERIFICATION_SIGNATURE_DOESNT_EXIST: &str = "The signature file \"%s\" does not exist";
pub const VERIFICATION_SIGNATURE_MALFORMED: &str = "The signature file \"%s\" is malformed";
pub const VERIFICATION_SIGNATURE_BAD: &str = "The signature file \"%s\" is bad";
pub const VERIFICATION_KEY_NOT_FOUND: &str = "The signature file \"%s\" uses an unknown key";
pub const VERIFICATION_FILE_NAME_INCORRECT: &str = "The name of the file is incorrect";
pub const VERIFICATION_FILE_SIZE_INCORRECT: &str = "The size of the file is incorrect";
pub const VERIFICATION_FILE_HASH_INCORRECT: &str = "The hash of the file is incorrect";
pub const COPY_ERROR3A: &str = "Could not copy \"%s\" to \"%s\".\r\n\r\nError: %s";
pub const COPY_ERROR3B: &str = "Could not copy \"%s\" to \"%s\".\r\n\r\nError %d: %s";
pub const READ_ERROR: &str = "Could not read \"%s\".\r\n\r\nError: %s";
pub const COMPRESS_INTERNAL_ERROR: &str = "An internal error occurred during compression: %s";
pub const NOT_ENOUGH_SPACE_ON_FIRST_DISK: &str =
    "There is not enough space on the first disk to copy all of the required files";
pub const SETUP0_MISMATCH: &str = "Internal error SC1";
pub const MUST_USE_DISK_SPANNING: &str = "Disk spanning must be enabled to create an installation larger than %d bytes in size for a single Setup.exe, as this approaches the maximum supported by Windows";
pub const FUNCTION_FAILED_WITH_CODE: &str = "%s failed. Error %d: %s";
pub const CHECK_PRECOMPILED_FILE_TRUST_ERROR: &str = "%s\r\n\r\nTo disable this verification, set [Setup] section directive \"DisablePrecompiledFileVerifications\". Before proceeding, ensure that the file is neither corrupted nor has been tampered with.";
pub const UNKNOWN_DIRECTIVE: &str = "Unrecognized [%s] section directive \"%s\"";
pub const ENTRY_OBSOLETE: &str =
    "The [%s] section directive \"%s\" is obsolete and ignored in this version of Inno Setup.";
pub const ENTRY_SUPERSEDED2: &str = "The [%s] section directive \"%s\" has been superseded by \"%s\" in this version of Inno Setup.";
pub const ENTRY_MISSING2: &str = "Required [%s] section directive \"%s\" not specified";
pub const ENTRY_INVALID2: &str = "Value of [%s] section directive \"%s\" is invalid";
pub const ENTRY_VALUE_UNSUPPORTED: &str =
    "Value of [%s] section directive \"%s\" must not be \"%s\" if flag \"%s\" is used.";
pub const ENTRY_ALREADY_SPECIFIED: &str = "[%s] section directive \"%s\" already specified";
pub const APP_VERSION_OR_APP_VER_NAME_REQUIRED: &str =
    "The [Setup] section must include an AppVersion or AppVerName directive";
pub const MIN_VERSION_WIN_MUST_BE_ZERO: &str = "Minimum non NT version specified by MinVersion must be 0. (Windows 95/98/Me are no longer supported.)";
pub const MIN_VERSION_NT_TOO_LOW: &str = "Minimum version specified by MinVersion must be at least %s otherwise Setup will never run. (Windows Vista/Server 2008 are no longer supported.)";
pub const ONLY_BELOW_VERSION_NT_TOO_LOW: &str = "Minimum version specified by OnlyBelowVersion must be higher than %s if not 0 otherwise Setup will never run. (Windows Vista/Server 2008 are no longer supported.)";
pub const MIN_VERSION_RECOMMENDATION: &str =
    "Minimum version is set to %s but using %s instead (which is the default) is recommended.";
pub const DISK_SLICE_SIZE_INVALID: &str = "DiskSliceSize must be between %d and %d, or \"max\"";
pub const DISK_CLUSTER_SIZE_INVALID: &str = "DiskClusterSize must be between 1 and 32768";
pub const MESSAGES_FILE_OBSOLETE: &str = "The MessagesFile directive is obsolete and no longer supported. Use the [Languages] section instead.";
pub const MUST_USE_DISABLE_STARTUP_PROMPT: &str =
    "DisableStartupPrompt must be set to \"yes\" when AppName includes constants";
pub const MUST_NOT_USE_PREVIOUS_LANGUAGE: &str =
    "UsePreviousLanguage must be set to \"no\" when AppId includes constants";
pub const MUST_NOT_USE_PREVIOUS_PRIVILEGES: &str = "UsePreviousPrivileges must be set to \"no\" when AppId includes constants and PrivilegesRequiredOverridesAllowed allows \"dialog\"";
pub const MUST_NOT_USE_ZSTD_NUM_THREADS: &str =
    "ZstdNumThreads must be set to 1 when Compression is set to \"zstd/21\" or \"zstd/22\"";
pub const DIRECTIVE_NOT_USING_DEFAULT: &str = "The [Setup] section directive \"%s\" is not assuming a default value because %s includes constants.";
pub const DIRECTIVE_NOT_USING_PREFERRED_DEFAULT: &str =
    "The [Setup] section directive \"%s\" is defaulting to %s because %s includes constants.";
pub const DIRECTIVE_PATTERN_TOO_LONG: &str =
    "The [Setup] section directive \"%s\" contains a pattern that is too long";
pub const OUTPUT_BASE_FILE_NAME_SETUP: &str = "Setting the [Setup] section directive \"OutputBaseFileName\" to \"setup\" is not recommended: all executables named \"setup.exe\" are shimmed by Windows application compatibility to load additional DLLs, such as version.dll. These DLLs are loaded unsafely by Windows and can be hijacked. Use a different name, for example \"mysetup\".";
pub const WIZ_IMAGE_RENAMED: &str = "Wizard image \"%s\" has been renamed. Use \"%s\" instead or consider removing the directive to use modern built-in wizard images.";
pub const ARCHITECTURE_IDENTIFIER_INVALID: &str = "Architecture identifier \"%s\" is invalid";
pub const ARCHITECTURE_IDENTIFIER_DEPRECATED_WARNING: &str = "Architecture identifier \"%s\" is deprecated. Substituting \"%s\", but note that \"%s\" is preferred in most cases. See the \"Architecture Identifiers\" topic in help file for more information.";
pub const REG_TYPE_LIB_ARCHITECTURE_MISMATCH: &str = "%d-bit Setup cannot register type libraries in the %d-bit registry view. If you intend for the type library to be registered in the %0:d-bit registry view, add the \"%0:dbit\" flag";
pub const SIGNATURE_NEEDED: &str = "Signed uninstaller mode is enabled. Using an external code-signing tool, please attach your digital signature to the following executable file:\r\n\r\n%s\r\n\r\nand compile again";
pub const SIGNATURE_INVALID: &str = "Digital signature appears to be invalid";
pub const SIGNED_FILE_CONTENTS_MISMATCH_RETRY: &str = "The contents of the signed file:\r\n\r\n%s\r\n\r\ndiffer unexpectedly from the original file. Try deleting the signed file and compiling again. If this error persists, please report the problem";
pub const SIGNED_FILE_CONTENTS_MISMATCH: &str =
    "The contents of the signed file:\r\n\r\n%s\r\n\r\ndiffer unexpectedly from the original file";
pub const NO_SETUP_LDR_SIGN_ERROR: &str = "The SignTool and SignedUninstaller directives may not be set when UseSetupLdr is set to \"no\"";
pub const SIGN_TOOL_FILE_NAME_SEQUENCE_NOT_FOUND: &str =
    "Unable to run Sign Tool %s: $f sequence is missing.";
pub const SIGN_TOOL_CREATE_PROCESS_FAILED: &str =
    "Failed to execute Sign Tool command.\r\n\r\nError %d: %s";
pub const SIGN_TOOL_NON_ZERO_EXIT_CODE: &str = "Sign Tool command failed with exit code 0x%x";
pub const SIGN_TOOL_SUCCEEDED_BUT_NO_SIGNATURE: &str = "The Sign Tool command returned an exit code of 0, but the file does not have a digital signature";
pub const SECTION_TAG_INVALID: &str = "Invalid section tag";
pub const SECTION_BAD_END_TAG: &str =
    "Not inside \"%s\" section, but an end tag for it was encountered";
pub const TEXT_NOT_IN_SECTION: &str = "Text is not inside a section";
pub const DIRECTIVES_NOT_ALLOWED: &str = "Compiler directives are not allowed in message files";
pub const INVALID_DIRECTIVE: &str = "Invalid compiler directive\r\n\r\nTo be able to use compiler directives other than '#include', you need Inno Setup Preprocessor (ISPP) which is currently not installed.\r\n\r\nTo install ISPP, reinstall Inno Setup and enable the ISPP option.";
pub const ERROR_OPENING_INCLUDE_FILE: &str = "Couldn't open include file \"%s\": %s";
pub const RECURSIVE_INCLUDE: &str = "Recursive include of \"%s\"";
pub const ILLEGAL_NULL_CHAR: &str = "Illegal null character on line %d";
pub const ISPP_MISSING: &str = "ISPP.dll is missing";
pub const TWO_BRACES: &str = "Use two consecutive \"{\" characters if you are trying to embed a single \"{\" and not a constant";
pub const UNKNOWN_CONST: &str = "Unknown constant \"%s\".\r\n\r\nUse two consecutive \"{\" characters if you are trying to embed a single \"{\" and not a constant";
pub const UNTERMINATED_CONST: &str = "A \"}\" is missing at the end of the constant \"%s\".\r\n\r\nUse two consecutive \"{\" characters if you are trying to embed a single \"{\" and not a constant";
pub const CONST_CANNOT_USE: &str = "The constant \"%s\" cannot be used here";
pub const BAD_ENV_CONST: &str = "Invalid environment constant \"%s\"";
pub const BAD_REG_CONST: &str = "Invalid registry constant \"%s\"";
pub const BAD_INI_CONST: &str = "Invalid INI constant \"%s\"";
pub const BAD_PARAM_CONST: &str = "Invalid command-line parameter constant \"%s\"";
pub const BAD_CODE_CONST: &str = "Invalid code constant \"%s\"";
pub const BAD_DRIVE_CONST: &str = "Invalid drive constant \"%s\"";
pub const BAD_CUSTOM_MESSAGE_CONST: &str = "Invalid custom message constant \"%s\"";
pub const CONSTANT_RENAMED: &str = "Constant \"%s\" has been renamed. Use \"%s\" instead.";
pub const COMMON_CONSTANT_RENAMED: &str =
    "Constant \"%s\" has been renamed. Use \"%s\" instead or consider using its \"auto\" form.";
pub const MISSING_RUN_ONCE_IDS_WARNING: &str = "There are [%s] section entries without a %s parameter. By assigning a string to %1:s, you can ensure that a particular [%0:s] entry will only be executed once during uninstallation. See the \"[%0:s]\" topic in help file for more information.";
pub const USED_USER_AREAS_WARNING: &str = "The [%s] section directive \"%s\" is set to \"%s\" but per-user areas (%s) are used by the script. Regardless of the version of Windows, if the installation is running in administrative install mode then you should be careful about making any per-user area changes: such changes may not achieve what you are intending. See the \"UsedUserAreasWarning\" topic in help file for more information.";
pub const ONLY_BELOW_VERSION_PARAMETER_NT_TOO_LOW_WARNING: &str = "Minimum version specified by the OnlyBelowVersion parameter of an entry should be higher than %s if not 0 otherwise the entry is never processed. The entry should probably be removed. (Windows Vista/Server 2008 are no longer supported.)";
pub const DIRECTIVE_NAME_MISSING: &str = "Missing directive name";
pub const DIRECTIVE_HAS_NO_VALUE: &str = "Directive \"%s\" has no value";
pub const PARAM_HAS_NO_VALUE: &str = "Specified parameter \"%s\" has no value";
pub const PARAM_QUOTE_ERROR: &str = "Mismatched or misplaced quotes on parameter \"%s\"";
pub const PARAM_MISSING_CLOSING_QUOTE: &str = "Missing closing quote on parameter \"%s\"";
pub const PARAM_UNKNOWN_PARAM: &str = "Unrecognized parameter name \"%s\"";
pub const PARAM_DUPLICATED: &str = "Cannot have multiple \"%s\" parameters";
pub const PARAM_CONFLICT: &str = "Cannot have both the \"%s\" and \"%s\" parameters";
pub const PARAM_EMPTY2: &str = "Parameter \"%s\" is empty";
pub const PARAM_NOT_SPECIFIED: &str = "Required parameter \"%s\" not specified";
pub const PARAM_NO_QUOTES2: &str = "Parameter \"%s\" cannot include quotes (\")";
pub const PARAM_NO_BACKSLASH: &str = "Parameter \"%s\" cannot include backslashes (\\)";
pub const PARAM_NO_PRECEDING_BACKSLASH: &str =
    "Parameter \"%s\" cannot begin with a backslash (\\)";
pub const PARAM_INVALID2: &str = "Parameter \"%s\" is not a valid value";
pub const PARAM_INVALID_WITH_ERROR: &str = "Parameter \"%s\" is not a valid value: %s";
pub const PARAM_UNKNOWN_FLAG2: &str = "Parameter \"%s\" includes an unknown flag";
pub const PARAM_ERROR_BAD_COMBO2: &str =
    "Parameter \"%s\" cannot have both the \"%s\" and \"%s\" flags";
pub const PARAM_ERROR_BAD_COMBO2_SAME_SOURCE: &str =
    "Parameter \"%s\" cannot have both the \"%s\" and \"%s\" flags on a single source file";
pub const PARAM_UNSUPPORTED_FLAG: &str =
    "Parameter \"%s\" includes a flag that is not supported in this section";
pub const PARAM_FLAG_MISSING: &str = "Flag \"%s\" must be used if flag \"%s\" is used";
pub const PARAM_FLAG_MISSING2: &str = "Flag \"%s\" must be used if parameter \"%s\" is used";
pub const PARAM_FLAG_MISSING3: &str =
    "Flag \"%s\" must be used if flags \"%s\" and \"%s\" are both used";
pub const PARAM_FLAG_MISSING_PARAM: &str =
    "Parameter \"%s\" must be specified if flag \"%s\" is used";
pub const PARAM_FLAG_MISSING_PARAM2: &str =
    "Parameter \"%s\" must be specified if flags \"%s\" and \"%s\" are both used";
pub const PARAM_UNKNOWN_TYPE: &str = "Parameter \"%s\" includes an unknown type";
pub const PARAM_UNKNOWN_COMPONENT: &str = "Parameter \"%s\" includes an unknown component";
pub const PARAM_UNKNOWN_TASK: &str = "Parameter \"%s\" includes an unknown task";
pub const EXPRESSION_ERROR: &str = "Directive or parameter \"%s\" expression error: %s";
pub const PERMISSIONS_INVALID_VALUE: &str =
    "Parameter \"Permissions\" includes a malformed value: \"%s\"";
pub const PERMISSIONS_UNKNOWN_SID: &str =
    "Parameter \"Permissions\" includes an unknown SID: \"%s\"";
pub const PERMISSIONS_UNKNOWN_MASK: &str =
    "Parameter \"Permissions\" includes an unknown access type: \"%s\"";
pub const PERMISSIONS_VALUE_LIMIT_EXCEEDED: &str =
    "Parameter \"Permissions\" cannot include more than %d values";
pub const PERMISSIONS_TOO_MANY: &str = "Too many unique \"Permissions\" parameter values";
pub const CODE_UNSUPPORTED_EVENT_FUNCTION: &str =
    "Event function named \"%s\" is no longer supported. Create a \"%s\" function instead";
pub const CODE_FUNCTION_RENAMED: &str =
    "Support function \"%s\" has been renamed. Use \"%s\" instead.";
pub const CODE_FUNCTION_RENAMED_WITH_ALTERNATIVE: &str =
    "Support function \"%s\" has been renamed. Use \"%s\" instead or consider using \"%s\".";
pub const CODE_FUNCTION_DEPRECATED_WITH_HINT: &str =
    "Support function \"%s\" is deprecated. Use \"%s\" instead. %s";
pub const CODE_FUNCTION_EXTRACT_ARCHIVE_HINT: &str =
    "It includes an additional parameter to optionally specify a password.";
pub const CODE_FUNCTION_DEPRECATED_WITH_ALTERNATIVE_AND_DOCS: &str = "Support function \"%s\" is deprecated. Use \"%s\" instead, but note that \"%s\" is preferred in most cases. See the \"%s\" topic in help file for more information.";
pub const TYPES_CUSTOM_TYPE_ALREADY_DEFINED: &str = "A custom type has already been defined";
pub const COMPONENTS_OR_TASKS_BAD_NAME: &str = "Parameter \"Name\" includes invalid characters.\r\n\r\nIt may only include alphanumeric characters, underscores, slashes (/), and/or backslashes (\\), may not start with a number and may not start or end with a slash or a backslash. Names 'not', 'and' and 'or' are reserved";
pub const COMPONENTS_INVALID_LEVEL: &str = "Component cannot be more than one level below the preceding component, or maximum number of levels reached";
pub const TASKS_INVALID_LEVEL: &str = "Task cannot be more than one level below the preceding task, or maximum number of levels reached";
pub const LANGUAGES_OR_IS_SIG_KEYS_BAD_NAME: &str = "Parameter \"%s\" includes invalid characters.\r\n\r\nIt may only include alphanumeric characters and/or underscores, and may not start with a number. Names 'not', 'and' and 'or' are reserved";
pub const LANGUAGES_OR_IS_SIG_KEYS_BAD_GROUP_NAME: &str = "Parameter \"%s\" includes a name with invalid characters.\r\n\r\nNames may only include alphanumeric characters and/or underscores, and may not start with a number. Names 'not', 'and' and 'or' are reserved";
pub const IS_SIG_KEYS_NAME_OR_RUNTIME_ID_EXISTS: &str = "%s \"%s\" is already in use";
pub const IS_SIG_KEYS_KEY_NOT_SPECIFIED: &str =
    "Required parameter(s) \"KeyFile\" or \"PublicX\"/\"PublicY\" not specified";
pub const IS_SIG_KEYS_BAD_KEY_ID: &str = "Value of parameter \"KeyID\" is not valid for given \"KeyFile\" or \"PublicX\"/\"PublicY\" values.";
pub const IS_SIG_KEYS_BAD_KEY_FILE: &str = "Key file is malformed";
pub const IS_SIG_KEYS_UNKNOWN_KEY_IMPORT_RESULT: &str = "Unknown import key result";
pub const PARAM_UNKNOWN_LANGUAGE: &str = "Parameter \"%s\" includes an unknown language";
pub const MESSAGES_MISSING_EQUALS: &str = "Missing \"=\" separator between message name and text";
pub const MESSAGES_NOT_RECOGNIZED_DEFAULT: &str =
    "Message name \"%s\" in Default.isl is not recognized by this version of Inno Setup";
pub const MESSAGES_NOT_RECOGNIZED_WARNING: &str =
    "Message name \"%s\" is not recognized by this version of Inno Setup. Ignoring.";
pub const MESSAGES_NOT_RECOGNIZED_IN_FILE_WARNING: &str =
    "Message name \"%s\" in \"%s\" is not recognized by this version of Inno Setup. Ignoring.";
pub const MESSAGES_MISSING_DEFAULT_MESSAGE: &str = "A message named \"%s\" has not been defined in Default.isl. It is required by this version of Inno Setup";
pub const MESSAGES_MISSING_MESSAGE_WARNING: &str = "A message named \"%s\" has not been defined for the \"%s\" language. Will use the English message from Default.isl.";
pub const CUSTOM_MESSAGE_BAD_NAME: &str = "Custom message name may only include alphanumeric characters and/or underscores, and cannot begin with a number";
pub const CUSTOM_MESSAGES_MISSING_LANG_WARNING: &str = "Custom message \"%s\" has not been defined for the \"%s\" language. Will use the custom message from the first language in which it was defined: \"%s\".";
pub const CUSTOM_MESSAGES_MISSING_NAME: &str = "A custom message named \"%s\" has not been defined";
pub const UNKNOWN_LANGUAGE: &str = "Unknown language name \"%s\"";
pub const CANT_SPECIFY_LANGUAGE: &str = "A language name may not be specified in a messages file";
pub const CANT_SPECIFY_LANG_OPTION: &str =
    "Language option \"%s\" cannot be applied to all languages";
pub const FILES_TMP_BAD_FLAG: &str = "Parameter \"Flags\" cannot have the \"%s\" flag on a file copied to the {tmp} directory, or when the \"deleteafterinstall\" or \"dontcopy\" flag is used";
pub const FILES_WILDCARD_NOT_MATCHED: &str = "No files found matching \"%s\"";
pub const FILES_DEST_NAME_CANT_BE_SPECIFIED: &str = "Parameter \"DestName\" cannot be specified if the \"Source\" parameter contains wildcards or flag \"extractarchive\" is used but \"download\" is not";
pub const FILES_PARAM_REQUIRES_FLAG: &str =
    "Parameter \"%s\" may only be used when the \"%s\" flag is used";
pub const FILES_PARAM_FLAG_CONFLICT: &str =
    "Parameter \"%s\" may not be used when the \"%s\" flag is used";
pub const FILES_PARAM_FLAG_CONFLICT_SAME_SOURCE: &str =
    "Parameter \"%s\" and the \"%s\" flag cannot both be used on a single source file";
pub const FILES_EXCLUDE_TOO_LONG: &str =
    "Parameter \"Excludes\" contains a pattern that is too long";
pub const FILES_UNSAFE_FILE: &str = "Unsafe file detected: %s.\r\n\r\nSee the \"Unsafe Files\" topic in the help file for more information";
pub const FILES_SYSTEM_DIR_USED: &str = "Attempt to deploy DLL file from own Windows System directory.\r\n\r\nSee the \"Unsafe Files\" topic in the help file for more information on why this is dangerous and should be avoided";
pub const FILES_SYSTEM_DIR_NOT_USED: &str = "Attempt to deploy registered file %s to a location other than {sys}.\r\n\r\nSee the \"Unsafe Files\" topic in the help file for more information on why this is dangerous and should be avoided";
pub const FILES_IGNORE_VERSION_USED_UNSAFELY: &str = "Unsafe flag usage on file \"%s\": The \"ignoreversion\" flag should not be used on files installed to the Windows System directory (\"{sys}\").";
pub const FILES_WARNING_COPY_MODE: &str = "\"CopyMode: %s\" has been superseded by \"Flags: %s\" in this version of Inno Setup. Behaving as if \"Flags: %s\" were specified.";
pub const FILES_WARNING_ASISOO: &str = "\"CopyMode: alwaysskipifsameorolder\" is deprecated and ignored in this version of Inno Setup. It is now the default behavior.";
pub const FILES_WARNING_SHARED_FILE_SYS_WOW64: &str = "DestDir should not be set to \"{syswow64}\" when the \"sharedfile\" flag is used. See the \"sharedfile\" documentation in the help file for details.";
pub const FILES_IS_SIG_VERIFY_MISSING_IS_SIG_KEYS: &str = "Flag \"issigverify\" may not be used when the \"ISSigKeys\" section doesn't exist or is empty.";
pub const FILES_IS_SIG_ALLOWED_KEYS_MISSING_IS_SIG_VERIFY: &str =
    "Flag \"issigverify\" must be used when the \"ISSigAllowedKeys\" parameter is used.";
pub const FILES_VALUE_CONFLICT: &str =
    "Parameter \"%s\" cannot allow different values on the same source file";
pub const FILES_UNKNOWN_IS_SIG_KEY_NAME_OR_GROUP_NAME: &str =
    "Parameter \"%s\" includes an unknown name or group name.";
pub const ICONS_NAME_PATH_NOT_SPECIFIED: &str =
    "Parameter \"Name\" must include a path for the icon, for example, \"{group}\\My Icon\"";
pub const ICONS_ICON_INDEX_INVALID: &str = "Parameter \"IconIndex\" is not a valid integer";
pub const REGISTRY_DELETE_KEY_PROHIBITED: &str = "The \"uninsdeletekey\" and \"deletekey\" flags are prohibited on the specified key because the results would be disastrous. (You probably mean to delete a value instead.)";
pub const RUN_CANT_USE_PARAMETER: &str =
    "Parameter \"%s\" can only be used in an [UninstallRun] section";
pub const RUN_FLAG_OBSOLETE: &str = "Flag \"%s\" is obsolete. Use \"%s\" instead.";
pub const RUN_MULTIPLE_WAIT_FLAGS: &str =
    "Parameter \"Flags\" cannot include multiple \"wait\" flags";
pub const UNINSTALL_RUN_CANT_USE_PARAMETER: &str =
    "Parameter \"%s\" can only be used in a [Run] section";
