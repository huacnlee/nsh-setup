// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! An installer starts itself again, to get more rights. The first process stays, and runs programs as the original
//! user for the second one: it is the server, and the second process its client. They share a piece of memory.

use std::{
    cell::RefCell,
    ptr::{NonNull, null, null_mut},
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};

use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_INVALID_WINDOW_HANDLE, HWND,
            INVALID_HANDLE_VALUE, LocalFree, SetLastError,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSID, SECURITY_ATTRIBUTES, TOKEN_INFORMATION_CLASS,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel, TokenUser,
        },
        Storage::FileSystem::SYNCHRONIZE,
        System::{
            LibraryLoader::GetModuleHandleW,
            Memory::{
                CreateFileMappingW, FILE_MAP_ALL_ACCESS, FILE_MAP_WRITE, MEM_COMMIT,
                MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
                SEC_RESERVE, UnmapViewOfFile, VirtualAlloc,
            },
            Threading::{
                CreateProcessW, GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_INFORMATION,
                STARTUPINFOW, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{
                SEE_MASK_FLAG_DDEWAIT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS,
                SEE_MASK_NOZONECHECKS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, CreateWindowExW, DestroyWindow, GetWindowThreadProcessId,
                IsWindow, SW_SHOWNORMAL, WM_NULL,
            },
        },
    },
    core::w,
};

use crate::{
    error::Code,
    messages::{Window, Woken, process_messages, wait},
    process::{Command, Handle, Wait},
    system::{final_path, is_admin, token},
    temp::random_name,
    text::{from_pointer, wide_zero},
};

/// Why something here failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// The user does not want to give more rights.
    Cancelled,
    /// Something that should not happen.
    Internal(String),
    /// A function of Windows failed.
    Windows(&'static str, Code),
}

type Result<T> = std::result::Result<T, Error>;

fn internal<T>(text: impl Into<String>) -> Result<T> {
    Err(Error::Internal(text.into()))
}

fn failed(function: &'static str) -> Error {
    Error::Windows(function, Code::last())
}

/// The environment variable that says that this program was started again. It has the name that the original uses.
const BLOCK: &str = "ISETUP_RESPAWNPROCESS_WAS_ALREADY_CALLED";

const NAME: &str = r"Local\NshSetupSpawnSharedMemory-";
const ID_LENGTH: usize = 15;
/// Room behind the memory that is never there, so that writing past the end fails.
const GUARD: usize = 0x10000;
const VERSION: u32 = 1;

const FREE: u32 = 0;
const CLIENT_PREPARES: u32 = 1;
const FOR_SERVER: u32 = 2;
const SERVER_WORKS: u32 = 3;
const FOR_CLIENT: u32 = 4;
const CLIENT_READS: u32 = 5;

const UNKNOWN: u32 = 0;
const INVALID: u32 = 1;
const RETURNED: u32 = 2;

/// What both processes see.
///
/// `state` is a lock as well: it only moves forward, and starts again after the last one. The fields behind it belong
/// to the client in `CLIENT_PREPARES` and `CLIENT_READS`, to the server in `SERVER_WORKS`, and else to nobody.
#[repr(C)]
struct Shared {
    size: u32,
    version: u32,
    server: AtomicU32,
    first: AtomicU32,
    is_connected: AtomicU32,
    is_told_to_end: AtomicU32,
    exit_code: AtomicU32,
    state: AtomicU32,
    result: u32,
    has_run: u32,
    code: u32,
    length: u32,
    data: [u8; 0x40000],
}

/// The shared memory, as this process sees it.
struct Memory(NonNull<Shared>);

impl Memory {
    fn map(mapping: &Handle) -> Result<Self> {
        // SAFETY: the handle is open.
        let view =
            unsafe { MapViewOfFile(mapping.0, FILE_MAP_WRITE, 0, 0, size_of::<Shared>() + GUARD) };
        match NonNull::new(view.Value) {
            Some(view) => Ok(Self(view.cast())),
            None => Err(failed("MapViewOfFile")),
        }
    }

    fn atomic(&self, field: impl FnOnce(*mut Shared) -> *mut AtomicU32) -> &AtomicU32 {
        // SAFETY: the memory is there for as long as `self`, and only used as an atomic.
        unsafe { &*field(self.0.as_ptr()) }
    }

    fn server(&self) -> &AtomicU32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).server })
    }

    fn first(&self) -> &AtomicU32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).first })
    }

    fn is_connected(&self) -> &AtomicU32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).is_connected })
    }

    fn is_told_to_end(&self) -> &AtomicU32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).is_told_to_end })
    }

    fn exit_code(&self) -> &AtomicU32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).exit_code })
    }

    /// Moves the state forward if it is `from`. Returns the one it was in.
    fn change(&self, from: u32, to: u32) -> u32 {
        // SAFETY: only the address is taken.
        self.atomic(|shared| unsafe { &raw mut (*shared).state })
            .compare_exchange(from, to, SeqCst, SeqCst)
            .unwrap_or_else(|other| other)
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        let view = MEMORY_MAPPED_VIEW_ADDRESS {
            Value: self.0.as_ptr().cast(),
        };
        // SAFETY: nothing uses the memory after this.
        unsafe { UnmapViewOfFile(view) };
    }
}

/// What the client wants the server to run, as bytes.
#[derive(Debug, Eq, PartialEq)]
struct Request {
    /// The verb for the shell, if that is to open the file.
    verb: Option<String>,
    filename: String,
    parameters: String,
    directory: String,
    wait: Wait,
    show: i32,
    native_files: bool,
    current: String,
}

impl Request {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        // What fits into a text of Windows NT.
        const LONGEST: usize = 0x7ffe;
        let mut bytes = Vec::new();
        bytes.extend(u32::from(self.verb.is_some()).to_le_bytes());
        let wait: u32 = match self.wait {
            Wait::No => 0,
            Wait::UntilTerminated => 1,
            Wait::UntilIdle => 2,
        };
        bytes.extend(wait.to_le_bytes());
        bytes.extend(self.show.to_le_bytes());
        bytes.extend(u32::from(self.native_files).to_le_bytes());
        for text in [
            self.verb.as_deref().unwrap_or_default(),
            &self.filename,
            &self.parameters,
            &self.directory,
            &self.current,
        ] {
            if text.contains('\0') {
                return internal("WriteStringToStream: String contains null character");
            }
            if text.encode_utf16().count() > LONGEST {
                return internal("WriteStringToStream: Length limit exceeded");
            }
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend(text.as_bytes());
        }
        Ok(bytes)
    }

    fn from_bytes(mut bytes: &[u8]) -> Option<Self> {
        fn number(bytes: &mut &[u8]) -> Option<u32> {
            let (number, rest) = bytes.split_first_chunk()?;
            *bytes = rest;
            Some(u32::from_le_bytes(*number))
        }
        fn text(bytes: &mut &[u8]) -> Option<String> {
            let length = number(bytes)? as usize;
            let (text, rest) = bytes.split_at_checked(length)?;
            *bytes = rest;
            let text = String::from_utf8(text.to_vec()).ok()?;
            (!text.contains('\0')).then_some(text)
        }
        let bytes = &mut bytes;
        let uses_shell = match number(bytes)? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let wait = match number(bytes)? {
            0 => Wait::No,
            1 => Wait::UntilTerminated,
            2 => Wait::UntilIdle,
            _ => return None,
        };
        let show = number(bytes)? as i32;
        let native_files = match number(bytes)? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let verb = text(bytes)?;
        let this = Self {
            verb: uses_shell.then_some(verb),
            filename: text(bytes)?,
            parameters: text(bytes)?,
            directory: text(bytes)?,
            wait,
            show,
            native_files,
            current: text(bytes)?,
        };
        bytes.is_empty().then_some(this)
    }

    fn run(&self) -> crate::Result<u32> {
        let own = std::env::current_dir();
        // As in the original, the program runs also when the directory is not there for this user.
        let _ = std::env::set_current_dir(&self.current);
        let command = Command {
            filename: &self.filename,
            parameters: &self.parameters,
            directory: &self.directory,
            wait: self.wait,
            show: self.show,
            hide_console: false,
            native_files: self.native_files,
        };
        let result = match &self.verb {
            Some(verb) => command.open(verb, &mut process_messages),
            None => command.run(None, &mut process_messages),
        };
        if let Ok(own) = own {
            let _ = std::env::set_current_dir(own);
        }
        result
    }
}

/// The text of a security identifier in the token of this process.
fn own_sid(
    class: TOKEN_INFORMATION_CLASS,
    find: impl FnOnce(*const u8) -> PSID,
) -> crate::Result<String> {
    let token = Handle(token(TOKEN_QUERY)?);
    // Larger than any identifier with its header, and aligned as they need it.
    let mut buffer = [0_u64; 64];
    let mut size = 0;
    let mut text = null_mut();
    // SAFETY: the buffer is as large as said, the identifier lies in it, and Windows allocates the text.
    unsafe {
        Code::check(GetTokenInformation(
            token.0,
            class,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &raw mut size,
        ))?;
        Code::check(ConvertSidToStringSidW(
            find(buffer.as_ptr().cast()),
            &raw mut text,
        ))?;
        let sid = String::from_utf16_lossy(&from_pointer(text));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// Who may use the shared memory: the system, administrators and, unless one of the two processes is an administrator,
/// this user. The label keeps out processes with a lower level of integrity than this one, also when they run as this
/// user.
fn access_rules(client_is_admin: bool) -> Result<String> {
    let mut rules =
        format!("D:(A;;{FILE_MAP_ALL_ACCESS:#x};;;SY)(A;;{FILE_MAP_ALL_ACCESS:#x};;;BA)");
    if !is_admin() && !client_is_admin {
        // SAFETY: Windows filled the structure.
        let user = own_sid(TokenUser, |data| unsafe {
            (*data.cast::<TOKEN_USER>()).User.Sid
        })
        .map_err(|code| Error::Windows("GetCurrentUserSid", code))?;
        // Without the right to read, no process with low integrity can open it.
        rules += &format!("(A;;{FILE_MAP_WRITE:#x};;;{user})");
    }
    // SAFETY: Windows filled the structure.
    let level = own_sid(TokenIntegrityLevel, |data| unsafe {
        (*data.cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid
    })
    .map_err(|code| Error::Windows("GetCurrentProcessIntegrityLevelSid", code))?;
    Ok(format!("{rules}S:(ML;;NWNRNX;;;{level})"))
}

/// Creates memory with a name that nobody can guess, as others could put a link in its place.
fn create_mapping(client_is_admin: bool) -> Result<(String, Handle)> {
    const TRIES: usize = 10;
    let rules = wide_zero(access_rules(client_is_admin)?);
    let mut descriptor = null_mut();
    // SAFETY: the text ends with a zero, and Windows allocates the descriptor.
    let is_valid = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rules.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor,
            null_mut(),
        )
    };
    if is_valid == 0 {
        return Err(failed(
            "ConvertStringSecurityDescriptorToSecurityDescriptor",
        ));
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let mut result = internal("CreateFileMapping");
    for _ in 0..TRIES {
        let id = match random_name(ID_LENGTH) {
            Ok(id) => id,
            Err(code) => {
                result = Err(Error::Windows("BCryptGenRandom", code));
                break;
            }
        };
        // SAFETY: the name ends with a zero, and the descriptor is not freed yet.
        let (mapping, code) = unsafe {
            SetLastError(0);
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                &raw const attributes,
                SEC_RESERVE | PAGE_READWRITE,
                0,
                (size_of::<Shared>() + GUARD) as u32,
                wide_zero(format!("{NAME}{id}")).as_ptr(),
            );
            let code = Code::last();
            (Handle(mapping), code)
        };
        // Memory that is there already is that of somebody else.
        if !mapping.0.is_null() && code.0 != ERROR_ALREADY_EXISTS {
            result = Ok((id, mapping));
            break;
        }
        result = Err(Error::Windows("CreateFileMapping", code));
    }
    // SAFETY: the descriptor is freed once.
    unsafe { LocalFree(descriptor) };
    result
}

/// The side that runs programs for the other one.
pub struct Server {
    window: HWND,
    id: String,
    /// Open until the client is there. Without it, the memory has no name any more.
    mapping: RefCell<Option<Handle>>,
    memory: Memory,
}

impl Server {
    /// Creates the memory. `client_is_admin` is whether the other process is sure to have the rights of an
    /// administrator.
    pub fn create(client_is_admin: bool) -> Result<Self> {
        let (id, mapping) = create_mapping(client_is_admin)?;
        let memory = Memory::map(&mapping)?;
        // SAFETY: the texts end with a zero.
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!(""),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            return Err(failed("CreateWindowEx"));
        }
        let this = Self {
            window,
            id,
            mapping: RefCell::new(Some(mapping)),
            memory,
        };
        let shared = this.memory.0.as_ptr();
        // SAFETY: the memory is as large as said, and new, so that it holds zeros and nobody else uses it.
        unsafe {
            let size = size_of::<Shared>();
            if VirtualAlloc(shared.cast(), size, MEM_COMMIT, PAGE_READWRITE).is_null() {
                let error = failed("VirtualAlloc");
                // The end of the server would write to it.
                DestroyWindow(window);
                std::mem::forget(this);
                return Err(error);
            }
            (*shared).size = size as u32;
            (*shared).version = VERSION;
        }
        let number = window as usize as u32;
        this.memory.first().store(number, SeqCst);
        this.memory.server().store(number, SeqCst);
        Ok(this)
    }

    /// What the client needs to find the server.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Sets a window of the process that ends last, if that is not this one.
    pub fn set_first(&self, window: Window) {
        self.memory.first().store(window.0, SeqCst);
    }

    /// Does what the client asked for since the last time. Returns the exit code if this process is to end.
    fn serve(&self) -> Option<u32> {
        let memory = &self.memory;
        if memory.is_connected().load(SeqCst) != 0 {
            self.mapping.borrow_mut().take();
        }
        if memory.change(FOR_SERVER, SERVER_WORKS) == FOR_SERVER {
            let shared = memory.0.as_ptr();
            // SAFETY: the fields belong to this process in this state. The bytes are copied before they are read, and
            // are not more than there can be.
            let request = unsafe {
                let length = (*shared).length as usize;
                let mut bytes = vec![0; length.min(size_of_val(&(*shared).data))];
                let data = (&raw const (*shared).data).cast::<u8>();
                data.copy_to_nonoverlapping(bytes.as_mut_ptr(), bytes.len());
                Request::from_bytes(&bytes)
            };
            let result = request.map(|request| request.run());
            // SAFETY: as before.
            unsafe {
                (*shared).result = if result.is_some() { RETURNED } else { INVALID };
                if let Some(result) = result {
                    (*shared).has_run = result.is_ok().into();
                    (*shared).code = result.unwrap_or_else(|code| code.0);
                }
            }
            memory.change(SERVER_WORKS, FOR_CLIENT);
        }
        (memory.is_told_to_end().load(SeqCst) != 0).then(|| memory.exit_code().load(SeqCst))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.memory.server().store(0, SeqCst);
        self.memory.first().store(0, SeqCst);
        // SAFETY: this thread created the window.
        unsafe { DestroyWindow(self.window) };
    }
}

/// Forgets that this program was started again, so that it is not passed on to other installers.
pub fn unblock() {
    // SAFETY: on Windows, other threads may use the environment at the same time.
    unsafe { std::env::remove_var(BLOCK) };
}

fn start(elevates: bool, exe: &str, parameters: &str) -> Result<Handle> {
    let exe = final_path(exe.as_ref()).to_string_lossy().into_owned();
    let directory = std::env::current_dir().map(|directory| final_path(&directory));
    let directory =
        directory.map_err(|error| Error::Windows("GetCurrentDirectory", error.into()))?;
    let directory = wide_zero(directory);
    if !elevates {
        // Unlike the shell, this takes programs with any extension.
        let mut line = wide_zero(match parameters {
            "" => format!("\"{exe}\""),
            _ => format!("\"{exe}\" {parameters}"),
        });
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the texts end with a zero, the line may be changed, and the handle of the thread is closed once.
        return unsafe {
            if CreateProcessW(
                null(),
                line.as_mut_ptr(),
                null(),
                null(),
                0,
                0,
                null(),
                directory.as_ptr(),
                &raw const startup,
                &raw mut process,
            ) == 0
            {
                return Err(failed("CreateProcess"));
            }
            CloseHandle(process.hThread);
            Ok(Handle(process.hProcess))
        };
    }
    if !exe.to_ascii_lowercase().ends_with(".exe") {
        return internal("Cannot respawn self, not named .exe");
    }
    let (exe, parameters) = (wide_zero(exe), wide_zero(parameters));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI
            | SEE_MASK_FLAG_DDEWAIT
            | SEE_MASK_NOCLOSEPROCESS
            | SEE_MASK_NOZONECHECKS,
        lpVerb: w!("runas"),
        lpFile: exe.as_ptr(),
        lpParameters: parameters.as_ptr(),
        lpDirectory: directory.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the texts end with a zero.
    if unsafe { ShellExecuteExW(&raw mut info) } == 0 {
        return Err(match Code::last() {
            Code(ERROR_CANCELLED) => Error::Cancelled,
            code => Error::Windows("ShellExecuteEx", code),
        });
    }
    match info.hProcess.is_null() {
        true => internal("ShellExecuteEx returned hProcess=0"),
        false => Ok(Handle(info.hProcess)),
    }
}

/// Starts a program of this app, with the rights of an administrator if `elevates`. Waits for its end, and serves it
/// until then. Returns the exit code for this process.
pub fn respawn(
    elevates: bool,
    exe: &str,
    parameters: &str,
    server: Option<&Server>,
) -> Result<u32> {
    // The callers do not get here when a parameter says that they were started again. This is for the case that the
    // parameter is lost on the way, as programs that start themselves without an end are hard to stop.
    if std::env::var_os(BLOCK).is_some_and(|value| !value.is_empty()) {
        return internal("Setup/Uninstall process was already respawned");
    }
    // SAFETY: on Windows, other threads may use the environment at the same time.
    unsafe { std::env::set_var(BLOCK, "1") };
    let process = start(elevates, exe, parameters);
    unblock();
    let process = process?;
    loop {
        process_messages();
        if let Some(code) = server.and_then(Server::serve) {
            return Ok(code);
        }
        if wait(process.0, INFINITE) != Woken::Message {
            break;
        }
    }
    process_messages();
    let mut code = 0;
    // SAFETY: the handle is open.
    match unsafe { GetExitCodeProcess(process.0, &raw mut code) } {
        0 => Err(failed("GetExitCodeProcess")),
        _ => Ok(code),
    }
}

/// The side that asks for programs.
pub struct Client {
    memory: Memory,
}

impl Client {
    /// Finds the server.
    pub fn connect(id: &str) -> Result<Self> {
        if id.len() != ID_LENGTH {
            return internal("InitializeSpawnClient: Wrong ID length");
        }
        let is_valid = |byte: u8| byte.is_ascii_digit() || byte.is_ascii_uppercase();
        if !id.bytes().all(is_valid) {
            return internal("InitializeSpawnClient: Invalid characters in ID");
        }
        let name = wide_zero(format!("{NAME}{id}"));
        // SAFETY: the name ends with a zero.
        let mapping = Handle(unsafe { OpenFileMappingW(FILE_MAP_WRITE, 0, name.as_ptr()) });
        if mapping.0.is_null() {
            return Err(failed("OpenFileMapping"));
        }
        let memory = Memory::map(&mapping)?;
        // SAFETY: the server does not change these any more.
        let found = unsafe {
            let shared = memory.0.as_ptr();
            ((*shared).size, (*shared).version)
        };
        if found != (size_of::<Shared>() as u32, VERSION) {
            return internal("InitializeSpawnClient: Wrong size or version");
        }
        if memory.is_connected().swap(1, SeqCst) != 0 {
            return internal("InitializeSpawnClient: Client already connected");
        }
        let this = Self { memory };
        this.wake();
        Ok(this)
    }

    fn server(&self) -> Window {
        Window(self.memory.server().load(SeqCst))
    }

    /// Lets the server look at the memory.
    fn wake(&self) -> bool {
        self.server().0 != 0 && self.server().post(WM_NULL, 0, 0)
    }

    fn check_server(&self) -> Result<()> {
        let window = self.server();
        // SAFETY: Windows checks the handle.
        if window.0 != 0 && unsafe { IsWindow(window.handle()) } != 0 {
            return Ok(());
        }
        self.memory.server().store(0, SeqCst);
        internal(format!(
            "CallSpawnServer: Server window invalid (${:x})",
            window.0
        ))
    }

    /// Lets the server put the windows of its programs in front of those of this process.
    fn allow_foreground(&self) {
        let mut process = 0;
        // SAFETY: there is room for the number.
        unsafe {
            if GetWindowThreadProcessId(self.server().handle(), &raw mut process) != 0 {
                AllowSetForegroundWindow(process);
            }
        }
    }

    /// Runs a program as the original user, or opens a file when there is a `verb`. The result is that of
    /// [`Command::run`] and [`Command::open`].
    pub fn run(
        &self,
        command: &Command<'_>,
        verb: Option<&str>,
        idle: &mut dyn FnMut(),
    ) -> Result<crate::Result<u32>> {
        // The server says nothing when it has done its work.
        const PAUSE: u32 = 50;
        self.check_server()?;
        let current = std::env::current_dir().unwrap_or_default();
        let bytes = Request {
            verb: verb.map(str::to_owned),
            filename: command.filename.to_owned(),
            parameters: command.parameters.to_owned(),
            directory: command.directory.to_owned(),
            wait: command.wait,
            native_files: command.native_files,
            show: command.show,
            current: current.to_string_lossy().into_owned(),
        }
        .to_bytes()?;
        let shared = self.memory.0.as_ptr();
        // SAFETY: only the size of the field counts.
        if bytes.len() > unsafe { size_of_val(&(*shared).data) } {
            return internal("CallSpawnServer: Data size out of range");
        }
        if self.memory.change(FREE, CLIENT_PREPARES) != FREE {
            return internal("CallSpawnServer: State not free");
        }
        // SAFETY: the fields belong to this process in this state, and there is room for the bytes.
        unsafe {
            (*shared).result = UNKNOWN;
            (*shared).has_run = 0;
            (*shared).code = u32::MAX;
            (*shared).length = bytes.len() as u32;
            let data = (&raw mut (*shared).data).cast::<u8>();
            bytes.as_ptr().copy_to_nonoverlapping(data, bytes.len());
        }
        self.allow_foreground();
        self.memory.change(CLIENT_PREPARES, FOR_SERVER);
        self.wake();
        loop {
            idle();
            match self.memory.change(FOR_CLIENT, CLIENT_READS) {
                FOR_CLIENT => break,
                FOR_SERVER | SERVER_WORKS => {}
                state => {
                    return internal(format!("CallSpawnServer: Unexpected state ({state})"));
                }
            }
            self.check_server()?;
            wait(null_mut(), PAUSE);
        }
        // SAFETY: the fields belong to this process in this state.
        let (result, has_run, code) =
            unsafe { ((*shared).result, (*shared).has_run, (*shared).code) };
        self.memory.change(CLIENT_READS, FREE);
        match (result, has_run) {
            (RETURNED, 0) => Ok(Err(Code(code))),
            (RETURNED, _) => Ok(Ok(code)),
            _ => internal(format!(
                "CallSpawnServer: Unexpected request result ({result})"
            )),
        }
    }

    /// Lets the first process end with an exit code, and waits a while for that. `log` gets what happens.
    pub fn stop(&self, exit_code: u32, log: &mut dyn FnMut(&str)) {
        const LIMIT: u32 = 5000;
        const LIMIT_WITHOUT_PROCESS: u64 = 2000;
        let mut log_error = |text: &str| {
            let code = Code::last();
            log(&format!("{text} ({}: {code})", code.0));
        };
        let mut id = 0;
        let first = Window(self.memory.first().load(SeqCst));
        // SAFETY: there is room for the number, and the handle closes itself.
        let process = Handle(unsafe {
            GetWindowThreadProcessId(first.handle(), &raw mut id);
            match id {
                0 => null_mut(),
                id => OpenProcess(SYNCHRONIZE, 0, id),
            }
        });
        match (id, process.0.is_null()) {
            (0, _) => log_error("Failed to get PID of first process."),
            (_, true) => log_error("Failed to open handle to first process."),
            _ => {}
        }
        self.memory.exit_code().store(exit_code, SeqCst);
        self.memory.is_told_to_end().store(1, SeqCst);
        if !self.wake() {
            if self.server().0 == 0 {
                // SAFETY: the function has no requirements.
                unsafe { SetLastError(ERROR_INVALID_WINDOW_HANDLE) };
            }
            log_error("Failed to send message.");
        }
        log("Waiting for first process to exit.");
        if process.0.is_null() {
            log("Unable to wait; sleeping instead.");
            std::thread::sleep(std::time::Duration::from_millis(LIMIT_WITHOUT_PROCESS));
            return;
        }
        // SAFETY: the handle is open.
        match unsafe { WaitForSingleObject(process.0, LIMIT) } {
            0 => log("Wait successful."),
            _ => log("Wait timed out."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            verb: Some("open".into()),
            filename: r"C:\Größe\a.exe".into(),
            parameters: "/x \"y z\"".into(),
            directory: String::new(),
            wait: Wait::UntilIdle,
            show: -1,
            native_files: true,
            current: r"C:\".into(),
        }
    }

    #[test]
    fn requests_as_bytes() {
        for request in [
            request(),
            Request {
                verb: None,
                wait: Wait::No,
                ..request()
            },
        ] {
            let bytes = request.to_bytes().unwrap();
            assert_eq!(Request::from_bytes(&bytes), Some(request));
            for end in 0..bytes.len() {
                assert_eq!(Request::from_bytes(&bytes[..end]), None);
            }
            let longer = [&bytes[..], &[0]].concat();
            assert_eq!(Request::from_bytes(&longer), None);
        }
        let zero = Request {
            filename: "a\0b".into(),
            ..request()
        };
        assert!(zero.to_bytes().is_err());
    }

    #[test]
    fn a_server_runs_programs() {
        let server = Server::create(false).unwrap();
        let client = Client::connect(server.id()).unwrap();
        assert!(Client::connect(server.id()).is_err());
        let mut command = Command {
            filename: ">",
            parameters: "cmd.exe /c exit 7",
            directory: "",
            wait: Wait::UntilTerminated,
            show: 0,
            hide_console: false,
            native_files: false,
        };
        let mut serve = || {
            process_messages();
            assert_eq!(server.serve(), None);
        };
        assert_eq!(client.run(&command, None, &mut serve), Ok(Ok(7)));
        command.parameters = "there-is-no-such-program.exe";
        assert_eq!(client.run(&command, None, &mut serve), Ok(Err(Code(2))));
        // Without its handle, the memory has no name any more.
        let error = Client::connect(server.id()).err();
        assert_eq!(error, Some(Error::Windows("OpenFileMapping", Code(2))));
        drop(server);
        assert!(client.run(&command, None, &mut || {}).is_err());
    }
}
