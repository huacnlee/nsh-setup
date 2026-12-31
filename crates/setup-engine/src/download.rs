// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Downloads.

use std::{
    fs,
    io::Write,
    os::windows::fs::OpenOptionsExt,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

use setup_format::{
    issig,
    model::{Verification, VerificationKind},
};
use setup_win::{
    Code, files,
    http::{self, Failure, Request, Response},
};

use crate::{
    Error, Result,
    app::{App, Cx},
    install::file::digest,
    path,
    url::Url,
};

const AGENT: &str = concat!("NSH-Setup/", env!("CARGO_PKG_VERSION"));
const MAXIMUM_REDIRECTS: usize = 5;

/// A user of a web server.
#[derive(Clone, Default)]
pub struct Login {
    /// The name.
    pub user: String,
    /// The password.
    pub password: String,
}

/// How much is there.
#[derive(Clone, Copy, Debug)]
pub struct Received {
    /// The bytes that are there.
    pub progress: i64,
    /// The size, or -1 when the server did not tell it.
    pub maximum: i64,
}

/// Hears of the progress, which is `None` while nothing was received yet. It returns false to stop.
pub type OnProgress<'a> = dyn FnMut(&mut Cx<'_>, &str, Option<Received>) -> Result<bool> + 'a;

/// Whose texts the errors have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Texts {
    /// Those of the messages, for the functions of a script.
    Messages,
    /// Short ones, for `[Files]`, which has a title of its own.
    Plain,
}

/// What a worker did.
struct Done {
    response: Response,
    size: u64,
}

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let bits = (0..3).fold(0_usize, |bits, index| {
            bits << 8 | usize::from(chunk.get(index).copied().unwrap_or_default())
        });
        for index in 0..4 {
            out.push(match index <= chunk.len() {
                true => char::from(DIGITS[bits >> (18 - 6 * index) & 63]),
                false => '=',
            });
        }
    }
    out
}

/// The address of the signature of a file.
pub fn signature_url(url: &str, signature: &str) -> Result<String> {
    if !signature.is_empty() {
        return Ok(signature.to_owned());
    }
    let mut url = parse(url)?;
    url.path.push_str(".issig");
    Ok(url.to_string())
}

fn parse(url: &str) -> Result<Url> {
    Url::parse(url).ok_or_else(|| format!("Invalid URL: \"{url}\"").into())
}

/// An address without the password, for logs.
pub fn mask_password(url: &str) -> Result<String> {
    let parsed = parse(url)?;
    Ok(match parsed.password.as_str() {
        "" => url.to_owned(),
        _ => Url {
            password: "***".to_owned(),
            ..parsed
        }
        .to_string(),
    })
}

/// An address without a user, and the header for the user.
struct Target {
    url: Url,
    authorization: String,
}

/// Asks a server, and goes where it leads.
fn request(
    target: &Target,
    only_headers: bool,
    receive: &mut dyn FnMut(&Response, &[u8]) -> bool,
) -> Result<Response> {
    let mut url = target.url.clone();
    for _ in 0..=MAXIMUM_REDIRECTS {
        if !matches!(url.scheme.as_str(), "http" | "https") {
            return Err(format!("Unsupported protocol: \"{}\"", url.scheme).into());
        }
        // Another server must not get the password.
        let headers = match url.has_same_origin(&target.url) {
            true => target.authorization.as_str(),
            false => "",
        };
        let is_redirect = |response: &Response| {
            matches!(response.status, 301 | 302 | 303 | 307 | 308) && !response.location.is_empty()
        };
        let response = http::send(
            &Request {
                is_secure: url.is_secure(),
                host: &url.host,
                port: url.port(),
                target: &url.target(),
                only_headers,
                agent: AGENT,
                headers,
            },
            &mut |response, data| !is_redirect(response) && receive(response, data),
        )
        .map_err(|failure: Failure| Error::from(failure.to_string()))?;
        if !is_redirect(&response) {
            return Ok(response);
        }
        url = url
            .join(&response.location)
            .ok_or_else(|| format!("Invalid URL: \"{}\"", response.location))?;
    }
    Err(format!("Maximum number of redirections ({MAXIMUM_REDIRECTS}) exceeded").into())
}

/// Does the work of the other thread.
fn receive_into(
    target: &Target,
    mut to: &fs::File,
    received: &Mutex<Option<Received>>,
    aborts: &AtomicBool,
) -> Result<Done> {
    let mut size = 0;
    let mut failure = None;
    let response = request(target, false, &mut |response, data| {
        if let Err(error) = to.write_all(data) {
            failure = Some(error);
            return false;
        }
        size += data.len() as u64;
        if (200..300).contains(&response.status) {
            *received.lock().unwrap_or_else(PoisonError::into_inner) = Some(Received {
                progress: size as i64,
                maximum: match response.length {
                    None | Some(0) => -1,
                    Some(length) => length as i64,
                },
            });
        }
        !aborts.load(Ordering::Relaxed)
    })?;
    match failure {
        Some(error) => Err(error
            .raw_os_error()
            .map_or_else(|| error.to_string(), |code| Code(code as u32).describe())
            .into()),
        None => Ok(Done { response, size }),
    }
}

impl App {
    fn target(&mut self, url: &str, login: &Login) -> Result<Target> {
        let mut url = parse(url)?;
        let own = |custom: &str, own: String| match custom {
            "" => own,
            custom => custom.to_owned(),
        };
        let user = own(&login.user, std::mem::take(&mut url.user));
        let password = own(&login.password, std::mem::take(&mut url.password));
        let has_login = !user.is_empty() || !password.is_empty();
        self.log(match has_login {
            true => format!("Download is using basic authentication: {user}, ***"),
            false => "Download is not using basic authentication".to_owned(),
        });
        let authorization = match has_login {
            true => format!(
                "Authorization: Basic {}\r\n",
                base64(format!("{user}:{password}").as_bytes())
            ),
            false => String::new(),
        };
        Ok(Target { url, authorization })
    }

    /// Asks for the size and the date of a file.
    pub fn download_headers(&mut self, url: &str) -> Result<Response> {
        let login = self.download_login.clone();
        let target = self.target(url, &login)?;
        let response = request(&target, true, &mut |_, _| false)?;
        if !(200..300).contains(&response.status) {
            let status = response.status.to_string();
            return Err(self
                .messages
                .error("ErrorDownloadSizeFailed", &[&status, &response.status_text]));
        }
        Ok(response)
    }

    /// The digest that a file must have. The signature is next to `path`.
    fn expected_digest(
        &mut self,
        file: &fs::File,
        path: &str,
        verification: &Verification,
    ) -> Result<Option<[u8; 32]>> {
        Ok(match verification.kind {
            VerificationKind::None => None,
            VerificationKind::Hash => Some(verification.hash),
            VerificationKind::IsSig => {
                Some(self.verify_signature(file, path, false, &verification.allowed_keys)?)
            }
        })
    }

    /// Checks a downloaded file. `signed` is the path next to which its signature is.
    fn verify_download(
        &mut self,
        file: &mut fs::File,
        signed: &str,
        verification: &Verification,
        received: Option<Received>,
        size: i64,
    ) -> Result<()> {
        if let Some(expected) = self.expected_digest(file, signed, verification)? {
            let found = digest(file).map_err(|error| self.io_error("ReadFile", &error))?;
            if found != expected {
                return Err(self.hash_error());
            }
            self.log("Verification successful.");
        } else if let Some(Received { progress, maximum }) = received
            && maximum > 0
        {
            let numbers = |one: i64, other: i64| [one.to_string(), other.to_string()];
            let (message, [one, other]) = if progress != maximum {
                ("ErrorProgress", numbers(progress, maximum))
            } else if maximum != size {
                ("ErrorFileSize", numbers(maximum, size))
            } else {
                return Ok(());
            };
            return Err(self.messages.error(message, &[&one, &other]));
        }
        Ok(())
    }

    /// Whether a file is the one that would be downloaded.
    fn is_downloaded(&self, path: &str, verification: &Verification) -> Result<bool> {
        let open =
            |path: &str| fs::File::open(path).map_err(|error| self.io_error("CreateFile", &error));
        let read =
            |file: &mut fs::File| digest(file).map_err(|error| self.io_error("ReadFile", &error));
        match verification.kind {
            VerificationKind::None => Ok(false),
            VerificationKind::Hash => Ok(read(&mut open(path)?)? == verification.hash),
            VerificationKind::IsSig => {
                let keys = self.public_keys(&verification.allowed_keys)?;
                let Ok(data) = fs::read(format!("{path}.issig")) else {
                    return Ok(false);
                };
                let Ok(signed) = issig::verify(issig::decode(&data), &keys) else {
                    return Ok(false);
                };
                let mut file = open(path)?;
                let has_size = file
                    .metadata()
                    .is_ok_and(|metadata| metadata.len() == signed.size);
                Ok(has_size && read(&mut file)? == signed.hash)
            }
        }
    }
}

impl Cx<'_> {
    /// Tells how much is there. Returns false to stop.
    fn report(
        &mut self,
        url: &str,
        received: Option<Received>,
        on_progress: &mut OnProgress<'_>,
    ) -> Result<bool> {
        let goes_on = match on_progress(self, url, received) {
            Err(Error::Abort) => false,
            result => result?,
        };
        if self.processes_messages {
            self.ui.process();
        }
        Ok(goes_on)
    }

    /// Downloads into an open file. Returns its size, and what was received.
    fn receive(
        &mut self,
        url: &str,
        login: &Login,
        to: &fs::File,
        texts: Texts,
        on_progress: &mut OnProgress<'_>,
    ) -> Result<(i64, Option<Received>)> {
        let target = self.target(url, login)?;
        let clean = target.url.to_string();
        let received = Mutex::new(None);
        let aborts = AtomicBool::new(false);
        let now = || *received.lock().unwrap_or_else(PoisonError::into_inner);
        let done = std::thread::scope(|scope| {
            let (sender, receiver) = mpsc::channel();
            let (target, received, aborts) = (&target, &received, &aborts);
            scope.spawn(move || {
                // The other end only goes away after this.
                let _ = sender.send(receive_into(target, to, received, aborts));
            });
            loop {
                match receiver.recv_timeout(Duration::from_millis(50)) {
                    Ok(done) => return done,
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("The download thread failed".into());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
                match self.report(&clean, now(), on_progress) {
                    Ok(true) => {}
                    Ok(false) => aborts.store(true, Ordering::Relaxed),
                    Err(error) => {
                        // The thread ends before the scope does.
                        aborts.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                }
            }
        });
        let received = now();
        if !self.report(&clean, received, on_progress)? {
            aborts.store(true, Ordering::Relaxed);
        }
        let done = done?;
        if aborts.load(Ordering::Relaxed) {
            return Err(match texts {
                Texts::Messages => self.messages.error("ErrorDownloadAborted", &[]),
                Texts::Plain => Error::Abort,
            });
        }
        let Response {
            status,
            status_text,
            ..
        } = done.response;
        if !(200..300).contains(&status) {
            return Err(match texts {
                Texts::Messages => self
                    .messages
                    .error("ErrorDownloadFailed", &[&status.to_string(), &status_text]),
                Texts::Plain => format!("{status} {status_text}").into(),
            });
        }
        Ok((done.size as i64, received))
    }

    /// Downloads a file of `[Files]`. `signed` is the path next to which its signature is.
    pub fn download_file(
        &mut self,
        url: &str,
        login: &Login,
        to: &mut fs::File,
        signed: &str,
        verification: &Verification,
        on_progress: &mut OnProgress<'_>,
    ) -> Result<()> {
        if url.is_empty() {
            return Err(self.internal_error("DownloadFile: Invalid Url value"));
        }
        let masked = mask_password(url)?;
        self.log(format!("Downloading file from {masked}"));
        let (size, received) = self.receive(url, login, to, Texts::Plain, on_progress)?;
        self.verify_download(to, signed, verification, received, size)
    }

    /// Downloads a file to the directory for temporary files. Returns its size, or 0 when it is there already.
    pub fn download_temporary_file(
        &mut self,
        url: &str,
        name: &str,
        verification: &Verification,
        on_progress: &mut OnProgress<'_>,
    ) -> Result<i64> {
        for (value, what) in [(url, "Url"), (name, "BaseName")] {
            if value.is_empty() {
                return Err(
                    self.internal_error(format!("DownloadTemporaryFile: Invalid {what} value"))
                );
            }
        }
        let dest = path::add_backslash(&self.temp_dir) + name;
        let masked = mask_password(url)?;
        self.log(format!("Downloading temporary file from {masked}: {dest}"));
        let existed = files::file_exists(&dest);
        if existed {
            if self.is_downloaded(&dest, verification)? {
                self.log("  File already downloaded.");
                return Ok(0);
            }
            if let Ok(attributes) = files::attributes(&dest) {
                // When this fails, so does what follows.
                let _ = files::set_attributes(&dest, attributes.writable());
            }
            setup_win::temp::delete_with_retries(&dest);
        } else {
            // When this fails, so does the file.
            let _ = crate::files::force_directories(path::dir(&dest));
        }
        let temp = setup_win::temp::unique_name(path::dir_with_slash(&dest), ".tmp")
            .map_err(|code| self.windows_error("CreateFile", code))?;
        let mut file = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&temp)
            .map_err(|error| Error::from(crate::code::system_text(&error)))?;
        let login = self.download_login.clone();
        let result = self
            .receive(url, &login, &file, Texts::Messages, on_progress)
            .and_then(|(size, received)| {
                self.verify_download(&mut file, &dest, verification, received, size)?;
                Ok(size)
            });
        drop(file);
        let result = result.and_then(|size| {
            self.rename_download(&temp, &dest, existed)?;
            Ok(size)
        });
        if result.is_err() {
            let _ = files::delete(&temp);
        }
        result
    }

    /// Gives a file its name, and tries again while the file that was there is still in use.
    fn rename_download(&mut self, temp: &str, dest: &str, existed: bool) -> Result<()> {
        let mut retries = if existed { 4 } else { 0 };
        while let Err(code) = files::rename(temp, dest) {
            if retries == 0 || !matches!(code, Code(5 | 32 | 183)) {
                return Err(self.windows_error("MoveFile", code));
            }
            retries -= 1;
            self.log(format!(
                "  The existing file appears to be in use ({}). Retrying.",
                code.0
            ));
            setup_win::messages::sleep(1000);
        }
        Ok(())
    }
}
