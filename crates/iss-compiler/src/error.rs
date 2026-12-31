// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Why a compile stopped, and where.

use std::fmt;

/// A line of a script or messages file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Position {
    /// The file, or an empty text for the main script.
    pub file: String,
    /// The line, from 1, or 0 when no line is concerned.
    pub line: u32,
}

/// Why a compile did not produce an installer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CompileError {
    /// The script or its files have an error.
    Failed {
        /// What is wrong.
        message: String,
        /// Where it is wrong.
        position: Position,
    },
    /// The caller asked to stop.
    Aborted,
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { message, .. } => f.write_str(message),
            Self::Aborted => f.write_str("Compile aborted."),
        }
    }
}

impl std::error::Error for CompileError {}

/// A [`CompileError`] before the compiler adds the position it is at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Failure {
    Message(String),
    Aborted,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

pub(crate) type Result<T> = std::result::Result<T, Failure>;

/// Formats a compiler message with its arguments.
macro_rules! message {
    ($name:ident $(, $arg:expr)* $(,)?) => {
        iss::format::format(iss::messages::$name, &[$(&$arg),*])
    };
}

/// Stops the compile with a message of the compiler.
macro_rules! abort {
    ($name:ident $(, $arg:expr)* $(,)?) => {
        return Err($crate::error::Failure::Message(message!($name $(, $arg)*)))
    };
}

pub(crate) use abort;
pub(crate) use message;
