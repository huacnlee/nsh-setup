// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Errors that the user sees, and the wish to stop.

use std::fmt;

/// Why something stopped.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// Somebody already knows, such as the user who cancelled. Nothing is shown.
    Abort,
    /// The text to show.
    Message(String),
}

/// The result of a part of an installation.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// The text as scripts and logs show it.
    pub fn text(&self) -> &str {
        match self {
            Self::Abort => "Operation aborted",
            Self::Message(text) => text,
        }
    }

    /// The text with a full stop, for messages and logs.
    pub fn sentence(&self) -> String {
        crate::delphi::add_period(self.text())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(text: String) -> Self {
        Self::Message(text)
    }
}

impl From<&str> for Error {
    fn from(text: &str) -> Self {
        Self::Message(text.to_owned())
    }
}
