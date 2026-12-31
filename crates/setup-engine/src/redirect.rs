// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Which file a path means to 32-bit and 64-bit programs.
//!
//! In a 32-bit entry of a script, `System32` is the directory of 32-bit programs, which has the name `SysWOW64`. This
//! process has 64 bits, so it has to say so itself.

use crate::{Error, Result, path};

/// The program that is going to use a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// This one.
    Current,
    /// One with as many bits as Windows.
    Native,
    /// A 32-bit program.
    Bit32,
    /// A 32-bit program, for which `System32` is preferred to `SysWOW64`.
    Bit32PreferSystem32,
}

/// The directories whose names change.
#[derive(Clone, Debug)]
pub struct Redirection {
    system32: String,
    sys_wow64: String,
    sys_native: String,
}

fn substitute(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path::strip_prefix(path, from)?;
    (rest.is_empty() || rest.starts_with('\\')).then(|| format!("{to}{rest}"))
}

impl Redirection {
    /// Takes the paths of the directories, without backslashes at their ends.
    pub fn new(system32: &str, sys_wow64: &str, sys_native: &str) -> Result<Self> {
        let check = |directory: &str| match path::to_super(directory) {
            Some(long) if long[4..].eq_ignore_ascii_case(directory) => Ok(long),
            _ => Err(Error::Message(format!(
                "The path of a system directory is invalid: \"{directory}\""
            ))),
        };
        Ok(Self {
            system32: check(system32)?,
            sys_wow64: check(sys_wow64)?,
            sys_native: check(sys_native)?,
        })
    }

    /// Returns the path that `target` has to use for a file. `is_64bit` tells whose view the path is written in. The
    /// result has the prefix `\\?\`.
    pub fn apply(&self, is_64bit: bool, path: &str, target: Target) -> Result<String> {
        let invalid = || Error::Message(format!("The path is invalid: \"{path}\""));
        // Windows would take this for a directory of the current drive.
        if path::starts_with(path, "\\??\\") {
            return Err(invalid());
        }
        let mut path = path::to_super(path).ok_or_else(invalid)?;
        let mut replace = |from: &str, to: &str| {
            if let Some(new) = substitute(&path, from, to) {
                path = new;
            }
        };
        let target_is_64bit = matches!(target, Target::Current | Target::Native);
        if is_64bit {
            if !target_is_64bit {
                replace(&self.system32, &self.sys_native);
            }
        } else if target != Target::Bit32PreferSystem32 {
            replace(&self.system32, &self.sys_wow64);
        }
        if target == Target::Bit32PreferSystem32 {
            replace(&self.sys_wow64, &self.system32);
        }
        if target_is_64bit {
            replace(&self.sys_native, &self.system32);
        }
        Ok(path)
    }

    /// Like [`apply`](Self::apply), but without the prefix, for programs that do not know it.
    pub fn apply_normal(&self, is_64bit: bool, path: &str, target: Target) -> Result<String> {
        self.apply(is_64bit, path, target)
            .map(|path| path::to_normal(&path))
    }

    /// The path under which a library is registered, given the one that this process uses.
    pub fn for_registration(&self, as_64bit: bool, path: &str) -> Result<String> {
        let target = match as_64bit {
            true => Target::Native,
            false => Target::Bit32PreferSystem32,
        };
        self.apply_normal(true, path, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects() {
        let redirection = Redirection::new(
            r"C:\Windows\System32",
            r"C:\Windows\SysWOW64",
            r"C:\Windows\Sysnative",
        )
        .unwrap();
        use Target::{Bit32, Bit32PreferSystem32, Current, Native};
        for (is_64bit, path, target, out) in [
            (true, r"System32\a", Current, r"System32\a"),
            (true, r"Sysnative\a", Current, r"System32\a"),
            (true, r"SysWOW64\a", Current, r"SysWOW64\a"),
            (true, r"System32\a", Bit32PreferSystem32, r"Sysnative\a"),
            (true, r"SysWOW64\a", Bit32PreferSystem32, r"System32\a"),
            (true, r"System32\a", Bit32, r"Sysnative\a"),
            (false, r"System32\a", Bit32, r"SysWOW64\a"),
            (false, r"Sysnative\a", Bit32, r"Sysnative\a"),
            (false, r"System32\a", Current, r"SysWOW64\a"),
            (false, r"system32", Native, "SysWOW64"),
            (false, r"System32\a", Bit32PreferSystem32, r"System32\a"),
            (false, r"SysWOW64\a", Bit32PreferSystem32, r"System32\a"),
            (false, r"Sysnative\a", Current, r"System32\a"),
            (false, r"System32x\a", Current, r"System32x\a"),
        ] {
            assert_eq!(
                redirection.apply(is_64bit, &format!(r"C:\Windows\{path}"), target),
                Ok(format!(r"\\?\C:\Windows\{out}")),
                "{is_64bit} {path} {target:?}"
            );
        }
        assert_eq!(
            redirection.for_registration(false, r"\\?\C:\Windows\SysWOW64\a.dll"),
            Ok(r"C:\Windows\System32\a.dll".to_owned())
        );
        assert!(redirection.apply(true, r"\??\C:\a", Current).is_err());
        assert!(redirection.apply(true, "", Current).is_err());
        assert!(Redirection::new("x", r"C:\b", r"C:\c").is_err());
    }
}
