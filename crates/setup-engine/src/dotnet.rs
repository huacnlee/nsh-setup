// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Where the .NET Framework is, and its global assembly cache.

use setup_win::{
    Code,
    assembly::{AssemblyCache, Disposition, OpenError},
    files,
    registry::{Access, Key, Root, View, key_exists},
    system::Architecture,
};

use crate::{Error, Result, app::App, delphi::parse_version, messages::Messages, path};

const FRAMEWORK: &str = r"SOFTWARE\Microsoft\.NETFramework";
const VERSIONS: [(&str, &str); 3] = [
    ("4.0", "v4.0.30319"),
    ("2.0", "v2.0.50727"),
    ("1.1", "v1.1.4322"),
];

/// The directory with all versions.
pub fn directory(view: View, messages: &Messages) -> Result<String> {
    Key::open(view, Root::LOCAL_MACHINE, FRAMEWORK, Access::Read)
        .ok()
        .and_then(|key| key.string("InstallRoot"))
        .filter(|directory| !directory.is_empty())
        .ok_or_else(|| messages.internal_error(".NET Framework not found"))
}

/// The directory of a version, or of the newest one.
pub fn version_directory(view: View, version: Option<&str>, messages: &Messages) -> Result<String> {
    let root = directory(view, messages)?;
    VERSIONS
        .iter()
        .filter(|(name, _)| version.is_none_or(|version| version == *name))
        .find(|(name, _)| {
            let policy = format!(r"{FRAMEWORK}\Policy\v{name}");
            key_exists(view, Root::LOCAL_MACHINE, &policy)
        })
        .map(|(_, directory)| path::combine(&root, directory))
        .ok_or_else(|| {
            messages.internal_error(&match version {
                Some(version) => format!(".NET Framework version {version} not found"),
                None => ".NET Framework not found".to_owned(),
            })
        })
}

/// The versions of `TDotNetVersion`: their key, and the least release for the ones that replace version 4.0.
const RELEASES: [(&str, u32); 17] = [
    ("v1.1.4322", 0),
    ("v2.0.50727", 0),
    ("v3.0", 0),
    ("v3.5", 0),
    (r"v4\Client", 0),
    (r"v4\Full", 0),
    (r"v4\Full", 378_389),
    (r"v4\Full", 378_675),
    (r"v4\Full", 379_893),
    (r"v4\Full", 393_295),
    (r"v4\Full", 394_254),
    (r"v4\Full", 394_802),
    (r"v4\Full", 460_798),
    (r"v4\Full", 461_308),
    (r"v4\Full", 461_808),
    (r"v4\Full", 528_040),
    (r"v4\Full", 533_320),
];

/// Whether a version of `TDotNetVersion` or a newer one of its kind is installed.
pub fn is_installed(view: View, version: i32, service_pack: u32) -> bool {
    let Some((key, release)) = usize::try_from(version)
        .ok()
        .and_then(|version| RELEASES.get(version))
    else {
        return false;
    };
    let key = format!(r"SOFTWARE\Microsoft\NET Framework Setup\NDP\{key}");
    let number = |key: &str, name: &str| {
        Key::open(view, Root::LOCAL_MACHINE, key, Access::Read)
            .ok()?
            .dword(name)
    };
    let install = match key.ends_with("v3.0") {
        true => number(&format!(r"{key}\Setup"), "InstallSuccess"),
        false => number(&key, "Install"),
    };
    let pack_name = if version >= 4 { "Servicing" } else { "SP" };
    install == Some(1)
        && number(&key, pack_name).is_some_and(|pack| pack >= service_pack)
        && (*release == 0 || number(&key, "Release").is_some_and(|found| found >= *release))
}

/// The number of a version such as `8.0.1`, or `None` for previews and other names.
fn release_version(name: &str) -> Option<u64> {
    let name = name.split('+').next()?;
    let parts: Vec<&str> = name.split('.').collect();
    let is_number = |part: &&str| {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && (part.len() == 1 || !part.starts_with('0'))
    };
    (parts.len() == 3 && parts.iter().all(is_number))
        .then(|| parse_version(name))
        .flatten()
}

impl App {
    /// The directory of the .NET runtimes for a processor.
    fn runtime_directory(&self, architecture: Architecture, name: &str) -> String {
        let key = format!(r"SOFTWARE\dotnet\Setup\InstalledVersions\{name}");
        let registered = Key::open(View::Bit32, Root::LOCAL_MACHINE, &key, Access::Read)
            .ok()
            .and_then(|key| key.string("InstallLocation"))
            .filter(|directory| path::is_rooted(directory));
        if let Some(directory) = registered {
            return directory;
        }
        let root = match architecture {
            Architecture::X86 => &self.system.program_files_32,
            _ => &self.system.program_files_64,
        };
        let directory = path::add_backslash(root) + "dotnet";
        let is_emulated = architecture == Architecture::X64
            && self.system.machine.processor == Architecture::Arm64;
        if is_emulated {
            directory + r"\x64"
        } else {
            directory
        }
    }

    /// Whether a .NET runtime is there that programs for a version can use.
    pub fn is_dotnet_runtime_installed(
        &self,
        runtime: &str,
        least: u64,
        architecture: Architecture,
    ) -> Result<bool> {
        let name = match architecture {
            Architecture::X86 => "x86",
            Architecture::X64 => "x64",
            Architecture::Arm64 => "arm64",
            _ => return Ok(false),
        };
        if !self.system.machine.supports(architecture) {
            return Ok(false);
        }
        let not_found = |code: &Code| matches!(code.0, 2 | 3);
        let directory = format!(
            r"{}shared\{runtime}\",
            path::add_backslash(&self.runtime_directory(architecture, name))
        );
        let mut find = files::find(&format!("{directory}*"));
        if let Some(code) = find.error() {
            return match not_found(&code) {
                true => Ok(false),
                false => Err(self.windows_error("FindFirstFile", code)),
            };
        }
        // A later version can still be right after an error.
        let mut failure = None;
        for found in find.by_ref() {
            let fits = found.attributes.is_directory()
                && release_version(&found.name)
                    .is_some_and(|version| version >> 48 == least >> 48 && version >= least);
            if !fits {
                continue;
            }
            // Without this file, the directory is only what an uninstaller left.
            match files::attributes(&format!(r"{directory}{}\{runtime}.deps.json", found.name)) {
                Ok(attributes) if !attributes.is_directory() => return Ok(true),
                Ok(_) => {}
                Err(code) => failure = failure.or(Some(code).filter(|code| !not_found(code))),
            }
        }
        if let Some(code) = find.error() {
            return Err(self.windows_error("FindNextFile", code));
        }
        match failure {
            Some(code) => Err(self.windows_error("GetFileAttributes", code)),
            None => Ok(false),
        }
    }

    /// Opens the global assembly cache with the newest .NET Framework.
    fn open_assembly_cache(&self) -> Result<AssemblyCache> {
        let directory = version_directory(View::Default, None, &self.messages)?;
        let file = path::add_backslash(&directory) + "Fusion.dll";
        // SAFETY: the registry of the system says that the .NET Framework is there.
        unsafe { AssemblyCache::open(&file) }.map_err(|error| {
            self.internal_error(match error {
                OpenError::Load => format!("Failed to load .NET Framework DLL \"{file}\""),
                OpenError::Function => {
                    "Failed to get address of .NET Framework CreateAssemblyCache function".into()
                }
                OpenError::Create => ".NET Framework CreateAssemblyCache function failed".into(),
            })
        })
    }

    fn assembly_error(&self, function: &str, result: i32) -> Error {
        let text = Code(result as u32).describe();
        self.messages.object_failed(function, result, &text)
    }

    /// Puts an assembly into the global assembly cache.
    pub fn install_assembly(&self, path: &str) -> Result<()> {
        self.open_assembly_cache()?
            .install(path)
            .map_err(|result| self.assembly_error("InstallAssembly", result))
    }

    /// Takes an assembly out of the global assembly cache.
    pub fn uninstall_assembly(&mut self, name: &str) -> Result<()> {
        let disposition = self
            .open_assembly_cache()?
            .uninstall(name)
            .map_err(|result| self.assembly_error("UninstallAssembly", result))?;
        // This is no error, and the original does not say it.
        if disposition != Disposition::UNINSTALLED {
            self.log(format!(
                "The assembly was not removed from the GAC: {} ({}).",
                disposition.name(),
                disposition.0
            ));
        }
        Ok(())
    }
}
