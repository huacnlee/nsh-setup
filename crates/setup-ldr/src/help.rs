// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The texts of `/HELP`, which are not translated.

use setup_format::model::{Header, HeaderOptions, PrivilegesOverrides};

/// The parameters most users need, and a question whether to show the rest.
pub(crate) fn basic(header: &Header, note: &str) -> String {
    let when = |show: bool, text: &'static str| if show { text } else { "" };
    let startup = when(
        !header
            .options
            .contains(HeaderOptions::DISABLE_STARTUP_PROMPT),
        "/SP-\r\n\
         Disables the \"This will install... Do you wish to continue?\" message box at the beginning of Setup.\r\n\
         ",
    );
    let password = when(
        header.options.contains(HeaderOptions::PASSWORD),
        "/PASSWORD=password\r\n\
         Specifies the password to use.\r\n\
         ",
    );
    let privileges = when(
        header
            .privileges_overrides
            .contains(PrivilegesOverrides::COMMAND_LINE),
        "/ALLUSERS\r\n\
         Instructs Setup to install in administrative install mode.\r\n\
         /CURRENTUSER\r\n\
         Instructs Setup to install in non administrative install mode.\r\n\
         ",
    );
    format!(
        "The Setup program accepts optional command-line parameters:\r\n\
         \r\n\
         /HELP, /?\r\n\
         Shows this help text.\r\n\
         {startup}/SILENT, /VERYSILENT\r\n\
         Instructs Setup to be silent or very silent.\r\n\
         /SUPPRESSMSGBOXES\r\n\
         Instructs Setup to suppress message boxes.\r\n\
         /LOG\r\n\
         Causes Setup to create a log file in the user's TEMP directory.\r\n\
         /LOG=\"filename\"\r\n\
         Same as /LOG, except it allows you to specify a fixed path/filename to use for the log file.\r\n\
         /LANG=language\r\n\
         Specifies the internal name of the language to use.\r\n\
         /DIR=\"x:\\dirname\"\r\n\
         Overrides the default directory name.\r\n\
         /GROUP=\"folder name\"\r\n\
         Overrides the default folder name.\r\n\
         /TYPE=type name\r\n\
         Overrides the default setup type.\r\n\
         /COMPONENTS=\"comma separated list of component names\"\r\n\
         Overrides the default component settings.\r\n\
         /TASKS=\"comma separated list of task names\"\r\n\
         Specifies a list of tasks that should be initially selected.\r\n\
         /MERGETASKS=\"comma separated list of task names\"\r\n\
         Like the /TASKS parameter, except the specified tasks will be merged with the set of tasks that would have otherwise been selected by default.\r\n\
         /LOADINF=\"filename\", /SAVEINF=\"filename\"\r\n\
         Instructs Setup to load the settings from the specified file after having checked the command line, or to save them to it.\r\n\
         {password}{privileges}{note}\r\n\
         Show additional command-line parameters?"
    )
}

/// The other parameters.
pub(crate) const ADVANCED: &str = "Additional command-line parameters:\r\n\
         \r\n\
         /NOICONS\r\n\
         Instructs Setup to initially check the Don't create a Start menu folder checkbox.\r\n\
         /NOSTYLE\r\n\
         Prevents Setup from activating custom styles (including the built-in custom dark style).\r\n\
         /NOCANCEL\r\n\
         Prevents the user from cancelling during the installation process.\r\n\
         /NORESTART\r\n\
         Prevents Setup from restarting the system following a successful installation, or after a Preparing to Install failure that requests a restart.\r\n\
         /RESTARTEXITCODE=exit code\r\n\
         Specifies a custom exit code that Setup is to return when the system needs to be restarted.\r\n\
         /CLOSEAPPLICATIONS, /NOCLOSEAPPLICATIONS\r\n\
         Instructs Setup to attempt closing applications using files that need to be updated, or prevents it from doing so.\r\n\
         /FORCECLOSEAPPLICATIONS, /NOFORCECLOSEAPPLICATIONS\r\n\
         Instructs Setup to force close when closing applications, or prevents it from doing so.\r\n\
         /LOGCLOSEAPPLICATIONS\r\n\
         Instructs Setup to create extra logging when closing applications for debugging purposes.\r\n\
         /RESTARTAPPLICATIONS, /NORESTARTAPPLICATIONS\r\n\
         Instructs Setup to attempt restarting applications, or prevents it from doing so.\r\n\
         /REDIRECTIONGUARD, /NOREDIRECTIONGUARD\r\n\
         Instructs Setup to attempt enabling RedirectionGuard, or prevents it from doing so.\r\n\
         \r\n\
         For more detailed information, please visit https://jrsoftware.org/inno-setup/documentation/?topic=setupcmdline";
