// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The files that a compile produces: the installer, its disk slices and the manifest.

use std::{
    fs::{self, File},
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use setup_format::{
    data, issig,
    model::{DarkStyle, HeaderOptions, LocationFlags},
    program::{self, Mode, TABLE_RESOURCE_NAME, TABLE_SIZE, Table},
};
use sha2::{Digest, Sha256};

use crate::{
    compiler::Compiler,
    compress::{Destination, Encryption, slice_label, time_stamp_text},
    error::{Failure, Result, abort, message},
    path,
    pe::{self, Id},
    settings::{Architecture, LzmaLevel},
    style, theme,
};

/// Room for the settings to grow by, for each file, as the compile fills in where the files are.
const LOCATION_SLACK: u64 = 64;

const MAIN_ICON: &str = "MAINICON";

fn failed(error: io::Error) -> Failure {
    ispp::system_message(&error).into()
}

impl Architecture {
    fn extension(self) -> &'static str {
        match self {
            Self::X86 => ".e32",
            Self::X64 => ".e64",
        }
    }
}

impl Compiler<'_> {
    /// Takes the style that a directive names: one that is built in, a file of a VCL style, or a theme.
    fn read_style(&mut self, is_dynamic_dark: bool) -> Result<()> {
        let (directive, files) = if is_dynamic_dark {
            ("WizardStyleFileDynamicDark", &self.settings.wizard_dark)
        } else {
            ("WizardStyleFile", &self.settings.wizard)
        };
        let file = files.style.clone();
        if file.is_empty() {
            return Ok(());
        }
        let is_dark = is_dynamic_dark || self.setup.header.wizard_dark_style == DarkStyle::Dark;
        if let Some(name) = file.strip_prefix("builtin:") {
            let header = &mut self.setup.header;
            *(if is_dynamic_dark {
                &mut header.wizard_style_dynamic_dark
            } else {
                &mut header.wizard_style
            }) = name.to_owned();
            if let Some(tokens) = style::built_in(name, is_dark) {
                self.setup.header.wizard_theme =
                    theme::with(&self.setup.header.wizard_theme, is_dark, tokens);
            }
            return Ok(());
        }

        self.at_directive(directive);
        let is_theme = theme::is_theme(&file);
        if is_theme && is_dynamic_dark {
            return Err(format!(
                "\"{directive}\" names a theme. The one of \"WizardStyleFile\" has the values for dark mode too"
            )
            .into());
        }
        let file = self.in_source_dir(&file)?;
        self.status(&message!(STATUS_READING_IN_FILE, file))?;
        let data = match fs::read(path::on_disk(&file)) {
            Ok(data) => data,
            Err(error) => abort!(READ_ERROR, file, ispp::system_message(&error)),
        };
        if is_theme {
            self.setup.header.wizard_theme = theme::read(&data)
                .map_err(|error| format!("The theme \"{file}\" is not valid: {error}"))?;
        } else {
            let tokens = style::read(&data)
                .map_err(|error| format!("The style \"{file}\" is not valid: {error}"))?;
            self.setup.header.wizard_theme =
                theme::with(&self.setup.header.wizard_theme, is_dark, tokens);
        }
        self.at_no_line();
        Ok(())
    }

    /// Prepares the program that installs, before the files are compressed.
    pub(crate) fn prepare_program(&mut self) -> Result<Vec<u8>> {
        let architecture = self.settings.architecture;
        self.setup.header.is_64bit = architecture == Architecture::X64;
        let (name, mut program) = self.read_program("Setup", architecture)?;
        self.read_style(false)?;
        self.read_style(true)?;
        if !self.setup.header.wizard_theme.is_empty() {
            self.setup.header.wizard_theme = theme::finish(&self.setup.header.wizard_theme)
                .map_err(|error| format!("The style of the wizard is not valid: {error}"))?;
        }

        let mut resources = pe::resources(&program)?;
        let status = if self.setup.header.wizard_dark_style == DarkStyle::Light
            && self.settings.wizard.style.is_empty()
        {
            message!(STATUS_UPDATING_ICONS, name)
        } else {
            message!(STATUS_UPDATING_ICONS_AND_VSF, name)
        };
        self.status(&status)?;
        self.update_icons(&mut resources, true)?;
        self.status(&message!(STATUS_UPDATING_VERSION_INFO, name))?;
        let file_version = ispp::read_version_info(&mut io::Cursor::new(&program))
            .ok()
            .flatten()
            .and_then(|info| info.file_version)
            .map_or(0, |parts| {
                parts
                    .into_iter()
                    .fold(0, |all, part| all << 16 | u64::from(part))
            });
        self.update_version(&mut resources, Some(file_version));
        program = pe::set_resources(&program, &resources)?;
        self.set_compatibility(&mut program)?;
        if self
            .setup
            .header
            .options
            .contains(HeaderOptions::SIGNED_UNINSTALLER)
        {
            program = self.sign_uninstaller(program)?;
        }
        Ok(program)
    }

    /// Reads a program that comes with the compiler, such as `Setup.e64`. Also returns its name.
    fn read_program(
        &mut self,
        base: &str,
        architecture: Architecture,
    ) -> Result<(String, Vec<u8>)> {
        let read = |compiler: &Self, architecture: Architecture| {
            let name = format!("{base}{}", architecture.extension());
            let file = path::on_disk(&format!("{}{name}", compiler.settings.compiler_dir));
            fs::read(file).map(|program| (name, program))
        };
        match read(self, architecture) {
            Err(error)
                if error.kind() == io::ErrorKind::NotFound && architecture == Architecture::X86 =>
            {
                let Ok(found) = read(self, Architecture::X64) else {
                    return Err(format!("{base}.e32: {}", ispp::system_message(&error)).into());
                };
                self.uses_64bit_program = true;
                self.warn(
                    "This compiler has no 32-bit Setup program, so the installer has the 64-bit one. It requires \
                     64-bit Windows, and its [Code] section cannot call 32-bit DLLs."
                        .to_owned(),
                );
                Ok(found)
            }
            result => result.map_err(|error| {
                format!(
                    "{base}{}: {}",
                    architecture.extension(),
                    ispp::system_message(&error)
                )
                .into()
            }),
        }
    }

    /// Puts the icon of `SetupIconFile` into a program, or keeps the default icons for the installer's mode.
    fn update_icons(&mut self, resources: &mut pe::Resources, is_program: bool) -> Result<()> {
        let dark = |name: &str| format!("{name}_DARK");
        let dark_style = self.setup.header.wizard_dark_style;
        let has_icon = !self.settings.setup_icon_file.is_empty();
        if has_icon {
            self.at_directive("SetupIconFile");
            let file = self.in_source_dir(&self.settings.setup_icon_file)?;
            let icon = fs::read(path::on_disk(&file)).map_err(failed)?;
            pe::remove_icon(resources, MAIN_ICON);
            pe::remove_icon(resources, &dark(MAIN_ICON));
            if !pe::add_icon(resources, MAIN_ICON, &icon) {
                return Err("Resource update error: Icon file is invalid (87)".into());
            }
            self.at_no_line();
        } else if dark_style == DarkStyle::Light {
            pe::remove_icon(resources, &dark(MAIN_ICON));
        } else if dark_style == DarkStyle::Dark {
            pe::rename_icon(resources, &dark(MAIN_ICON), MAIN_ICON);
        }
        if !is_program {
            return Ok(());
        }
        if has_icon {
            pe::remove_icon(resources, "Z_UNINSTALLICON");
            pe::remove_icon(resources, &dark("Z_UNINSTALLICON"));
        }
        if dark_style != DarkStyle::Dynamic {
            for name in ["Z_GROUPICON", "Z_UNINSTALLICON"] {
                let unused = if dark_style == DarkStyle::Light {
                    dark(name)
                } else {
                    name.to_owned()
                };
                pe::remove_icon(resources, &unused);
            }
        }
        Ok(())
    }

    /// Writes the version resource: that of the installer, or that of the program in it, which has a version of its own.
    fn update_version(&self, resources: &mut pe::Resources, program_version: Option<u64>) {
        let info = &self.settings.version_info;
        let copyright = info.copyright.replace("(C)", "\u{a9}");
        let mut strings = vec![
            ("Comments", "This installation was built with NSH Setup."),
            ("CompanyName", info.company.as_str()),
        ];
        match program_version {
            Some(_) => strings.push(("FileDescription", "Setup/Uninstall")),
            None => strings.extend([
                ("FileDescription", info.description.as_str()),
                ("FileVersion", info.text_version.as_str()),
            ]),
        }
        strings.extend([
            ("LegalCopyright", copyright.as_str()),
            ("OriginalFileName", info.original_file_name.as_str()),
            ("ProductName", info.product_name.as_str()),
            ("ProductVersion", info.product_text_version.as_str()),
        ]);
        let file = program_version.unwrap_or(info.version);
        pe::set_version(
            resources,
            &pe::Version {
                file,
                product: info.product_version,
                strings,
            },
        );
    }

    fn set_compatibility(&self, program: &mut [u8]) -> Result<()> {
        let s = &self.settings;
        Ok(pe::set_compatibility(
            program,
            s.terminal_services_aware,
            s.dep_compatible,
            s.aslr_compatible,
        )?)
    }

    /// Has the program signed as an uninstaller, with the sign tools or by the user.
    fn sign_uninstaller(&mut self, mut program: Vec<u8>) -> Result<Vec<u8>> {
        let mode = Mode::Uninstaller.to_bytes();
        program[program::MODE_OFFSET..][..mode.len()].copy_from_slice(&mode);
        let dir = self.settings.signed_uninstaller_dir.clone();
        let extension = self.settings.architecture.extension();
        if !self.settings.sign_with.is_empty() {
            let file = path::on_disk(&format!("{dir}uninst{extension}.tmp"));
            fs::write(&file, &program).map_err(failed)?;
            let signed = self.sign(&file).and_then(|()| {
                let signed = fs::read(&file).map_err(failed)?;
                check_signed(&program, signed, || {
                    message!(SIGNED_FILE_CONTENTS_MISMATCH, file.display())
                })
            });
            let _ = fs::remove_file(&file);
            return match signed? {
                Some(signed) => Ok(signed),
                None => abort!(SIGN_TOOL_SUCCEEDED_BUT_NO_SIGNATURE),
            };
        }
        let digest = issig::to_hex(&Sha256::digest(&program));
        let name = format!(
            "{dir}uninst-{}-{}{extension}",
            env!("CARGO_PKG_VERSION"),
            &digest[..10]
        );
        let file = path::on_disk(&name);
        if file.exists() {
            self.status(&message!(STATUS_SIGNED_UNINSTALLER_EXISTING, name))?;
        } else {
            self.status(&message!(STATUS_SIGNED_UNINSTALLER_NEW, name))?;
            let temporary = path::on_disk(&format!("{name}.tmp"));
            fs::write(&temporary, &program).map_err(failed)?;
            fs::rename(&temporary, &file).map_err(failed)?;
        }
        let signed = fs::read(&file).map_err(failed)?;
        match check_signed(&program, signed, || {
            message!(SIGNED_FILE_CONTENTS_MISMATCH_RETRY, name)
        })? {
            Some(signed) => Ok(signed),
            None => abort!(SIGNATURE_NEEDED, name),
        }
    }

    /// Deletes what an earlier compile left in the output directory.
    pub(crate) fn empty_output_dir(&mut self, log: bool) -> Result<()> {
        let dir = path::on_disk(&self.settings.output_dir);
        let base = self.settings.output_base_filename.clone();
        if base.is_empty() {
            return Ok(());
        }
        let mut names = vec![format!("{base}.exe")];
        let entries = fs::read_dir(&dir).into_iter().flatten().flatten();
        let mut slices: Vec<String> = entries
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        slices.retain(|name| is_slice(name, &base));
        slices.sort();
        names.extend(slices);
        for name in names {
            if fs::remove_file(dir.join(&name)).is_ok() && log {
                self.status(&message!(STATUS_DELETING_PREVIOUS, name))?;
            }
        }
        Ok(())
    }

    /// Creates the installer, and returns its path.
    pub(crate) fn create_installer(
        &mut self,
        program: &[u8],
        encryption: &Encryption,
    ) -> Result<String> {
        let name = format!(
            "{}{}.exe",
            self.settings.output_dir, self.settings.output_base_filename
        );
        let file = path::on_disk(&name);
        if self.settings.loader_architecture.is_some() {
            self.create_with_loader(&file, program, encryption)?;
        } else {
            self.create_without_loader(&file, program, encryption)?;
        }
        if !self.settings.sign_with.is_empty() {
            self.status(&message!(STATUS_SIGNING_SETUP))?;
            self.sign(&file)?;
        }
        let size = fs::metadata(&file).map_err(failed)?.len();
        let tenths = (size * 10 + 0xf_ffff) >> 20;
        self.status(&format!(
            "   Size of resulting EXE: {}.{} MB / {} bytes",
            with_separators(tenths / 10),
            tenths % 10,
            with_separators(size)
        ))?;
        Ok(name)
    }

    fn create_without_loader(
        &mut self,
        file: &Path,
        program: &[u8],
        encryption: &Encryption,
    ) -> Result<()> {
        self.create_file(file)?.write_all(program).map_err(failed)?;
        let data_file = path::on_disk(&format!(
            "{}{}-0.bin",
            self.settings.output_dir, self.settings.output_base_filename
        ));
        let mut reserve = 0;
        let mut data_room = u64::MAX;
        if self.settings.disk_spanning {
            data_room = self.data_room(encryption)?;
            reserve = self.clusters(program.len() as u64)
                + self.clusters(data_room)
                + self.clusters(self.settings.reserve_bytes);
        }
        self.compress_files(encryption, Destination::Slices { reserve })?;
        let data = self.data(encryption)?;
        if data.len() as u64 > data_room {
            abort!(SETUP0_MISMATCH);
        }
        self.create_file(&data_file)?
            .write_all(&data)
            .map_err(failed)
    }

    fn create_with_loader(
        &mut self,
        file: &Path,
        program: &[u8],
        encryption: &Encryption,
    ) -> Result<()> {
        let architecture = self.settings.loader_architecture.unwrap_or_default();
        let (_, mut loader) = self.read_program("SetupLdr", architecture)?;
        let mut resources = pe::resources(&loader)?;
        if !self.settings.setup_icon_file.is_empty()
            || self.setup.header.wizard_dark_style != DarkStyle::Dynamic
        {
            self.status(&message!(STATUS_UPDATING_ICONS, "Setup.exe"))?;
            self.update_icons(&mut resources, false)?;
        }
        self.update_version(&mut resources, None);
        let table_name = Id::Number(TABLE_RESOURCE_NAME);
        resources.retain(|(type_id, name, _), _| (type_id, name) != (&pe::RT_RCDATA, &table_name));
        resources.insert((pe::RT_RCDATA, table_name.clone(), 0), vec![0; TABLE_SIZE]);
        loader = pe::set_resources(&loader, &resources)?;
        self.set_compatibility(&mut loader)?;
        let table_offset = pe::resource_offset(&loader, &pe::RT_RCDATA, &table_name)
            .ok_or("The installer has no resource for the offset table")?;

        let mut out = self.create_file(file)?;
        out.write_all(&loader).map_err(failed)?;
        let mut table = Table::default();
        let spanning = self.settings.disk_spanning;
        if !spanning {
            table.files = loader.len() as u64;
            self.compress_files(encryption, Destination::Program(&mut out))?;
        }

        table.program = out.seek(SeekFrom::End(0)).map_err(failed)?;
        self.status(&message!(STATUS_COMPRESSING_SETUP_EXE))?;
        table.program_size =
            u32::try_from(program.len()).map_err(|_| "The Setup program is too large")?;
        table.program_crc = crc32fast::hash(program);
        let preset = match self.settings.internal_level {
            None | Some(LzmaLevel::Fast) => 0,
            Some(LzmaLevel::Normal) => 4,
            Some(LzmaLevel::Max) => 6,
            Some(LzmaLevel::Ultra | LzmaLevel::Ultra64) => 9,
        };
        program::write_program(&mut out, program, preset).map_err(failed)?;

        // The data comes last, as its size is only known once all files are compressed.
        table.data = out.stream_position().map_err(failed)?;
        let mut data_room = u64::MAX;
        if spanning {
            data_room = self.data_room(encryption)?;
            let reserve =
                self.clusters(table.data + data_room) + self.clusters(self.settings.reserve_bytes);
            self.compress_files(encryption, Destination::Slices { reserve })?;
        }
        let data = self.data(encryption)?;
        if data.len() as u64 > data_room {
            abort!(SETUP0_MISMATCH);
        }
        out.write_all(&data).map_err(failed)?;
        table.total_size = table.data + data.len() as u64;
        self.status(&message!(STATUS_UPDATING_VERSION_INFO, "Setup.exe"))?;
        out.seek(SeekFrom::Start(table_offset as u64))
            .map_err(failed)?;
        out.write_all(&table.to_bytes()).map_err(failed)
    }

    fn data(&self, encryption: &Encryption) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        data::write(
            &mut out,
            &self.setup,
            &encryption.header,
            encryption.key.as_ref(),
        )
        .map_err(failed)?;
        Ok(out)
    }

    /// How much room to keep for the data on the first disk, before it is known where the files are.
    fn data_room(&self, encryption: &Encryption) -> Result<u64> {
        // A digest does not compress, and the data does not have them yet.
        let growth = self.setup.locations.len() as u64 * (32 + LOCATION_SLACK) + 1024;
        Ok(self.data(encryption)?.len() as u64 + growth)
    }

    /// Rounds a size up to whole clusters of the disk.
    fn clusters(&self, size: u64) -> u64 {
        size.next_multiple_of(self.settings.disk_cluster_size.max(1))
    }

    /// Creates a file, and tries again for a while when another program, such as a virus scanner, uses it.
    fn create_file(&mut self, file: &Path) -> Result<File> {
        const TRIES: u32 = 4;
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        for left in (0..=TRIES).rev() {
            let result = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(file);
            let error = match result {
                Ok(file) => return Ok(file),
                Err(error) => error,
            };
            // Access denied, a sharing violation and a lock violation.
            let in_use = cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33));
            if left == 0 || !in_use {
                return Err(failed(error));
            }
            self.status(&message!(
                STATUS_OUTPUT_FILE_IN_USE,
                error.raw_os_error().unwrap_or(0),
                name
            ))?;
            for _ in 0..10 {
                thread::sleep(Duration::from_millis(100));
                self.idle()?;
            }
        }
        unreachable!("the last try returns")
    }

    pub(crate) fn manifest_file(&self) -> Result<Option<PathBuf>> {
        let s = &self.settings;
        if s.output_manifest_file.is_empty() {
            return Ok(None);
        }
        Ok(Some(path::on_disk(&self.in_dir(
            &s.output_manifest_file,
            &s.output_dir,
            false,
        )?)))
    }

    /// Writes the list of the files in the installer.
    pub(crate) fn create_manifest(&self, file: &Path) -> Result<()> {
        let mut out = String::from(
            "Index\tSourceFilename\tTimeStamp\tVersion\tSHA256Sum\tOriginalSize\tFirstSlice\tLastSlice\tStartOffset\t\
             ChunkSuboffset\tChunkCompressedSize\tEncrypted\tISSigKeyID\r\n",
        );
        let label = |slice| slice_label(slice, self.settings.slices_per_disk);
        for (index, (location, source)) in
            self.setup.locations.iter().zip(&self.sources).enumerate()
        {
            let has = |flag| location.flags.contains(flag);
            let part = |shift: u32| (location.file_version >> shift) as u16;
            let version = if has(LocationFlags::VERSION_INFO_VALID) {
                format!("{}.{}.{}.{}", part(48), part(32), part(16), part(0))
            } else {
                String::new()
            };
            let fields = [
                index.to_string(),
                source.path.clone(),
                time_stamp_text(location.time_stamp, has(LocationFlags::TIME_STAMP_IN_UTC)),
                version,
                issig::to_hex(&location.sha256),
                location.original_size.to_string(),
                label(location.first_slice),
                label(location.last_slice),
                location.start_offset.to_string(),
                location.chunk_suboffset.to_string(),
                location.chunk_compressed_size.to_string(),
                if has(LocationFlags::CHUNK_ENCRYPTED) {
                    "yes"
                } else {
                    "no"
                }
                .to_owned(),
                source.key_id.clone(),
            ];
            out.push_str(&fields.join("\t"));
            out.push_str("\r\n");
        }
        fs::write(file, out).map_err(failed)
    }
}

/// Checks that a signed program is the unsigned one with a signature. Returns `None` when it is not signed.
fn check_signed(
    unsigned: &[u8],
    signed: Vec<u8>,
    mismatch: impl Fn() -> String,
) -> Result<Option<Vec<u8>>> {
    const MAX_SIGNATURE: usize = 0x10_0000;
    let (offset, size) = pe::signature(&signed).ok_or("ReadSignatureAndChecksumFields failed")?;
    if offset == 0 {
        return if signed == unsigned {
            Ok(None)
        } else {
            Err(mismatch().into())
        };
    }
    // Signing pads the program to 8 bytes.
    let (offset, size) = (offset as usize, size as usize);
    let is_valid = offset == unsigned.len().next_multiple_of(8)
        && size < MAX_SIGNATURE
        && offset.checked_add(size) == Some(signed.len());
    if !is_valid {
        abort!(SIGNATURE_INVALID);
    }
    let mut stripped =
        pe::without_signature(&signed).ok_or("ReadSignatureAndChecksumFields failed")?;
    stripped.truncate(unsigned.len());
    if pe::without_signature(unsigned).as_ref() == Some(&stripped) {
        Ok(Some(signed))
    } else {
        Err(mismatch().into())
    }
}

/// Whether a file name is that of a disk slice, such as `setup-1.bin` or `setup-2a.bin`.
fn is_slice(name: &str, base: &str) -> bool {
    let (name, base) = (name.to_lowercase(), base.to_lowercase());
    let Some(rest) = name
        .strip_prefix(&base)
        .and_then(|rest| rest.strip_prefix('-'))
    else {
        return false;
    };
    let letters = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let extension = letters
        .strip_prefix(|c: char| c.is_ascii_lowercase())
        .unwrap_or(letters);
    letters.len() < rest.len() && extension == ".bin"
}

/// Writes a number with commas between its thousands.
fn with_separators(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_slices() {
        for name in ["Setup-1.bin", "setup-12a.BIN", "setup-0.bin"] {
            assert!(is_slice(name, "setup"), "{name}");
        }
        for name in [
            "setup-.bin",
            "setup-1ab.bin",
            "setup-1.binx",
            "setup1.bin",
            "other-1.bin",
        ] {
            assert!(!is_slice(name, "setup"), "{name}");
        }
    }

    #[test]
    fn separates_thousands() {
        assert_eq!(with_separators(12), "12");
        assert_eq!(with_separators(123_456), "123,456");
        assert_eq!(with_separators(1_234_567), "1,234,567");
    }
}
