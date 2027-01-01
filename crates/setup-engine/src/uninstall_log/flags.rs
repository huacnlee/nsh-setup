// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The flags of records.

#![allow(missing_docs, reason = "each flag is what its name says")]

use bitflags::bitflags;

#[allow(unused_imports, reason = "the documentation links to it")]
use super::Kind;
use crate::IS_64BIT;

bitflags! {
    /// What a [`Kind::Run`] record does.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct RunFlags: u32 {
        const NO_WAIT = 1;
        const WAIT_UNTIL_IDLE = 2;
        const SHELL_EXEC = 4;
        const RUN_MINIMIZED = 8;
        const RUN_MAXIMIZED = 16;
        const SKIP_IF_DOESNT_EXIST = 32;
        const RUN_HIDDEN = 64;
        const SHELL_EXEC_RESPECT_WAIT_FLAGS = 128;
        const IS_64BIT = 256;
        const DONT_LOG_PARAMETERS = 512;
        const LOG_OUTPUT = 1024;
        const _ = !0;
    }

    /// What a [`Kind::DeleteFile`] record does.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct FileFlags: u32 {
        const EXISTED_BEFORE_INSTALL = 1;
        const EXTRA = 2;
        const IS_FONT = 4;
        const SHARED_FILE = 8;
        const REGISTERED_SERVER = 16;
        const CALL_CHANGE_NOTIFY = 32;
        const REGISTERED_TYPE_LIB = 64;
        const RESTART_DELETE = 128;
        const REMOVE_READ_ONLY = 256;
        const NO_SHARED_FILE_PROMPT = 512;
        const SHARED_FILE_IN_64BIT_KEY = 1024;
        const IS_64BIT = 2048;
        const GAC_INSTALLED = 4096;
        const PER_USER_FONT = 8192;
        const REGISTERED_WITH_OPPOSITE_BITNESS = 16384;
        const _ = !0;
    }

    /// What a [`Kind::DeleteDirOrFiles`] record does.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct DirFlags: u32 {
        const EXTRA = 1;
        const IS_DIR = 2;
        const DELETE_FILES = 4;
        const DELETE_SUBDIRS_ALSO = 8;
        const CALL_CHANGE_NOTIFY = 16;
        const IS_64BIT = 32;
        const _ = !0;
    }

    /// What is true of the whole installation.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct LogFlags: u32 {
        const ADMIN_INSTALLED = 1;
        const DONT_CHECK_REC_CRCS = 1 << 1;
        const ALWAYS_RESTART = 1 << 3;
        const CHANGES_ENVIRONMENT = 1 << 4;
        const WIN64 = 1 << 5;
        const POWER_USER_INSTALLED = 1 << 6;
        const ADMIN_INSTALL_MODE = 1 << 7;
        const REDIRECTION_GUARD = 1 << 13;
        const _ = !0;
    }
}

impl FileFlags {
    /// The flag of paths as this process sees them.
    pub fn own_bitness() -> Self {
        match IS_64BIT {
            true => Self::IS_64BIT,
            false => Self::empty(),
        }
    }
}

impl DirFlags {
    /// The flag of paths as this process sees them.
    pub fn own_bitness() -> Self {
        match IS_64BIT {
            true => Self::IS_64BIT,
            false => Self::empty(),
        }
    }
}
