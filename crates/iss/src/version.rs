// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Windows versions as `MinVersion` and `OnlyBelowVersion` write them.

use serde::{Deserialize, Serialize};

use crate::number::str_to_int;

/// One Windows version number.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
pub struct WindowsVersion {
    /// The major version, such as 10.
    pub major: u8,
    /// The minor version.
    pub minor: u8,
    /// The build number, such as 17763.
    pub build: u16,
}

/// A version condition: a version of Windows 9x and one of Windows NT, with a service pack.
///
/// Current Windows versions are all NT. A zero version means that no condition is set.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct VersionData {
    /// The Windows 9x version, which scripts for old versions still write before a comma.
    pub win: WindowsVersion,
    /// The Windows NT version.
    pub nt: WindowsVersion,
    /// The NT service pack, with the major number in the high byte.
    pub nt_service_pack: u16,
}

impl VersionData {
    /// Parses `[<9x version>,]<NT version>[sp<number>]`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (win, nt) = match text.split_once(',') {
            Some((win, nt)) => (split(win)?, nt),
            None => ((WindowsVersion::default(), 0), text),
        };
        if win.1 != 0 {
            return None;
        }
        let (nt, nt_service_pack) = split(nt)?;
        Some(Self {
            win: win.0,
            nt,
            nt_service_pack,
        })
    }
}

fn split(text: &str) -> Option<(WindowsVersion, u16)> {
    let lower = crate::text::trim(text).to_lowercase();
    let (numbers, service_pack) = match lower.split_once("sp") {
        Some((numbers, pack)) => (
            numbers,
            u16::from(u8::try_from(str_to_int(pack)?).ok()?) << 8,
        ),
        None => (lower.as_str(), 0),
    };
    let mut version = WindowsVersion::default();
    let mut parts = numbers.splitn(3, '.');
    let major = str_to_int(parts.next()?)?;
    version.major = u8::try_from(major).ok().filter(|&m| m <= 127)?;
    if let Some(minor) = parts.next() {
        version.minor = u8::try_from(str_to_int(minor)?).ok().filter(|&m| m <= 99)?;
    }
    if let Some(build) = parts.next() {
        version.build = u16::try_from(str_to_int(build)?).ok()?;
    }
    Some((version, service_pack))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        let v = VersionData::parse("10.0.17763").unwrap();
        assert_eq!(
            v.nt,
            WindowsVersion {
                major: 10,
                minor: 0,
                build: 17763
            }
        );
        assert_eq!(v.win, WindowsVersion::default());
        let v = VersionData::parse("4.1, 6.1sp1").unwrap();
        assert_eq!(
            (v.win.major, v.win.minor, v.nt.major, v.nt.minor),
            (4, 1, 6, 1)
        );
        assert_eq!(v.nt_service_pack, 0x100);
        assert_eq!(VersionData::parse("0,6").unwrap().nt.major, 6);
    }

    #[test]
    fn rejects_malformed_versions() {
        for bad in [
            "",
            "6.",
            "6.100",
            "128",
            "6.1.65536",
            "a",
            "4sp1,6",
            "6.1sp",
            "6.1.2.3",
            ".1",
        ] {
            assert_eq!(VersionData::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn orders_by_major_then_minor_then_build() {
        let nt = |s| VersionData::parse(s).unwrap().nt;
        assert!(nt("6.1.7601") < nt("6.2"));
        assert!(nt("10.0.17763") < nt("10.0.22000"));
    }
}
