// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Files.

use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    os::windows::fs::OpenOptionsExt,
};

use setup_format::{
    issig::{self, PublicKey, VerifyError},
    model::{
        File, FileKind, FileOptions, HeaderOptions, LocationFlags, Verification, VerificationKind,
    },
    program,
};
use setup_win::{
    Code,
    dialogs::{Answer, Buttons, Kind as BoxKind},
    files,
    registry::{Access, Key, Root, Type, View},
    security, shell,
    system::{self, Time},
};
use sha2::{Digest, Sha256};

use super::{ForAll, Installation, Registration, UninstallerFile, dirs::MakeDir};
use crate::{
    Error, IS_64BIT, Result,
    app::{App, Cx, RETRY_SKIP_CANCEL, bits},
    archive,
    delphi::add_period,
    download::{Login, Received, signature_url},
    path,
    ui::Question,
    uninstall_log::{FileFlags, Kind, SHARED_COUNT_64BIT},
    uninstall_messages,
};

const SHARE_READ: u32 = 1;

/// Where a file comes from.
#[derive(Clone, Copy)]
enum Source<'a> {
    /// The installer has it, as the location with this number.
    Packed(usize),
    /// It is copied.
    External(&'a str),
    /// It is downloaded.
    Download(&'a str),
    /// It is in an archive.
    Archive(&'a archive::Search, &'a archive::Found),
}

/// What is known about a try to install a file, for when it fails.
#[derive(Default)]
struct Attempt {
    dest: String,
    /// The new file under another name, while it has not its own yet.
    temp: String,
    /// Only a file extracted from the installer can be the source of later copies.
    extracted: Option<usize>,
    deletes_temp: bool,
    counted: bool,
    /// The message of what was being done.
    operation: Option<&'static str>,
}

fn time_text(ticks: u64) -> String {
    match Time::from_ticks(ticks) {
        Some(time) => format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            time.year, time.month, time.day, time.hour, time.minute, time.second, time.millisecond
        ),
        None => "(invalid)".to_owned(),
    }
}

fn version_text(version: Option<u64>) -> String {
    match version {
        Some(version) => format!(
            "{}.{}.{}.{}",
            version >> 48,
            version >> 32 & 0xffff,
            version >> 16 & 0xffff,
            version & 0xffff
        ),
        None => "(none)".to_owned(),
    }
}

/// Opens a file that nobody else may write.
fn open(path: &str) -> std::io::Result<fs::File> {
    fs::File::options()
        .read(true)
        .share_mode(SHARE_READ)
        .open(path)
}

/// The SHA-256 digest of a file.
pub(crate) fn digest(file: &mut fs::File) -> std::io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    file.seek(SeekFrom::Start(0))?;
    let mut buffer = vec![0; 1 << 16];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize().into()),
            len => hash.update(&buffer[..len]),
        }
    }
}

/// The bytes of a text as Windows has it.
fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

impl App {
    /// Makes an error of the system, for something done with a file.
    pub(crate) fn io_error(&self, function: &str, error: &std::io::Error) -> Error {
        match error.raw_os_error() {
            Some(code) => self.windows_error(function, Code(code as u32)),
            None => error.to_string().into(),
        }
    }

    fn verification_error(&mut self, text: &str, message: &str, signature: &str) -> Error {
        self.log(format!("Verification error: {text}."));
        let reason = self.messages.format(message, &[path::name(signature)]);
        self.messages.error("SourceVerificationFailed", &[&reason])
    }

    /// The keys that a file can be signed with, by their indexes. All are allowed without an index.
    pub(crate) fn public_keys(&self, allowed: &[u32]) -> Result<Vec<PublicKey>> {
        Ok(self
            .setup
            .issig_keys
            .iter()
            .enumerate()
            .filter(|(index, _)| allowed.is_empty() || allowed.contains(&(*index as u32)))
            .map(|(_, key)| PublicKey::new(&key.public_x, &key.public_y))
            .collect::<std::result::Result<_, _>>()?)
    }

    /// Checks the signature next to a file, and returns the digest that the file must have.
    pub(crate) fn verify_signature(
        &mut self,
        file: &fs::File,
        path: &str,
        checks_name: bool,
        allowed: &[u32],
    ) -> Result<[u8; 32]> {
        let signature = format!("{path}.issig");
        let Ok(data) = fs::read(&signature) else {
            let text = "Signature file does not exist";
            return Err(self.verification_error(
                text,
                "VerificationSignatureDoesntExist",
                &signature,
            ));
        };
        let keys = self.public_keys(allowed)?;
        let signed = issig::verify(issig::decode(&data), &keys).map_err(|error| {
            let (text, message) = match error {
                VerifyError::Malformed => {
                    ("Signature is malformed", "VerificationSignatureInvalid")
                }
                VerifyError::KeyNotFound => ("No matching key found", "VerificationKeyNotFound"),
                VerifyError::Bad => ("Signature is bad", "VerificationSignatureInvalid"),
            };
            self.verification_error(text, message, &signature)
        })?;
        if checks_name
            && !signed.file_name.is_empty()
            && !path::same(path::name(path), &signed.file_name)
        {
            let text = "File name is incorrect";
            return Err(self.verification_error(text, "VerificationFileNameIncorrect", ""));
        }
        if !file
            .metadata()
            .is_ok_and(|metadata| metadata.len() == signed.size)
        {
            let text = "File size is incorrect";
            return Err(self.verification_error(text, "VerificationFileSizeIncorrect", ""));
        }
        Ok(signed.hash)
    }

    /// Makes an error of a file that has not the digest that it must have.
    pub(crate) fn hash_error(&mut self) -> Error {
        self.verification_error(
            "File hash is incorrect",
            "VerificationFileHashIncorrect",
            "",
        )
    }
}

impl Cx<'_> {
    /// Adds to the progress, but not over what was expected of a file.
    fn add_expected(&mut self, added: u64, maximum: i64) -> Result<()> {
        self.set_done(self.done.saturating_add(added as i64).min(maximum))?;
        self.process_events()
    }

    /// Copies a file, and verifies it on the way.
    fn copy_file(
        &mut self,
        source: &str,
        to: &mut fs::File,
        verification: Option<&Verification>,
        size: i64,
    ) -> Result<()> {
        let mut from = open(source).map_err(|error| self.io_error("CreateFile", &error))?;
        let expected = match verification {
            Some(verification) => match verification.kind {
                VerificationKind::None => None,
                VerificationKind::Hash => Some(verification.hash),
                VerificationKind::IsSig => {
                    Some(self.verify_signature(&from, source, true, &verification.allowed_keys)?)
                }
            },
            None => None,
        };
        let maximum = self.done + size;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        let length = from.metadata().map_or(0, |metadata| metadata.len());
        to.set_len(length)
            .map_err(|error| self.io_error("SetEndOfFile", &error))?;
        let mut left = length;
        while left > 0 {
            let len = left.min(buffer.len() as u64) as usize;
            from.read_exact(&mut buffer[..len])
                .map_err(|error| self.io_error("ReadFile", &error))?;
            to.write_all(&buffer[..len])
                .map_err(|error| self.io_error("WriteFile", &error))?;
            hash.update(&buffer[..len]);
            left -= len as u64;
            self.add_expected(len as u64, maximum)?;
        }
        if let Some(expected) = expected {
            if hash.finalize()[..] != expected {
                return Err(self.hash_error());
            }
            self.log("Verification successful.");
        }
        self.set_done(maximum)
    }

    /// Downloads the file of an entry. `path` is where `to` is.
    fn download_entry(
        &mut self,
        file: &File,
        url: &str,
        to: &mut fs::File,
        path: &str,
        size: i64,
    ) -> Result<()> {
        let login = Login {
            user: self.expand(&file.download_user_name)?,
            password: self.expand(&file.download_password)?,
        };
        let maximum = self.done + size;
        let mut last = 0;
        let mut on_progress = |cx: &mut Cx<'_>, _: &str, received: Option<Received>| {
            if let Some(Received { progress, .. }) = received {
                let added = progress - last;
                last = progress;
                cx.set_done((cx.done + added).min(maximum))?;
            }
            cx.process_events().map(|()| true)
        };
        if file.verification.kind != VerificationKind::IsSig {
            return self.download_file(url, &login, to, "", &file.verification, &mut on_progress);
        }
        let signature = format!("{path}.issig");
        let result = (|| {
            let mut signature_file = fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .share_mode(0)
                .open(&signature)
                .map_err(|error| self.io_error("CreateFile", &error))?;
            let source = self.expand(&file.download_issig_source)?;
            let source = signature_url(url, &source)?;
            self.download_file(
                &source,
                &login,
                &mut signature_file,
                "",
                &Verification::default(),
                &mut |cx, _, _| cx.process_events().map(|()| true),
            )?;
            drop(signature_file);
            self.download_file(url, &login, to, path, &file.verification, &mut on_progress)
        })();
        let _ = files::delete(&signature);
        result
    }
}

impl Installation<'_, '_> {
    /// Remembers where a packed file is, unless the place now has another one.
    fn set_installed(&mut self, extracted: Option<usize>, path: &str) {
        for installed in &mut self.installed {
            if installed
                .as_ref()
                .is_some_and(|installed| path::same(installed, path))
            {
                *installed = None;
            }
        }
        if let Some(index) = extracted {
            self.installed[index] = Some(path.to_owned());
        }
    }

    /// Asks whether to replace a file, with an answer that can hold for all files. `overwrites` is the answer that
    /// replaces it, and the other one is the default.
    fn asks_to_keep(&mut self, dest: &str, is_newer: bool) -> bool {
        let for_all = match is_newer {
            true => self.when_newer,
            false => self.when_exists,
        };
        match for_all {
            ForAll::Overwrite => return false,
            ForAll::Keep => {
                self.cx
                    .log("User opted not to overwrite the existing file. Skipping.");
                return true;
            }
            ForAll::Ask => {}
        }
        let names = match is_newer {
            true => [
                "ExistingFileNewerSelectAction",
                "ExistingFileNewer2",
                "ExistingFileNewerKeepExisting",
                "ExistingFileNewerOverwriteExisting",
                "ExistingFileNewerOverwriteOrKeepAll",
            ],
            false => [
                "FileExistsSelectAction",
                "FileExists2",
                "FileExistsOverwriteExisting",
                "FileExistsKeepExisting",
                "FileExistsOverwriteOrKeepAll",
            ],
        };
        let messages = self.cx.messages.clone();
        let [instruction, text, first, second, verification] = names.map(|name| messages.get(name));
        let text = format!("{}\r\n\r\n{text}", path::to_normal(dest));
        let (default, overwrites) = match is_newer {
            true => (Answer::YES, Answer::NO),
            false => (Answer::NO, Answer::YES),
        };
        let question = Question {
            instruction,
            text: &text,
            caption: "",
            kind: match is_newer {
                true => BoxKind::Error,
                false => BoxKind::Confirmation,
            },
            buttons: Buttons::YES_NO,
            labels: &[first, second],
            verification,
            right_to_left: false,
            shield: Answer::FAILED,
        };
        let (answer, checked) = self.cx.ask(&question, Some(default));
        let keeps = answer != overwrites;
        if checked {
            let for_all = if keeps {
                ForAll::Keep
            } else {
                ForAll::Overwrite
            };
            match is_newer {
                true => self.when_newer = for_all,
                false => self.when_exists = for_all,
            }
        }
        if keeps {
            self.cx
                .log("User opted not to overwrite the existing file. Skipping.");
        }
        keeps
    }

    /// Decides whether to replace a file that exists.
    fn replaces(
        &mut self,
        file: &File,
        source: Source<'_>,
        time: Option<u64>,
        is_protected: bool,
        attempt: &mut Attempt,
    ) -> Result<bool> {
        let options = file.options;
        let dest = attempt.dest.clone();
        self.cx.log("Dest file exists.");
        if options.contains(FileOptions::ONLY_IF_DOESNT_EXIST) {
            self.cx.log("Skipping due to \"onlyifdoesntexist\" flag.");
            return Ok(false);
        }
        attempt.operation = Some("ErrorReadingExistingDest");
        let existing_time = files::written(&dest);
        self.cx.log(match existing_time {
            Some(time) => format!("Time stamp of existing file: {}", time_text(time)),
            None => "Time stamp of existing file: (failed to read)".to_owned(),
        });
        let may_ask = options.contains(FileOptions::PROMPT_IF_OLDER) && !is_protected;
        let mut compares_time = options.contains(FileOptions::IGNORE_VERSION);
        if !compares_time {
            let setup = self.cx.setup.clone();
            let version = match source {
                Source::Packed(index) => {
                    let location = &setup.locations[index];
                    let has_version = location.flags.contains(LocationFlags::VERSION_INFO_VALID);
                    has_version.then_some(location.file_version)
                }
                Source::External(path) => files::version(path),
                Source::Download(_) => return Err(self.unexpected("Download")),
                Source::Archive(..) => return Err(self.unexpected("ExtractArchive")),
            };
            self.cx
                .log(format!("Version of our file: {}", version_text(version)));
            let existing = files::version(&dest);
            self.cx.log(format!(
                "Version of existing file: {}",
                version_text(existing)
            ));
            if existing > version {
                if !may_ask {
                    self.cx.log("Existing file is a newer version. Skipping.");
                    return Ok(false);
                }
                if self.asks_to_keep(&dest, true) {
                    return Ok(false);
                }
            } else if existing == version && existing.is_none() {
                compares_time = true;
            } else if existing == version && !options.contains(FileOptions::OVERWRITE_SAME_VERSION)
            {
                if options.contains(FileOptions::REPLACE_SAME_VERSION_IF_CONTENTS_DIFFER) {
                    if self.has_same_contents(source, &dest, attempt)? {
                        return Ok(false);
                    }
                } else if options.contains(FileOptions::COMPARE_TIME_STAMP) {
                    compares_time = true;
                } else {
                    self.cx.log("Same version. Skipping.");
                    return Ok(false);
                }
            }
        }
        if compares_time && options.contains(FileOptions::COMPARE_TIME_STAMP) {
            let (Some(time), Some(existing)) = (time, existing_time) else {
                self.cx.log("Couldn't read time stamp. Skipping.");
                return Ok(false);
            };
            if existing == time {
                self.cx.log("Same time stamp. Skipping.");
                return Ok(false);
            }
            if existing > time {
                if !may_ask {
                    self.cx
                        .log("Existing file has a later time stamp. Skipping.");
                    return Ok(false);
                }
                if self.asks_to_keep(&dest, true) {
                    return Ok(false);
                }
            }
        }
        attempt.operation = None;
        if is_protected {
            self.cx
                .log("Existing file is protected by Windows File Protection. Skipping.");
            return Ok(false);
        }
        if options.contains(FileOptions::CONFIRM_OVERWRITE) && self.asks_to_keep(&dest, false) {
            return Ok(false);
        }
        self.make_writable(file, attempt)
    }

    fn unexpected(&self, flag: &str) -> Error {
        self.cx.internal_error(format!("Unexpected {flag} flag"))
    }

    fn has_same_contents(
        &mut self,
        source: Source<'_>,
        dest: &str,
        attempt: &mut Attempt,
    ) -> Result<bool> {
        let existing = fs::File::open(dest).and_then(|mut file| digest(&mut file));
        let Ok(existing) = existing else {
            self.cx
                .log("Failed to read existing file's SHA-256 hash. Proceeding.");
            return Ok(false);
        };
        let own = match source {
            Source::Packed(index) => self.cx.setup.locations[index].sha256,
            Source::External(path) => {
                attempt.operation = Some("ErrorReadingSource");
                fs::File::open(path)
                    .and_then(|mut file| digest(&mut file))
                    .map_err(|error| self.cx.io_error("ReadFile", &error))?
            }
            Source::Download(_) => return Err(self.unexpected("Download")),
            Source::Archive(..) => return Err(self.unexpected("ExtractArchive")),
        };
        attempt.operation = Some("ErrorReadingExistingDest");
        let is_same = existing == own;
        self.cx.log(match is_same {
            true => "Existing file's SHA-256 hash matches our file. Skipping.",
            false => "Existing file's SHA-256 hash is different from our file. Proceeding.",
        });
        Ok(is_same)
    }

    /// Clears the read-only attribute of a file that is replaced. Returns whether to go on.
    fn make_writable(&mut self, file: &File, attempt: &mut Attempt) -> Result<bool> {
        let overwrites = file.options.contains(FileOptions::OVERWRITE_READ_ONLY);
        while let Ok(found) = files::attributes(&attempt.dest)
            && found.is_read_only()
        {
            if !overwrites {
                let text = self.cx.messages.get("ExistingFileReadOnly2").to_owned();
                let labels = [
                    "ExistingFileReadOnlyRetry",
                    "ExistingFileReadOnlyKeepExisting",
                    "AbortRetryIgnoreCancel",
                ];
                if self.cx.ignore_file(&attempt.dest, &text, labels)? {
                    self.cx.log(
                        "User opted not to strip the existing file's read-only attribute. Skipping.",
                    );
                    return Ok(false);
                }
            }
            attempt.operation = Some("ErrorChangingAttr");
            self.cx.strip_read_only(&attempt.dest, found);
            if overwrites {
                break;
            }
        }
        Ok(true)
    }

    /// Does something to the file in the way, and tries again while it is in use. Returns true when Windows does it at
    /// the next start instead.
    fn change_in_use(
        &mut self,
        file: &File,
        attempt: &mut Attempt,
        function: &str,
        change: impl Fn(&Attempt) -> setup_win::Result<()>,
    ) -> Result<bool> {
        const RETRIES: u32 = 4;
        let mut retries = RETRIES;
        while let Err(code) = change(attempt) {
            let in_use =
                matches!(code, Code(5 | 32)) || function == "MoveFile" && code == Code(183);
            let on_restart = file.options.contains(FileOptions::RESTART_REPLACE)
                && self.cx.system.is_admin
                && (retries == 0 || self.cx.needs_restart);
            if in_use && on_restart {
                self.cx.log(format!(
                    "{function}: The existing file appears to be in use ({}). Will replace on restart.",
                    code.0
                ));
                attempt.operation = Some("ErrorRestartReplace");
                self.cx.needs_restart = true;
                self.cx
                    .replace_on_restart(&attempt.temp, Some(&attempt.dest))?;
                return Ok(true);
            }
            if !in_use || retries == 0 {
                return Err(self.cx.windows_error(function, code));
            }
            self.cx.log(format!(
                "{function}: The existing file appears to be in use ({}). Retrying.",
                code.0
            ));
            retries -= 1;
            setup_win::messages::sleep(1000);
            self.cx.process_events()?;
        }
        Ok(false)
    }

    /// Writes a new file next to the place where it is going to be.
    fn write_temp(
        &mut self,
        file: &File,
        source: Source<'_>,
        time: Option<u64>,
        size: i64,
        attempt: &mut Attempt,
    ) -> Result<()> {
        attempt.operation = Some("ErrorCreatingTemp");
        let directory = path::dir_with_slash(&attempt.dest);
        attempt.temp = setup_win::temp::unique_name(directory, ".tmp")
            .map_err(|code| self.cx.windows_error("CreateFile", code))?;
        self.make_dir(path::dir(&attempt.temp), dir_options(file))?;
        let mut to = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&attempt.temp)
            .map_err(|error| self.cx.io_error("CreateFile", &error))?;
        attempt.deletes_temp = true;
        attempt.counted = true;
        attempt.operation = Some("ErrorCopying");
        let done = self.cx.done;
        let setup = self.cx.setup.clone();
        let result = match source {
            Source::Packed(index) => {
                let location = &setup.locations[index];
                let installed = self.installed[index]
                    .clone()
                    .filter(|path| files::file_exists(path));
                match installed {
                    Some(path) => {
                        let size = location.original_size as i64;
                        self.cx.copy_file(&path, &mut to, None, size)
                    }
                    None => {
                        attempt.extracted = Some(index);
                        let verify = !file.options.contains(FileOptions::DONT_VERIFY_CHECKSUM);
                        self.cx
                            .extract(location, &mut to, verify, &mut |cx, written| {
                                cx.add_done(written as i64)?;
                                cx.process_events()
                            })
                    }
                }
            }
            Source::External(path) => {
                self.cx
                    .copy_file(path, &mut to, Some(&file.verification), size)
            }
            Source::Download(url) => {
                attempt.operation = Some("ErrorDownloading");
                self.cx
                    .download_entry(file, url, &mut to, &attempt.temp, size)
            }
            Source::Archive(search, found) => {
                attempt.operation = Some("ErrorExtracting");
                let maximum = done + size;
                self.cx
                    .extract_found(search, found.index, &to, &mut |cx, added| {
                        cx.add_expected(added, maximum)
                    })
                    .and_then(|()| self.cx.set_done(maximum))
            }
        };
        if let Err(error) = result {
            attempt.counted = false;
            self.cx.set_done(done)?;
            return Err(error);
        }
        if file.kind == FileKind::Uninstaller {
            self.finish_uninstaller(&mut to)
                .map_err(|error| self.cx.io_error("WriteFile", &error))?;
        }
        if let Some(time) = time {
            files::set_written(&to, time);
        }
        Ok(())
    }

    /// Makes an uninstaller of a copy of the installer.
    fn finish_uninstaller(&mut self, program: &mut fs::File) -> std::io::Result<()> {
        program.seek(SeekFrom::Start(program::MODE_OFFSET as u64))?;
        program.write_all(&program::Mode::Uninstaller.to_bytes())?;
        if self.has_message_file() {
            return Ok(());
        }
        let messages = uninstall_messages::encode(&self.cx.setup, self.cx.language)?;
        let unique = Sha256::digest(utf16_bytes(&self.log.app_id));
        uninstall_messages::append(program, &unique, &messages)
    }

    /// Whether the texts of the uninstaller are in a file of their own.
    pub(super) fn has_message_file(&self) -> bool {
        self.cx.parameters.detached_msg
            || self
                .cx
                .setup
                .header
                .options
                .contains(HeaderOptions::SIGNED_UNINSTALLER)
    }

    /// Registers a font.
    fn install_font(&mut self, name: &str, file: &str, per_user: bool, now: bool) -> Result<()> {
        let file = path::to_normal(file);
        if per_user && !self.cx.system.version.is_at_least(10, 0, 17134) {
            if !self.warned_about_fonts {
                self.cx.log(
                    "Failed to set value in Fonts registry key: per-user fonts are not supported by this version of Windows.",
                );
                self.warned_about_fonts = true;
            }
        } else {
            let root = match per_user {
                true => Root::CURRENT_USER,
                false => Root::LOCAL_MACHINE,
            };
            match Key::open(View::Default, root, crate::files::FONTS, Access::Write) {
                Ok(key) => {
                    if key.set_string(name, Type::STRING, &file).is_err() {
                        self.cx.log("Failed to set value in Fonts registry key.");
                    }
                }
                Err(_) => self.cx.log("Failed to open Fonts registry key."),
            }
        }
        while now && !shell::add_font(&file) {
            let text = self
                .cx
                .messages
                .format("ErrorFunctionFailedNoCode", &["AddFontResource"]);
            if self.cx.ignore_or_retry_error(&add_period(&text))? {
                break;
            }
        }
        Ok(())
    }

    fn uninstall_flags(&self, file: &File, is_64bit: bool) -> FileFlags {
        let mut flags = FileFlags::own_bitness();
        for (option, flag) in [
            (FileOptions::REGISTER_SERVER, FileFlags::REGISTERED_SERVER),
            (
                FileOptions::REGISTER_TYPE_LIB,
                FileFlags::REGISTERED_TYPE_LIB,
            ),
            (FileOptions::UNINS_RESTART_DELETE, FileFlags::RESTART_DELETE),
            (
                FileOptions::UNINS_REMOVE_READ_ONLY,
                FileFlags::REMOVE_READ_ONLY,
            ),
            (FileOptions::GAC_INSTALL, FileFlags::GAC_INSTALLED),
        ] {
            flags.set(flag, file.options.contains(option));
        }
        if is_64bit != IS_64BIT && flags.contains(FileFlags::REGISTERED_SERVER) {
            flags |= FileFlags::REGISTERED_WITH_OPPOSITE_BITNESS;
        }
        flags
    }

    /// Tries to install a file once.
    #[allow(clippy::too_many_arguments, reason = "all of them are the entry's")]
    fn try_file(
        &mut self,
        file: &File,
        is_64bit: bool,
        source: Source<'_>,
        dest: Option<&str>,
        size: i64,
        existed: &mut Option<bool>,
        attempt: &mut Attempt,
    ) -> Result<()> {
        let options = file.options;
        let is_uninstaller = file.kind == FileKind::Uninstaller;
        let mut flags = self.uninstall_flags(file, is_64bit);
        let mut font_file = String::new();
        attempt.dest = match dest {
            _ if is_uninstaller => self.cx.uninstall_exe.clone(),
            Some(dest) => dest.to_owned(),
            None => {
                let dest = self.cx.expand(&file.dest_name)?;
                self.cx.redirect(is_64bit, &dest)?
            }
        };
        let status = match source {
            Source::Download(_) => "StatusDownloadFiles",
            _ => "StatusExtractFiles",
        };
        let status = self.cx.messages.get(status).to_owned();
        let mut forms = self.cx.ui.change();
        forms.set_status(&status);
        forms.set_filename(&path::to_normal(&attempt.dest));
        drop(forms);
        self.cx.log(format!("Dest filename: {}", attempt.dest));
        if is_64bit != self.cx.is_64bit_install_mode {
            self.cx
                .log(format!("Non-default bitness: {}", bits(is_64bit)));
        }
        let native = path::to_normal(&attempt.dest);
        let mut is_protected = system::is_protected_file(&native);
        if is_protected {
            self.cx
                .log("Dest file is protected by Windows File Protection.");
            is_protected = !is_uninstaller;
        }
        let exists = files::file_exists(&attempt.dest);
        let existed = *existed.get_or_insert(exists);
        flags.set(FileFlags::EXISTED_BEFORE_INSTALL, existed);
        let time = match source {
            Source::Packed(index) => {
                let location = &self.cx.setup.locations[index];
                match location.time_stamp {
                    0 => None,
                    time if location.flags.contains(LocationFlags::TIME_STAMP_IN_UTC) => Some(time),
                    time => Some(system::local_to_utc(time)),
                }
            }
            Source::External(path) => {
                let time = files::written(path);
                if time.is_none() {
                    self.cx.log("Time stamp of our file: (failed to read)");
                }
                time
            }
            Source::Download(_) => None,
            Source::Archive(_, found) => found.item.written,
        };
        if let Some(time) = time {
            self.cx
                .log(format!("Time stamp of our file: {}", time_text(time)));
        }
        let installs = if exists {
            self.replaces(file, source, time, is_protected, attempt)?
        } else if options.contains(FileOptions::ONLY_IF_DEST_FILE_EXISTS) && !existed {
            self.cx
                .log("Skipping due to \"onlyifdestfileexists\" flag.");
            false
        } else {
            true
        };
        if installs {
            self.cx.log("Installing the file.");
            self.write_temp(file, source, time, size, attempt)?;
            self.put_in_place(file, exists, existed, attempt)?;
            if !file.install_font_name.is_empty() {
                attempt.operation = None;
                font_file = self.short_font_file(&attempt.dest);
                let name = &file.install_font_name;
                self.cx
                    .log(format!("Registering file as a font (\"{name}\")"));
                let per_user = !self.cx.is_admin_install_mode;
                let now = attempt.temp.is_empty();
                self.install_font(name, &font_file, per_user, now)?;
                flags |= FileFlags::IS_FONT;
                flags.set(FileFlags::PER_USER_FONT, per_user);
            }
            attempt.operation = None;
            if is_uninstaller {
                self.uninstaller = match self.new_uninstaller {
                    None => UninstallerFile::New,
                    Some(_) => UninstallerFile::Replaced,
                };
            } else if !options
                .intersects(FileOptions::UNINS_NEVER_UNINSTALL | FileOptions::SHARED_FILE)
            {
                self.record_file(file, flags, &font_file, attempt);
            }
        }
        attempt.operation = None;
        self.finish_file(file, is_64bit, existed, flags, &font_file, attempt)
    }

    fn record_file(&mut self, file: &File, flags: FileFlags, font_file: &str, attempt: &Attempt) {
        let texts = [
            &attempt.dest,
            &attempt.temp,
            &file.install_font_name,
            font_file,
            &file.strong_assembly_name,
        ];
        self.log.add(Kind::DeleteFile, flags.bits(), &texts);
    }

    /// Gives a new file its name, or leaves that to the next start of Windows.
    fn put_in_place(
        &mut self,
        file: &File,
        exists: bool,
        existed: bool,
        attempt: &mut Attempt,
    ) -> Result<()> {
        let is_uninstaller = file.kind == FileKind::Uninstaller;
        if !file.install_font_name.is_empty() && existed {
            // Windows then notices the new file, and is less likely to keep the old one open.
            let font = self.short_font_file(&attempt.dest);
            shell::remove_font(&path::to_normal(&font));
        }
        let mut on_restart = false;
        if exists && !is_uninstaller {
            attempt.operation = Some("ErrorReplacingExistingFile");
            on_restart = self.change_in_use(file, attempt, "DeleteFile", |attempt| {
                match files::delete(&attempt.dest) {
                    Err(Code(2)) => Ok(()),
                    result => result,
                }
            })?;
        }
        let waits = is_uninstaller && existed;
        if !on_restart && !waits {
            attempt.operation = Some("ErrorRenamingTemp");
            on_restart = self.change_in_use(file, attempt, "MoveFile", |attempt| {
                files::rename(&attempt.temp, &attempt.dest)
            })?;
        }
        attempt.deletes_temp = false;
        attempt.operation = None;
        let place = if on_restart || waits {
            if is_uninstaller {
                self.new_uninstaller = Some(attempt.temp.clone());
            }
            self.cx.log("Leaving temporary file in place for now.");
            attempt.temp.clone()
        } else {
            attempt.temp.clear();
            self.cx.log("Successfully installed the file.");
            if file.options.contains(FileOptions::DELETE_AFTER_INSTALL) {
                self.cx.delete_files.push(attempt.dest.clone());
            }
            attempt.dest.clone()
        };
        if is_uninstaller {
            // The texts were added to it, so it is no copy of anything.
        } else {
            self.set_installed(attempt.extracted, &place);
        }
        files::add_attributes(&place, file.attribs);
        Ok(())
    }

    /// The name of a font file, without its path when Windows does not need it.
    fn short_font_file(&mut self, file: &str) -> String {
        let fonts = self.cx.shell_folder("commonfonts").unwrap_or_default();
        let normal = path::to_normal(file);
        if !fonts.is_empty() && path::same(path::dir(&normal), &fonts) {
            return path::name(file).to_owned();
        }
        file.to_owned()
    }

    /// Does what an entry asks for even when the file was not replaced.
    fn finish_file(
        &mut self,
        file: &File,
        is_64bit: bool,
        existed: bool,
        mut flags: FileFlags,
        font_file: &str,
        attempt: &Attempt,
    ) -> Result<()> {
        let options = file.options;
        let is_type_library = options.contains(FileOptions::REGISTER_TYPE_LIB);
        if (is_type_library || options.contains(FileOptions::REGISTER_SERVER))
            && files::file_exists(&attempt.dest)
        {
            let kind = if is_type_library {
                "a type library"
            } else {
                "a DLL/OCX"
            };
            self.cx
                .log(format!("Will register the file ({kind}) later."));
            self.registrations.push(Registration {
                path: attempt.dest.clone(),
                is_64bit,
                is_type_library,
                no_error: options.contains(FileOptions::NO_REG_ERROR),
            });
        }
        if options.contains(FileOptions::SHARED_FILE) {
            self.cx
                .increment_shared_count(is_64bit, &attempt.dest, existed)?;
            if options.contains(FileOptions::UNINS_NEVER_UNINSTALL) {
                let path = self.cx.registered_path(is_64bit, &attempt.dest)?;
                let extra = if is_64bit { SHARED_COUNT_64BIT } else { 0 };
                self.log.add(Kind::DecrementSharedCount, extra, &[&path]);
            } else {
                flags |= FileFlags::SHARED_FILE;
                flags.set(FileFlags::SHARED_FILE_IN_64BIT_KEY, is_64bit);
                flags.set(
                    FileFlags::NO_SHARED_FILE_PROMPT,
                    options.contains(FileOptions::UNINS_NO_SHARED_FILE_PROMPT),
                );
                self.record_file(file, flags, font_file, attempt);
            }
        }
        let place = match attempt.temp.as_str() {
            "" => &attempt.dest,
            temp => temp,
        };
        if let Some(index) = file.permissions {
            self.grant_on_file(place, index);
        }
        let compress = options.contains(FileOptions::SET_NTFS_COMPRESSION);
        if (compress || options.contains(FileOptions::UNSET_NTFS_COMPRESSION))
            && files::file_exists(place)
        {
            self.cx.set_compression(place, false, compress);
        }
        if options.contains(FileOptions::GAC_INSTALL) {
            self.cx.log("Installing into GAC");
            self.cx.install_assembly(&path::to_normal(place))?;
        }
        Ok(())
    }

    fn grant_on_file(&mut self, path: &str, permissions: u32) {
        self.cx.log(format!("Setting permissions on file: {path}"));
        let setup = self.cx.setup.clone();
        match files::attributes(path) {
            Err(code) => self.cx.log_error(
                "Cannot set permissions; failed to read file attributes.",
                code,
            ),
            Ok(found) if found.is_directory() => self
                .cx
                .log("Cannot set permissions; a directory exists at that path."),
            Ok(_) => {
                let permissions = &setup.permissions[permissions as usize];
                if let Err(code) = security::grant_on_file(path, permissions) {
                    self.cx
                        .log(format!("Failed to set permissions on file ({}).", code.0));
                }
            }
        }
    }

    /// Installs a file, and asks what to do when that fails.
    fn install_file(
        &mut self,
        file: &File,
        is_64bit: bool,
        source: Source<'_>,
        dest: Option<&str>,
        size: i64,
    ) -> Result<()> {
        self.cx.log("-- File entry --");
        let mut existed = None;
        let done = self.cx.done;
        let counted = loop {
            let mut attempt = Attempt::default();
            let result = self.try_file(
                file,
                is_64bit,
                source,
                dest,
                size,
                &mut existed,
                &mut attempt,
            );
            if attempt.deletes_temp {
                let _ = files::delete(&attempt.temp);
            }
            let text = match result {
                Ok(()) => break attempt.counted,
                Err(Error::Abort) => return Err(Error::Abort),
                Err(error) => error.sentence(),
            };
            if file.kind == FileKind::Uninstaller
                && let Some(file) = self.new_uninstaller.take()
            {
                let _ = files::delete(&file);
                self.uninstaller = UninstallerFile::None;
            }
            let operation = attempt
                .operation
                .map(|name| format!("{}\r\n", self.cx.messages.get(name)))
                .unwrap_or_default();
            let text = format!("{operation}{text}");
            if self
                .cx
                .ignore_file(&attempt.dest, &text, RETRY_SKIP_CANCEL)?
            {
                break attempt.counted;
            }
            self.cx.set_done(done)?;
        };
        if !counted {
            let size = match source {
                Source::Packed(index) => self.cx.setup.locations[index].original_size as i64,
                Source::External(_) | Source::Download(_) | Source::Archive(..) => size,
            };
            self.cx.add_done(size)?;
        }
        self.cx.process_events()?;
        self.cx.ui.change().set_filename("");
        Ok(())
    }

    /// Installs the files that a pattern matches. Returns whether there are any.
    fn install_matches(
        &mut self,
        search: &Search<'_>,
        subdir: &str,
        left: &mut i64,
    ) -> Result<bool> {
        let file = search.file;
        let mut found_any = false;
        for found in files::find(&format!("{}{subdir}{}", search.base, search.pattern)) {
            if found.attributes.is_directory() || search.is_wildcard && found.attributes.is_hidden()
            {
                continue;
            }
            let name = match search.is_wildcard {
                true => &found.name,
                false => search.pattern,
            };
            if iss::text::is_excluded(&format!("{subdir}{name}"), &search.excludes) {
                continue;
            }
            found_any = true;
            let dest = self.external_dest(file, subdir, name)?;
            let dest = self.cx.redirect(search.is_64bit, &dest)?;
            // More than expected must not overflow the progress bar.
            let size = (found.size as i64).min(*left);
            let source = format!("{}{subdir}{name}", search.base);
            self.install_file(
                file,
                search.is_64bit,
                Source::External(&source),
                Some(&dest),
                size,
            )?;
            *left -= size;
        }
        if file
            .options
            .contains(FileOptions::RECURSE_SUB_DIRS_EXTERNAL)
        {
            for found in files::find(&format!("{}{subdir}*", search.base)) {
                if found.attributes.is_directory()
                    && !found.attributes.is_hidden()
                    && !matches!(found.name.as_str(), "." | "..")
                {
                    let below = format!("{subdir}{}\\", found.name);
                    found_any |= self.install_matches(search, &below, left)?;
                }
            }
        }
        if !subdir.is_empty()
            && !found_any
            && file.options.contains(FileOptions::CREATE_ALL_SUB_DIRS)
        {
            let dest = self.external_dest(file, subdir, "")?;
            let dest = self.cx.redirect(search.is_64bit, &dest)?;
            self.make_dir(&dest, dir_options(file))?;
            found_any = true;
        }
        self.cx.process_events()?;
        Ok(found_any)
    }

    /// Opens an archive to install its files, after checking that it is the right one. The file stays open, so that nobody
    /// changes it.
    fn open_archive(
        &mut self,
        file: &File,
        archive: &str,
        dest: &str,
        verified: &mut Option<fs::File>,
    ) -> Result<(archive::Search, Option<archive::Found>)> {
        let verification = &file.verification;
        if verification.kind != VerificationKind::None {
            let opened = match verified {
                Some(opened) => opened,
                None => verified
                    .insert(open(archive).map_err(|error| self.cx.io_error("CreateFile", &error))?),
            };
            let expected = match verification.kind {
                VerificationKind::IsSig => {
                    self.cx
                        .verify_signature(opened, archive, true, &verification.allowed_keys)?
                }
                _ => verification.hash,
            };
            let found = digest(opened).map_err(|error| self.cx.io_error("ReadFile", &error))?;
            if found != expected {
                return Err(self.cx.hash_error());
            }
            self.cx.log("Verification successful.");
        }
        let password = self.cx.expand(&file.extract_archive_password)?;
        let recurses = file
            .options
            .contains(FileOptions::RECURSE_SUB_DIRS_EXTERNAL);
        let mut search = self
            .cx
            .search_archive(archive, dest, &password, recurses, true)?;
        let first = search.next_found()?;
        Ok((search, first))
    }

    /// Installs the files of an archive. Returns false when the archive does not exist.
    fn install_archive(
        &mut self,
        file: &File,
        is_64bit: bool,
        source: &str,
        left: &mut i64,
    ) -> Result<bool> {
        if !files::file_exists(source) {
            return Ok(false);
        }
        if file.options.contains(FileOptions::CUSTOM_DEST_NAME) {
            return Err(self.cx.internal_error("Unexpected custom DestName"));
        }
        let dest = self.cx.expand(&file.dest_name)?;
        let dest = self.cx.redirect(is_64bit, &dest)?;
        self.cx.log("-- Archive entry --");
        let mut verified = None;
        let (mut search, mut next) = loop {
            let text = match self.open_archive(file, source, &dest, &mut verified) {
                Ok((search, Some(found))) => break (search, found),
                Ok((_, None)) => {
                    self.cx.log("Found no files to extract.");
                    return Ok(true);
                }
                Err(Error::Abort) => return Err(Error::Abort),
                Err(error) => error.sentence(),
            };
            let text = format!(
                "{}\r\n\r\n{}\r\n{text}",
                path::to_normal(source),
                self.cx.messages.get("ErrorExtracting")
            );
            if self.cx.ignore_or_retry(&text, RETRY_SKIP_CANCEL)? {
                self.cx.log("Found no files to extract.");
                return Ok(true);
            }
        };
        let excludes = excludes(file);
        loop {
            let place = format!("{dest}{}", next.name);
            if next.item.is_dir {
                if file.options.contains(FileOptions::CREATE_ALL_SUB_DIRS) {
                    self.make_dir(&place, dir_options(file))?;
                }
            } else if !iss::text::is_excluded(&next.name, &excludes) {
                // More than expected must not overflow the progress bar.
                let size = (next.item.size.unwrap_or_default() as i64).min(*left);
                let source = Source::Archive(&search, &next);
                self.install_file(file, is_64bit, source, Some(&place), size)?;
                *left -= size;
            }
            match search.next_found()? {
                Some(found) => next = found,
                None => break,
            }
        }
        self.cx.log("Successfully extracted the archive.");
        Ok(true)
    }

    /// Where a file of an entry goes. The entry only has a name when `DestName` was set.
    fn external_dest(&mut self, file: &File, subdir: &str, name: &str) -> Result<String> {
        let dest = self.cx.expand(&file.dest_name)?;
        if !file.options.contains(FileOptions::CUSTOM_DEST_NAME) {
            return Ok(format!("{dest}{subdir}{name}"));
        }
        let own = if name.is_empty() {
            ""
        } else {
            path::name(&dest)
        };
        Ok(format!("{}{subdir}{own}", path::dir_with_slash(&dest)))
    }

    /// Installs a file that is downloaded.
    fn install_download(&mut self, file: &File, is_64bit: bool) -> Result<()> {
        let options = file.options;
        let unexpected = if options.contains(FileOptions::SKIP_IF_SOURCE_DOESNT_EXIST) {
            "Unexpected SkipIfSourceDoesntExist flag"
        } else if !options.contains(FileOptions::CUSTOM_DEST_NAME) {
            "Expected CustomDestName flag"
        } else {
            ""
        };
        if !unexpected.is_empty() {
            return Err(self.cx.internal_error(unexpected));
        }
        let url = self.cx.external_source(file)?;
        let done = self.cx.done;
        let dest = self.cx.expand(&file.dest_name)?;
        let dest = self.cx.redirect(is_64bit, &dest)?;
        let source = Source::Download(&url);
        self.install_file(file, is_64bit, source, Some(&dest), file.external_size)?;
        self.cx.set_done(done + file.external_size)
    }

    /// Installs the files of an entry that the installer does not have.
    fn install_external(&mut self, file: &File, is_64bit: bool) -> Result<()> {
        let options = file.options;
        let is_archive = options.contains(FileOptions::EXTRACT_ARCHIVE);
        if options.contains(FileOptions::DOWNLOAD) {
            if is_archive {
                // It was downloaded before the installation.
                return Err(self.unexpected("Download"));
            }
            return self.install_download(file, is_64bit);
        }
        let source = match file.kind {
            FileKind::Uninstaller => self.cx.self_exe.clone(),
            FileKind::User => self.cx.external_source(file)?,
        };
        let source = match source.as_str() {
            "" => source,
            _ if file.kind == FileKind::Uninstaller => source,
            source => self.cx.redirect(is_64bit, source)?,
        };
        let search = Search {
            file,
            is_64bit,
            base: path::dir_with_slash(&source),
            pattern: path::name(&source),
            is_wildcard: path::name(&source).contains(['*', '?']),
            excludes: excludes(file),
        };
        let done = self.cx.done;
        loop {
            self.cx.set_done(done)?;
            let mut left = file.external_size;
            let found_any = match is_archive {
                _ if source.is_empty() => false,
                true => self.install_archive(file, is_64bit, &source, &mut left)?,
                false => self.install_matches(&search, "", &mut left)?,
            };
            if found_any || options.contains(FileOptions::SKIP_IF_SOURCE_DOESNT_EXIST) {
                break;
            }
            let messages = &self.cx.messages;
            let missing = messages.format("SourceDoesntExist", &[&path::to_normal(&source)]);
            let text = format!(
                "{}\r\n{}",
                messages.get("ErrorReadingSource"),
                add_period(&missing)
            );
            if self.cx.ignore_or_retry(&text, RETRY_SKIP_CANCEL)? {
                break;
            }
        }
        self.cx.set_done(done + file.external_size)
    }

    /// Installs the files of `[Files]`.
    pub(super) fn install_files(&mut self) -> Result<()> {
        let setup = self.cx.setup.clone();
        for file in &setup.files {
            if file.kind == FileKind::Uninstaller && !self.is_uninstallable
                || !self.cx.should_process_file(file)?
            {
                continue;
            }
            self.cx.before_file(file);
            let is_64bit = self.cx.is_64bit(file.bitness)?;
            match file.location {
                Some(index) => {
                    let source = Source::Packed(index as usize);
                    self.install_file(file, is_64bit, source, None, 0)?;
                }
                None => self.install_external(file, is_64bit)?,
            }
            self.cx.after_file(file);
        }
        Ok(())
    }
}

/// The files that an external entry stands for.
struct Search<'a> {
    file: &'a File,
    is_64bit: bool,
    /// The directory, with a backslash at its end.
    base: &'a str,
    pattern: &'a str,
    is_wildcard: bool,
    excludes: Vec<String>,
}

/// The patterns of `Excludes`.
pub(crate) fn excludes(file: &File) -> Vec<String> {
    file.excludes
        .split(',')
        .filter(|exclude| !exclude.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn dir_options(file: &File) -> MakeDir {
    MakeDir {
        stays: file.options.contains(FileOptions::UNINS_NEVER_UNINSTALL),
        temporary: file.options.contains(FileOptions::DELETE_AFTER_INSTALL),
        ..MakeDir::default()
    }
}

impl Cx<'_> {
    /// The source of an entry with `external`, which is only empty when it may be missing.
    pub(crate) fn external_source(&mut self, file: &File) -> Result<String> {
        let source = self.expand(&file.source)?;
        if source.is_empty()
            && !file
                .options
                .contains(FileOptions::SKIP_IF_SOURCE_DOESNT_EXIST)
        {
            return Err(self.internal_error(format!(
                "The \"Source\" parameter value \"{}\" expanded to an empty string",
                file.source
            )));
        }
        Ok(source)
    }
}
