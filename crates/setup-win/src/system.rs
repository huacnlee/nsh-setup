// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! What kind of computer this is, and who uses it.

use std::{
    ffi::{CStr, OsString},
    fs,
    path::{Component, Path, PathBuf, Prefix},
    ptr::{null, null_mut},
    slice,
};

use setup_format::language::UserLanguage;
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_SUCCESS, FILETIME, GetLastError, HANDLE, LPARAM, RECT, SYSTEMTIME,
        },
        Globalization::{
            CP_ACP, GetACP, GetLocaleInfoW, GetUserDefaultLangID, GetUserDefaultUILanguage,
            LOCALE_ICURRDIGITS, LOCALE_ICURRENCY, LOCALE_IDEFAULTANSICODEPAGE, LOCALE_INEGCURR,
            LOCALE_S1159, LOCALE_S2359, LOCALE_SABBREVDAYNAME1, LOCALE_SABBREVMONTHNAME1,
            LOCALE_SCURRENCY, LOCALE_SDATE, LOCALE_SDAYNAME1, LOCALE_SDECIMAL, LOCALE_SLONGDATE,
            LOCALE_SMONTHNAME1, LOCALE_SSHORTDATE, LOCALE_STHOUSAND, LOCALE_STIME,
            LOCALE_STIMEFORMAT, LOCALE_USER_DEFAULT, MultiByteToWideChar, WideCharToMultiByte,
        },
        Graphics::Gdi::{EnumFontsW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW},
        Security::{
            AdjustTokenPrivileges,
            Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
            GetTokenInformation, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
            TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION_TYPE, TOKEN_PRIVILEGES, TOKEN_QUERY,
            TokenElevationType, TokenElevationTypeLimited,
        },
        System::{
            Diagnostics::Debug::MessageBeep,
            Environment::GetCommandLineW,
            LibraryLoader::{
                FindResourceW, GetModuleHandleW, GetProcAddress, LoadLibraryW, LoadResource,
                LockResource, SizeofResource,
            },
            Shutdown::{EWX_REBOOT, ExitWindowsEx},
            SystemInformation::{
                GetLocalTime, GetSystemDirectoryW, GetSystemTimeAsFileTime,
                GetSystemWindowsDirectoryW, GetSystemWow64DirectoryW, GetWindowsDirectoryW,
                IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
                IMAGE_FILE_MACHINE_ARMNT, IMAGE_FILE_MACHINE_I386, OSVERSIONINFOEXW,
            },
            Threading::{
                GetCurrentProcess, GetProcessMitigationPolicy, MACHINE_ATTRIBUTES,
                OpenProcessToken, ProcessRedirectionTrustPolicy, SetProcessMitigationPolicy,
                UserEnabled,
            },
            Time::{FileTimeToSystemTime, SystemTimeToFileTime},
            WindowsProgramming::{GetComputerNameW, GetUserNameW},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Shell::IsUserAnAdmin,
            WindowsAndMessaging::{
                AdjustWindowRectEx, CharToOemBuffA, GetSystemMetrics, HWND_BROADCAST,
                OemToCharBuffA, SM_CXSCREEN, SM_CYSCREEN, SM_CYVSCROLL, SMTO_ABORTIFHUNG,
                SPI_GETHIGHCONTRAST, SPI_GETWORKAREA, SendMessageTimeoutW, SystemParametersInfoW,
                WM_SETTINGCHANGE, WS_CAPTION, WS_EX_DLGMODALFRAME, WS_EX_WINDOWEDGE, WS_SYSMENU,
                WS_THICKFRAME,
            },
        },
    },
    core::w,
};

use crate::{
    error::{Code, Result},
    files,
    registry::{Access, Key, Root, View},
    text::{from_pointer, from_wide, wide_zero},
};

/// The whole command line.
pub fn command_line() -> Vec<u16> {
    // SAFETY: Windows returns a text that ends with a zero and lives as long as the program.
    unsafe { from_pointer(GetCommandLineW()) }
}

/// The data of a resource of this program.
pub fn resource(type_id: u16, name: u16) -> Option<&'static [u8]> {
    // SAFETY: resources of the program live as long as it, and Windows says how large they are.
    unsafe {
        let module = GetModuleHandleW(null());
        let found = FindResourceW(
            module,
            name as usize as *const u16,
            type_id as usize as *const u16,
        );
        if found.is_null() {
            return None;
        }
        let size = SizeofResource(module, found);
        let data = LockResource(LoadResource(module, found));
        (!data.is_null()).then(|| slice::from_raw_parts(data.cast(), size as usize))
    }
}

/// The user's language.
#[derive(Clone, Copy, Debug)]
pub struct User;

impl UserLanguage for User {
    fn ui_language(&self) -> u16 {
        // SAFETY: the function has no requirements.
        unsafe { GetUserDefaultUILanguage() }
    }

    fn locale(&self) -> u16 {
        // SAFETY: the function has no requirements.
        unsafe { GetUserDefaultLangID() }
    }

    fn code_page(&self, language: u16) -> Option<u32> {
        let mut text = [0; 16];
        // SAFETY: the buffer is as long as said.
        let length = unsafe {
            GetLocaleInfoW(
                language.into(),
                LOCALE_IDEFAULTANSICODEPAGE,
                text.as_mut_ptr(),
                text.len() as i32,
            )
        };
        let digits = usize::try_from(length).ok()?.checked_sub(1)?;
        String::from_utf16_lossy(&text[..digits]).parse().ok()
    }
}

/// The code page of programs that do not use Unicode.
pub fn ansi_code_page() -> u32 {
    // SAFETY: the function has no requirements.
    unsafe { GetACP() }
}

/// Decodes a text in the code page of the system.
pub fn from_ansi(text: &[u8]) -> String {
    String::from_utf16_lossy(&ansi_to_wide(text))
}

/// Decodes a text in the code page of the system.
pub fn ansi_to_wide(text: &[u8]) -> Vec<u16> {
    decode(CP_ACP, text)
}

/// Decodes a text in a code page.
pub fn decode(code_page: u32, text: &[u8]) -> Vec<u16> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut units = vec![0; text.len()];
    // SAFETY: both buffers are as long as said. No character needs more units than bytes.
    let length = unsafe {
        MultiByteToWideChar(
            code_page,
            0,
            text.as_ptr(),
            text.len() as i32,
            units.as_mut_ptr(),
            units.len() as i32,
        )
    };
    units.truncate(length.max(0) as usize);
    units
}

/// Encodes a text in the code page of the system. Characters it does not have turn into others, or into `?`.
pub fn wide_to_ansi(text: &[u16]) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut bytes = vec![0; text.len() * 4];
    // SAFETY: both buffers are as long as said.
    let length = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            text.as_ptr(),
            text.len() as i32,
            bytes.as_mut_ptr(),
            bytes.len() as i32,
            null(),
            null_mut(),
        )
    };
    bytes.truncate(length.max(0) as usize);
    bytes
}

/// Follows the redirections in a path, and returns it as it is when that fails.
pub fn final_path(path: &Path) -> PathBuf {
    let Ok(found) = fs::canonicalize(path) else {
        return path.to_owned();
    };
    // Not all programs understand the prefix `\\?\`.
    let mut components = found.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return found;
    };
    let mut start = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => OsString::from(format!("{}:", char::from(letter))),
        Prefix::VerbatimUNC(server, share) => {
            let mut start = OsString::from(r"\\");
            start.push(server);
            start.push(r"\");
            start.push(share);
            start
        }
        _ => return found,
    };
    start.push(components.as_path());
    start.into()
}

fn directory(get: impl FnOnce(*mut u16, u32) -> u32) -> String {
    let mut buffer = [0; 260];
    let length = get(buffer.as_mut_ptr(), buffer.len() as u32) as usize;
    match length < buffer.len() {
        true => String::from_utf16_lossy(&buffer[..length]),
        false => String::new(),
    }
}

/// The system directory of this process.
pub fn system_directory() -> String {
    // SAFETY: the buffer is as long as said.
    directory(|buffer, size| unsafe { GetSystemDirectoryW(buffer, size) })
}

/// The system directory of 32-bit programs on 64-bit Windows, or an empty text.
pub fn wow64_directory() -> String {
    // SAFETY: the buffer is as long as said.
    directory(|buffer, size| unsafe { GetSystemWow64DirectoryW(buffer, size) })
}

/// The Windows directory of the user.
pub fn windows_directory() -> String {
    // SAFETY: the buffer is as long as said.
    directory(|buffer, size| unsafe { GetWindowsDirectoryW(buffer, size) })
}

/// The Windows directory of the computer.
pub fn system_windows_directory() -> String {
    // SAFETY: the buffer is as long as said.
    directory(|buffer, size| unsafe { GetSystemWindowsDirectoryW(buffer, size) })
}

/// The name of the computer.
pub fn computer_name() -> String {
    let mut buffer = [0; 64];
    let mut size = buffer.len() as u32;
    // SAFETY: the buffer is as long as said.
    match unsafe { GetComputerNameW(buffer.as_mut_ptr(), &raw mut size) } {
        0 => String::new(),
        _ => from_wide(&buffer),
    }
}

/// The name of the user.
pub fn user_name() -> String {
    let mut buffer = [0; 257];
    let mut size = buffer.len() as u32;
    // SAFETY: the buffer is as long as said.
    match unsafe { GetUserNameW(buffer.as_mut_ptr(), &raw mut size) } {
        0 => String::new(),
        _ => from_wide(&buffer),
    }
}

/// Whether this process has the rights of an administrator.
pub fn is_admin() -> bool {
    // SAFETY: the function has no requirements.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Opens the token of this process.
pub(crate) fn token(access: u32) -> Result<HANDLE> {
    let mut token = null_mut();
    // SAFETY: the handle of the own process needs no closing.
    Code::check(unsafe { OpenProcessToken(GetCurrentProcess(), access, &raw mut token) })?;
    Ok(token)
}

/// Whether the user is an administrator whose programs run without those rights until they ask for them.
pub fn can_elevate() -> bool {
    let Ok(token) = token(TOKEN_QUERY) else {
        return false;
    };
    let mut kind: TOKEN_ELEVATION_TYPE = 0;
    let mut size = 0;
    // SAFETY: the buffer is as large as said.
    let found = unsafe {
        let found = GetTokenInformation(
            token,
            TokenElevationType,
            (&raw mut kind).cast(),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &raw mut size,
        );
        CloseHandle(token);
        found
    };
    found != 0 && kind == TokenElevationTypeLimited
}

/// Whether Windows has 64 bits. A 32-bit process has to ask.
pub fn is_windows_64bit() -> bool {
    #[cfg(target_pointer_width = "64")]
    return true;
    #[cfg(target_pointer_width = "32")]
    {
        let mut is_wow64 = 0;
        // SAFETY: the function only writes the answer, and the handle of the own process needs no closing.
        let found = unsafe {
            windows_sys::Win32::System::Threading::IsWow64Process(
                GetCurrentProcess(),
                &raw mut is_wow64,
            )
        };
        found != 0 && is_wow64 != 0
    }
}

/// While this lives, a 32-bit process sees the files of 64-bit Windows on this thread, and `System32` is that of 64-bit
/// programs.
#[derive(Debug)]
pub struct NativeFiles {
    #[cfg(target_pointer_width = "32")]
    old: Option<*mut core::ffi::c_void>,
}

impl NativeFiles {
    /// Shows these files if `is_wanted`. Nothing changes in a 64-bit process, which always sees them.
    pub fn show(is_wanted: bool) -> Result<Self> {
        #[cfg(target_pointer_width = "64")]
        let this = {
            let _ = is_wanted;
            Self {}
        };
        #[cfg(target_pointer_width = "32")]
        let this = {
            use windows_sys::Win32::Storage::FileSystem::Wow64DisableWow64FsRedirection;
            let mut old = null_mut();
            if is_wanted {
                // SAFETY: the function writes what `drop` gives back.
                Code::check(unsafe { Wow64DisableWow64FsRedirection(&raw mut old) })?;
            }
            Self {
                old: is_wanted.then_some(old),
            }
        };
        Ok(this)
    }
}

#[cfg(target_pointer_width = "32")]
impl Drop for NativeFiles {
    fn drop(&mut self) {
        use windows_sys::Win32::Storage::FileSystem::Wow64RevertWow64FsRedirection;
        if let Some(old) = self.old {
            // SAFETY: the value comes from the call that hid these files, on this thread.
            unsafe { Wow64RevertWow64FsRedirection(old) };
        }
    }
}

/// The kinds of processors that Windows runs on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Architecture {
    /// None of the others.
    Unknown,
    /// 32-bit x86.
    X86,
    /// 64-bit x86.
    X64,
    /// 32-bit Arm.
    Arm32,
    /// 64-bit Arm.
    Arm64,
}

impl Architecture {
    /// Its name in logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::X86 => "x86",
            Self::X64 => "x64",
            Self::Arm32 => "Arm32",
            Self::Arm64 => "Arm64",
        }
    }
}

/// The processor, and the kinds of programs it can run.
#[derive(Clone, Debug)]
pub struct Machine {
    /// The kind of the processor.
    pub processor: Architecture,
    /// The kinds of programs that run.
    pub supported: Vec<Architecture>,
}

impl Machine {
    /// Asks Windows.
    pub fn detect() -> Self {
        let processor = match native_machine() {
            IMAGE_FILE_MACHINE_I386 => Architecture::X86,
            IMAGE_FILE_MACHINE_AMD64 => Architecture::X64,
            IMAGE_FILE_MACHINE_ARM64 => Architecture::Arm64,
            _ => Architecture::Unknown,
        };
        let mut supported = vec![match cfg!(target_pointer_width = "64") {
            true => Architecture::X64,
            false => Architecture::X86,
        }];
        let mut add = |architecture, is_supported: bool| {
            if is_supported && !supported.contains(&architecture) {
                supported.push(architecture);
            }
        };
        add(processor, processor != Architecture::Unknown);
        add(Architecture::Arm32, runs_guest(IMAGE_FILE_MACHINE_ARMNT));
        // Not every system answers for x86, so the library that such programs need is looked for as well.
        let library = format!(r"{}\kernel32.dll", wow64_directory());
        add(
            Architecture::X86,
            runs_guest(IMAGE_FILE_MACHINE_I386) || files::file_exists(&library),
        );
        // Windows 11 on Arm runs x64 programs, but not as guests of WOW64, so `runs_guest` denies them.
        add(
            Architecture::X64,
            runs_in_user_mode(IMAGE_FILE_MACHINE_AMD64),
        );
        supported.sort_by_key(|&architecture| architecture as u8);
        Self {
            processor,
            supported,
        }
    }

    /// Whether programs of a kind run.
    pub fn supports(&self, architecture: Architecture) -> bool {
        self.supported.contains(&architecture)
    }
}

/// Finds a function that some versions of Windows do not have.
///
/// # Safety
///
/// `F` must be the type of the function.
unsafe fn kernel_function<F: Copy>(name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    // SAFETY: the library is always loaded, and the caller knows the type.
    unsafe {
        let library = GetModuleHandleW(w!("kernel32.dll"));
        GetProcAddress(library, name.as_ptr().cast())
            .map(|function| std::mem::transmute_copy::<_, F>(&function))
    }
}

/// The processor of the computer, whatever this process is made for.
fn native_machine() -> IMAGE_FILE_MACHINE {
    type Function = unsafe extern "system" fn(HANDLE, *mut u16, *mut u16) -> i32;
    let (mut process, mut native) = (0, 0);
    // SAFETY: the type is that of the function, and the handle of the own process needs no closing.
    let is_known = unsafe {
        kernel_function::<Function>(c"IsWow64Process2").is_some_and(|function| {
            function(GetCurrentProcess(), &raw mut process, &raw mut native) != 0
        })
    };
    match is_known {
        true => native,
        // Versions without the function only run on these processors.
        false if is_windows_64bit() => IMAGE_FILE_MACHINE_AMD64,
        false => IMAGE_FILE_MACHINE_I386,
    }
}

/// Whether Windows runs programs for another processor.
fn runs_guest(machine: IMAGE_FILE_MACHINE) -> bool {
    type Function = unsafe extern "system" fn(u16, *mut i32) -> i32;
    let mut supported = 0;
    // SAFETY: the type is that of the function, which only writes the answer.
    unsafe {
        kernel_function::<Function>(c"IsWow64GuestMachineSupported")
            .is_some_and(|function| function(machine, &raw mut supported) == 0 && supported != 0)
    }
}

/// Whether Windows 11 runs programs for a processor, natively or not. Older versions do not have the function.
fn runs_in_user_mode(machine: IMAGE_FILE_MACHINE) -> bool {
    type Function = unsafe extern "system" fn(u16, *mut MACHINE_ATTRIBUTES) -> i32;
    let mut attributes = 0;
    // SAFETY: the type is that of the function, which only writes the answer.
    unsafe {
        kernel_function::<Function>(c"GetMachineTypeAttributes").is_some_and(|function| {
            function(machine, &raw mut attributes) == 0 && attributes & UserEnabled != 0
        })
    }
}

/// The version of Windows.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Version {
    /// The first number.
    pub major: u32,
    /// The second number.
    pub minor: u32,
    /// The build.
    pub build: u32,
    /// The service pack, as `major << 8 | minor`.
    pub service_pack: u16,
    /// 1 for a workstation, 2 for a domain controller, 3 for a server.
    pub product_type: u8,
    /// The parts of Windows that are installed.
    pub suite: u16,
}

impl Version {
    /// Asks Windows. `GetVersionEx` answers what the manifest of the program allows, which this does not depend on.
    pub fn detect() -> Self {
        let mut info = OSVERSIONINFOEXW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOEXW>() as u32,
            ..Default::default()
        };
        // SAFETY: the function has this type on every version of Windows.
        unsafe {
            let library = GetModuleHandleW(w!("ntdll.dll"));
            if let Some(function) = GetProcAddress(library, c"RtlGetVersion".as_ptr().cast()) {
                let function: unsafe extern "system" fn(*mut OSVERSIONINFOEXW) -> i32 =
                    std::mem::transmute(function);
                function(&raw mut info);
            }
        }
        Self {
            major: info.dwMajorVersion,
            minor: info.dwMinorVersion,
            build: info.dwBuildNumber & 0xffff,
            service_pack: info.wServicePackMajor << 8 | info.wServicePackMinor,
            product_type: info.wProductType,
            suite: info.wSuiteMask,
        }
    }

    /// Whether it is this version or a later one.
    pub fn is_at_least(self, major: u32, minor: u32, build: u32) -> bool {
        (self.major, self.minor, self.build) >= (major, minor, build)
    }
}

/// Whether Windows protects a file, so that installers cannot replace it.
pub fn is_protected_file(path: &str) -> bool {
    type Function = unsafe extern "system" fn(HANDLE, *const u16) -> i32;
    let library = wide_zero(format!(r"{}\sfc.dll", system_directory()));
    // SAFETY: the function has this type on every version of Windows. The library stays loaded on purpose.
    unsafe {
        let library = LoadLibraryW(library.as_ptr());
        if library.is_null() {
            return false;
        }
        let Some(function) = GetProcAddress(library, c"SfcIsFileProtected".as_ptr().cast()) else {
            return false;
        };
        let function: Function = std::mem::transmute(function);
        function(null_mut(), wide_zero(path).as_ptr()) != 0
    }
}

/// A date and time.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "each field is the part of its name")]
pub struct Time {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millisecond: u16,
}

impl From<SYSTEMTIME> for Time {
    fn from(time: SYSTEMTIME) -> Self {
        Self {
            year: time.wYear,
            month: time.wMonth,
            day_of_week: time.wDayOfWeek,
            day: time.wDay,
            hour: time.wHour,
            minute: time.wMinute,
            second: time.wSecond,
            millisecond: time.wMilliseconds,
        }
    }
}

impl Time {
    /// The time here and now.
    pub fn now() -> Self {
        let mut time = SYSTEMTIME::default();
        // SAFETY: the function only writes the time.
        unsafe { GetLocalTime(&raw mut time) };
        time.into()
    }

    /// Turns units of 100 ns since 1601 into a date, or returns `None` for a number that is none.
    pub fn from_ticks(ticks: u64) -> Option<Self> {
        let mut time = SYSTEMTIME::default();
        // SAFETY: the function only reads and writes these two.
        let found =
            unsafe { FileTimeToSystemTime(&raw const *&files::file_time(ticks), &raw mut time) };
        (found != 0).then(|| time.into())
    }

    /// The parts in the order of the structure of Windows.
    pub fn parts(self) -> [u16; 8] {
        [
            self.year,
            self.month,
            self.day_of_week,
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.millisecond,
        ]
    }

    /// The units of 100 ns since 1601.
    pub fn ticks(self) -> Option<u64> {
        let [
            year,
            month,
            day_of_week,
            day,
            hour,
            minute,
            second,
            millisecond,
        ] = self.parts();
        let time = SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDayOfWeek: day_of_week,
            wDay: day,
            wHour: hour,
            wMinute: minute,
            wSecond: second,
            wMilliseconds: millisecond,
        };
        let mut ticks = FILETIME::default();
        // SAFETY: the function only reads and writes these two.
        let found = unsafe { SystemTimeToFileTime(&raw const time, &raw mut ticks) };
        (found != 0).then(|| files::ticks(ticks))
    }
}

/// The time now, in units of 100 ns since 1601, in UTC.
pub fn ticks_now() -> u64 {
    let mut time = FILETIME::default();
    // SAFETY: the function only writes the time.
    unsafe { GetSystemTimeAsFileTime(&raw mut time) };
    files::ticks(time)
}

/// Turns a time of the zone of the computer into UTC.
pub fn local_to_utc(ticks: u64) -> u64 {
    use windows_sys::Win32::Storage::FileSystem::LocalFileTimeToFileTime;
    let mut time = FILETIME::default();
    // SAFETY: the function only reads and writes these two.
    unsafe { LocalFileTimeToFileTime(&raw const *&files::file_time(ticks), &raw mut time) };
    files::ticks(time)
}

/// Turns a time in UTC into one of the zone of the computer.
pub fn utc_to_local(ticks: u64) -> u64 {
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    let mut time = FILETIME::default();
    // SAFETY: the function only reads and writes these two.
    unsafe { FileTimeToLocalFileTime(&raw const *&files::file_time(ticks), &raw mut time) };
    files::ticks(time)
}

/// Tells all programs that the environment variables changed.
pub fn refresh_environment() {
    let mut result = 0;
    // SAFETY: the text ends with a zero, and the function returns only when no program needs it any more.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            w!("Environment") as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &raw mut result,
        );
    }
}

/// Restarts the computer.
pub fn restart() -> Result<()> {
    let token = token(TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY)?;
    let mut privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Attributes: SE_PRIVILEGE_ENABLED,
            ..Default::default()
        }],
    };
    // SAFETY: the structure has room for the one privilege it says it has.
    unsafe {
        LookupPrivilegeValueW(
            null(),
            w!("SeShutdownPrivilege"),
            &raw mut privileges.Privileges[0].Luid,
        );
        AdjustTokenPrivileges(token, 0, &raw const privileges, 0, null_mut(), null_mut());
        // The function also succeeds when the user does not have the privilege.
        let error = GetLastError();
        CloseHandle(token);
        if error != ERROR_SUCCESS {
            return Err(Code(error));
        }
        Code::check(ExitWindowsEx(EWX_REBOOT, 0))
    }
}

/// Something of how the user's country writes, or `default`.
fn locale_text(kind: u32, default: &str) -> String {
    let mut buffer = [0; 128];
    // SAFETY: the buffer is as long as said.
    let length = unsafe {
        GetLocaleInfoW(
            LOCALE_USER_DEFAULT,
            kind,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    match length {
        1.. => from_wide(&buffer[..length as usize - 1]),
        _ => default.to_owned(),
    }
}

/// The texts between groups of digits, and before the digits after the point.
pub fn number_separators() -> (String, String) {
    (
        locale_text(LOCALE_STHOUSAND, ","),
        locale_text(LOCALE_SDECIMAL, "."),
    )
}

/// How numbers are written.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "each field is what its name says")]
pub struct NumberStyle {
    pub decimal: String,
    pub thousand: String,
    pub currency: String,
    /// The number of Windows for where the sign of the currency goes.
    pub currency_format: u32,
    /// The same for negative amounts.
    pub negative_currency_format: u32,
    pub currency_decimals: u32,
}

/// How the user's country writes numbers.
pub fn number_style() -> NumberStyle {
    let (thousand, decimal) = number_separators();
    let number = |kind, default| locale_text(kind, "").parse().unwrap_or(default);
    NumberStyle {
        decimal,
        thousand,
        currency: locale_text(LOCALE_SCURRENCY, ""),
        currency_format: number(LOCALE_ICURRENCY, 0),
        negative_currency_format: number(LOCALE_INEGCURR, 0),
        currency_decimals: number(LOCALE_ICURRDIGITS, 0),
    }
}

/// How dates and times are written, in the formats of Delphi.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "each field is what its name says")]
pub struct DateStyle {
    pub date_separator: String,
    pub time_separator: String,
    pub short_date: String,
    pub long_date: String,
    pub short_time: String,
    pub long_time: String,
    pub am: String,
    pub pm: String,
    pub short_months: Vec<String>,
    pub long_months: Vec<String>,
    /// The first is Sunday.
    pub short_days: Vec<String>,
    /// The first is Sunday.
    pub long_days: Vec<String>,
}

/// Turns the time format of Windows into the short and the long one of Delphi.
fn time_formats(format: &str) -> (String, String) {
    let mut long = String::new();
    let mut quoted = false;
    let mut characters = format.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\'' => {
                quoted = !quoted;
                long.push(character);
            }
            't' if !quoted => {
                while characters.next_if_eq(&'t').is_some() {}
                long.push_str("AMPM");
            }
            'H' if !quoted => long.push('h'),
            character => long.push(character),
        }
    }
    let short = [":ss", ":s", ".ss", ".s"]
        .iter()
        .find(|seconds| long.contains(**seconds))
        .map_or_else(|| long.clone(), |seconds| long.replacen(seconds, "", 1));
    (short, long)
}

/// How the user's country writes dates and times.
pub fn date_style() -> DateStyle {
    let names = |first: u32, order: &[u32]| {
        order
            .iter()
            .map(|index| locale_text(first + index, ""))
            .collect()
    };
    const MONTHS: [u32; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    // Windows starts with Monday.
    const DAYS: [u32; 7] = [6, 0, 1, 2, 3, 4, 5];
    let date_separator = locale_text(LOCALE_SDATE, "/");
    let time_separator = locale_text(LOCALE_STIME, ":");
    let (short_time, long_time) = time_formats(&locale_text(LOCALE_STIMEFORMAT, "HH:mm:ss"));
    DateStyle {
        date_separator,
        time_separator,
        short_date: locale_text(LOCALE_SSHORTDATE, "M/d/yyyy"),
        long_date: locale_text(LOCALE_SLONGDATE, "dddd, MMMM d, yyyy"),
        short_time,
        long_time,
        am: locale_text(LOCALE_S1159, "AM"),
        pm: locale_text(LOCALE_S2359, "PM"),
        short_months: names(LOCALE_SABBREVMONTHNAME1, &MONTHS),
        long_months: names(LOCALE_SMONTHNAME1, &MONTHS),
        short_days: names(LOCALE_SABBREVDAYNAME1, &DAYS),
        long_days: names(LOCALE_SDAYNAME1, &DAYS),
    }
}

/// Turns bytes in the code page of consoles into that of windows.
pub fn oem_to_ansi(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0; text.len()];
    // SAFETY: both buffers are as long as said.
    unsafe { OemToCharBuffA(text.as_ptr(), out.as_mut_ptr(), text.len() as u32) };
    out
}

/// Turns bytes in the code page of windows into that of consoles.
pub fn ansi_to_oem(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0; text.len()];
    // SAFETY: both buffers are as long as said.
    unsafe { CharToOemBuffA(text.as_ptr(), out.as_mut_ptr(), text.len() as u32) };
    out
}

/// The number of the language in which Windows shows its texts.
pub fn ui_language() -> u16 {
    // SAFETY: the function has no conditions.
    unsafe { GetUserDefaultUILanguage() }
}

/// Whether the user wants programs to be dark.
pub fn is_dark() -> bool {
    Key::open(
        View::Default,
        Root::CURRENT_USER,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        Access::Read,
    )
    .is_ok_and(|key| key.dword("AppsUseLightTheme") == Some(0))
}

/// Whether the user wants colors with a high contrast.
pub fn has_high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is as large as it says.
    let found = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        )
    };
    found != 0 && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// The size of a scroll bar that lies.
pub fn scroll_bar_size() -> i32 {
    // SAFETY: the function has no conditions.
    unsafe { GetSystemMetrics(SM_CYVSCROLL) }
}

/// The part of the main screen that windows can use: its left and top edge, and its size.
pub fn work_area() -> [i32; 4] {
    let mut area = RECT::default();
    // SAFETY: the structure is the one that the function fills.
    unsafe {
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) == 0 {
            area.right = GetSystemMetrics(SM_CXSCREEN);
            area.bottom = GetSystemMetrics(SM_CYSCREEN);
        }
    }
    [
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
    ]
}

/// How much wider and higher a window is than its inside.
pub fn frame_size(is_resizable: bool, is_dialog: bool) -> (i32, i32) {
    let style = WS_CAPTION
        | WS_SYSMENU
        | match is_resizable {
            true => WS_THICKFRAME,
            false => 0,
        };
    let extended = match is_dialog {
        true => WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE,
        false => WS_EX_WINDOWEDGE,
    };
    let mut area = RECT::default();
    // SAFETY: the structure is the one that the function changes.
    unsafe { AdjustWindowRectEx(&raw mut area, style, 0, extended) };
    (area.right - area.left, area.bottom - area.top)
}

/// Whether there is a font of this name.
pub fn font_exists(name: &str) -> bool {
    unsafe extern "system" fn found(
        _: *const LOGFONTW,
        _: *const TEXTMETRICW,
        _: u32,
        found: LPARAM,
    ) -> i32 {
        // SAFETY: the number is the address of the variable below.
        unsafe { *(found as *mut bool) = true };
        0
    }
    let mut result = false;
    // SAFETY: the text ends with a zero, and the variable lives until the function returns.
    unsafe {
        let screen = GetDC(null_mut());
        EnumFontsW(
            screen,
            wide_zero(name).as_ptr(),
            Some(found),
            (&raw mut result) as LPARAM,
        );
        ReleaseDC(null_mut(), screen);
    }
    result
}

/// A random number from 0 to `range` - 1.
pub fn random_below(range: u32) -> Result<u32> {
    let mut bytes = [0; 4];
    // SAFETY: there is room for as many bytes as said.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    match status {
        0 => Ok(((u64::from(u32::from_le_bytes(bytes)) * u64::from(range)) >> 32) as u32),
        status => Err(Code(status as u32)),
    }
}

/// Makes the sound for a message.
pub fn beep() {
    // SAFETY: the function has no conditions.
    unsafe { MessageBeep(0) };
}

/// Whether a process follows the links that programs with fewer rights made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RedirectionGuard(pub u32);

impl RedirectionGuard {
    /// It does not follow them.
    pub const ENFORCE: Self = Self(1);

    /// The setting of this process.
    pub fn current() -> Result<Self> {
        let mut flags = 0;
        // SAFETY: there is room for the flags.
        Code::check(unsafe {
            GetProcessMitigationPolicy(
                GetCurrentProcess(),
                ProcessRedirectionTrustPolicy,
                (&raw mut flags).cast(),
                size_of::<u32>(),
            )
        })?;
        Ok(Self(flags))
    }

    /// Changes the setting of this process, which keeps it to its end.
    pub fn activate(self) -> Result<()> {
        // SAFETY: the flags are as large as said.
        Code::check(unsafe {
            SetProcessMitigationPolicy(
                ProcessRedirectionTrustPolicy,
                (&raw const self.0).cast(),
                size_of::<u32>(),
            )
        })
    }

    /// Its name in logs.
    pub fn name(self) -> String {
        match self.0 {
            0 => "Disabled".to_owned(),
            1 => "Enforce".to_owned(),
            2 => "Audit".to_owned(),
            flags => format!("Unknown ({flags})"),
        }
    }
}

/// The control word of the old floating-point unit, which 64-bit code does not use, but which libraries can.
pub fn x87_control_word() -> u16 {
    let mut word = 0_u16;
    // SAFETY: the instruction only writes the 2 bytes.
    unsafe { std::arch::asm!("fnstcw [{}]", in(reg) &raw mut word, options(nostack)) };
    word
}

/// Sets what [`x87_control_word`] returns. No code of the program itself depends on it.
pub fn set_x87_control_word(word: u16) {
    // SAFETY: the instructions only read the 2 bytes, and forget the exceptions of before.
    unsafe {
        std::arch::asm!("fnclex", "fldcw [{}]", in(reg) &raw const word, options(nostack, readonly));
    }
}
