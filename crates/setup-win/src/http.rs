// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Requests to web servers.

use std::{ffi::c_void, fmt, ptr::null};

use windows_sys::Win32::System::{
    Diagnostics::Debug::{
        FORMAT_MESSAGE_ARGUMENT_ARRAY, FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_FROM_SYSTEM,
        FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
    },
    LibraryLoader::GetModuleHandleW,
};

use crate::{
    error::Code,
    library::{self, Library},
    path_in_system,
    text::{from_wide, wide_zero},
};

const LIBRARY: &str = "winhttp.dll";

const ACCESS_DEFAULT_PROXY: u64 = 0;
const ACCESS_AUTOMATIC_PROXY: u64 = 4;
const OPTION_SECURE_PROTOCOLS: u64 = 84;
const OPTION_REDIRECT_POLICY: u64 = 88;
const REDIRECT_NEVER: u32 = 0;
const TLS_1_2: u32 = 0x800;
const TLS_1_3: u32 = 0x2000;
const FLAG_SECURE: u64 = 0x80_0000;
/// The target of the request is sent as it is.
const FLAG_ESCAPE_DISABLE: u64 = 0x40;
const QUERY_STATUS_CODE: u64 = 19;
const QUERY_STATUS_TEXT: u64 = 20;
const QUERY_CONTENT_LENGTH: u64 = 5;
const QUERY_LAST_MODIFIED: u64 = 11;
const QUERY_LOCATION: u64 = 33;
const TIMEOUT: u64 = 60_000;

/// What to ask a server for.
#[derive(Clone, Debug)]
pub struct Request<'a> {
    /// Whether the connection is encrypted.
    pub is_secure: bool,
    /// The name of the server.
    pub host: &'a str,
    /// The number of its port.
    pub port: u16,
    /// The path with the query.
    pub target: &'a str,
    /// Whether only the headers are wanted.
    pub only_headers: bool,
    /// The name of this program.
    pub agent: &'a str,
    /// More headers, each with a line end.
    pub headers: &'a str,
}

/// What the server answers, without the content.
#[derive(Clone, Debug, Default)]
pub struct Response {
    /// The status.
    pub status: u32,
    /// What the server says about it.
    pub status_text: String,
    /// The size of the content, when the server tells it.
    pub length: Option<u64>,
    /// When the content changed, as the server writes it.
    pub last_modified: String,
    /// Where the content is instead.
    pub location: String,
}

/// Why a request failed.
#[derive(Clone, Copy, Debug)]
pub struct Failure {
    /// What failed.
    pub stage: Stage,
    /// The error.
    pub code: Code,
}

/// The parts of a request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    /// Getting ready.
    Open,
    /// Connecting to the server, and sending the request.
    Send,
    /// Reading the headers.
    Headers,
    /// Reading the content.
    Receive,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stage = match self.stage {
            Stage::Open => "Error opening request",
            Stage::Send => "Error sending data",
            Stage::Headers => "Error querying headers",
            Stage::Receive => "Error receiving data",
        };
        write!(f, "{stage}: ({}) {}", self.code.0, describe(self.code))
    }
}

impl std::error::Error for Failure {}

/// What Windows says about an error of the library, which has texts of its own.
fn describe(code: Code) -> String {
    let mut text = [0; 1024];
    let flags = FORMAT_MESSAGE_FROM_HMODULE
        | FORMAT_MESSAGE_FROM_SYSTEM
        | FORMAT_MESSAGE_IGNORE_INSERTS
        | FORMAT_MESSAGE_ARGUMENT_ARRAY;
    // SAFETY: the name ends with a zero, and the buffer is as long as said.
    let length = unsafe {
        FormatMessageW(
            flags,
            GetModuleHandleW(wide_zero(LIBRARY).as_ptr()),
            code.0,
            0,
            text.as_mut_ptr(),
            text.len() as u32,
            null(),
        )
    };
    String::from_utf16_lossy(&text[..length as usize])
        .trim_end()
        .to_owned()
}

/// Calls a function of the library, and returns its result or the error.
///
/// # Safety
/// The function must take these arguments, and pointers in them must be valid for what it does.
unsafe fn call(library: Library, name: &str, arguments: &[u64]) -> Result<u64, Code> {
    let function = library::function(library, name)?;
    // SAFETY: as the caller says.
    match unsafe { library::call(function, arguments) }.integer {
        0 => Err(Code::last()),
        // The upper half means nothing when the result is a number.
        result => Ok(result),
    }
}

/// Like [`call`], for functions that tell success with a number of 32 bits.
///
/// # Safety
/// As for [`call`].
unsafe fn check(library: Library, name: &str, arguments: &[u64]) -> Result<(), Code> {
    // SAFETY: as the caller says.
    match unsafe { call(library, name, arguments) }? as u32 {
        0 => Err(Code::last()),
        _ => Ok(()),
    }
}

/// Something of the library that must be closed.
struct Handle(Library, u64);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is closed once.
        let _ = unsafe { call(self.0, "WinHttpCloseHandle", &[self.1]) };
    }
}

fn address<T: ?Sized>(value: &T) -> u64 {
    (&raw const *value).cast::<c_void>() as u64
}

impl Handle {
    fn set_option(&self, option: u64, value: u32) -> Result<(), Code> {
        // SAFETY: the value has 4 bytes, and is only read.
        unsafe {
            check(
                self.0,
                "WinHttpSetOption",
                &[self.1, option, address(&value), 4],
            )
        }
    }

    /// Reads a header, which is empty when there is none.
    fn header(&self, query: u64) -> String {
        let mut text = vec![0_u16; 4096];
        for _ in 0..2 {
            let mut size = (text.len() * 2) as u32;
            // SAFETY: the buffer is as large as said, and the library writes the size of the text.
            let result = unsafe {
                check(
                    self.0,
                    "WinHttpQueryHeaders",
                    &[
                        self.1,
                        query,
                        0,
                        text.as_mut_ptr() as u64,
                        &raw mut size as u64,
                        0,
                    ],
                )
            };
            match result {
                Ok(()) => return from_wide(&text[..size as usize / 2]),
                Err(Code(122)) => text = vec![0; size as usize / 2 + 1],
                Err(_) => break,
            }
        }
        String::new()
    }
}

fn open_session(library: Library, agent: &str) -> Result<Handle, Code> {
    let agent = wide_zero(agent);
    let open = |access| {
        // SAFETY: the text ends with a zero.
        unsafe {
            call(
                library,
                "WinHttpOpen",
                &[agent.as_ptr() as u64, access, 0, 0, 0],
            )
        }
    };
    // Windows 8 cannot find the proxy by itself.
    let session = open(ACCESS_AUTOMATIC_PROXY).or_else(|_| open(ACCESS_DEFAULT_PROXY))?;
    let session = Handle(library, session);
    // Older versions of Windows do not know TLS 1.3.
    session
        .set_option(OPTION_SECURE_PROTOCOLS, TLS_1_2 | TLS_1_3)
        .or_else(|_| session.set_option(OPTION_SECURE_PROTOCOLS, TLS_1_2))?;
    // SAFETY: the function only takes numbers.
    unsafe {
        check(
            library,
            "WinHttpSetTimeouts",
            &[session.1, 0, TIMEOUT, TIMEOUT, TIMEOUT],
        )
    }?;
    Ok(session)
}

/// Sends a request, and gives the content to `receive`, together with the headers. It returns false to stop. The first
/// time there is no content yet.
///
/// Where the server sends the client to another place, the answer of the server is returned.
pub fn send(
    request: &Request<'_>,
    receive: &mut dyn FnMut(&Response, &[u8]) -> bool,
) -> Result<Response, Failure> {
    let at = |stage| move |code| Failure { stage, code };
    let library = library::load(&path_in_system(LIBRARY), false).map_err(at(Stage::Open))?;
    let session = open_session(library, request.agent).map_err(at(Stage::Open))?;
    let host = wide_zero(request.host);
    // SAFETY: the text ends with a zero.
    let connection = unsafe {
        call(
            library,
            "WinHttpConnect",
            &[session.1, host.as_ptr() as u64, u64::from(request.port), 0],
        )
    }
    .map_err(at(Stage::Open))?;
    let connection = Handle(library, connection);
    let verb = wide_zero(if request.only_headers { "HEAD" } else { "GET" });
    let target = wide_zero(request.target);
    let secure = if request.is_secure { FLAG_SECURE } else { 0 };
    // SAFETY: the texts end with a zero, and the others may be missing.
    let handle = unsafe {
        call(
            library,
            "WinHttpOpenRequest",
            &[
                connection.1,
                verb.as_ptr() as u64,
                target.as_ptr() as u64,
                0,
                0,
                0,
                secure | FLAG_ESCAPE_DISABLE,
            ],
        )
    }
    .map_err(at(Stage::Open))?;
    let handle = Handle(library, handle);
    handle
        .set_option(OPTION_REDIRECT_POLICY, REDIRECT_NEVER)
        .map_err(at(Stage::Open))?;
    let headers = wide_zero(request.headers);
    let headers_pointer = match request.headers {
        "" => null(),
        _ => headers.as_ptr(),
    };
    // SAFETY: the text ends with a zero, which the length of -1 says, and there is no content.
    unsafe {
        check(
            library,
            "WinHttpSendRequest",
            &[
                handle.1,
                headers_pointer as u64,
                match request.headers {
                    "" => 0,
                    _ => u64::from(u32::MAX),
                },
                0,
                0,
                0,
                0,
            ],
        )
    }
    .map_err(at(Stage::Send))?;
    // SAFETY: the request was sent.
    unsafe { check(library, "WinHttpReceiveResponse", &[handle.1, 0]) }
        .map_err(at(Stage::Receive))?;
    let response = Response {
        status: handle
            .header(QUERY_STATUS_CODE)
            .parse()
            .map_err(|_| at(Stage::Headers)(Code::last()))?,
        status_text: handle.header(QUERY_STATUS_TEXT),
        length: handle.header(QUERY_CONTENT_LENGTH).parse().ok(),
        last_modified: handle.header(QUERY_LAST_MODIFIED),
        location: handle.header(QUERY_LOCATION),
    };
    if request.only_headers {
        return Ok(response);
    }
    if !receive(&response, &[]) {
        return Ok(response);
    }
    let mut buffer = vec![0_u8; 1 << 16];
    loop {
        // Reading alone would wait until the buffer is full.
        let mut available = 0_u32;
        // SAFETY: the library writes the number.
        unsafe {
            check(
                library,
                "WinHttpQueryDataAvailable",
                &[handle.1, &raw mut available as u64],
            )
        }
        .map_err(at(Stage::Receive))?;
        let wanted = buffer.len().min(available as usize);
        if wanted == 0 {
            return Ok(response);
        }
        let mut read = 0_u32;
        // SAFETY: the buffer is as large as said.
        unsafe {
            check(
                library,
                "WinHttpReadData",
                &[
                    handle.1,
                    buffer.as_mut_ptr() as u64,
                    wanted as u64,
                    &raw mut read as u64,
                ],
            )
        }
        .map_err(at(Stage::Receive))?;
        if read == 0 || !receive(&response, &buffer[..read as usize]) {
            return Ok(response);
        }
    }
}
