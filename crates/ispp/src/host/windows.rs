// Portions ported from Inno Setup (Shared.CommonFunc.pas), and altered. See THIRD_PARTY_NOTICES.md.
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! The Win32 calls that [`super::StdHost`] needs on Windows.

use std::{
    ffi::{OsString, c_void},
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    ptr::{null, null_mut},
};

use super::{Detached, ExecError, ExecProcess, ExecRequest, PollExit, RegValue, RegView, Running};
use crate::path;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn WideCharToMultiByte(
        cp: u32,
        flags: u32,
        s: *const u16,
        n: i32,
        out: *mut u8,
        m: i32,
        def: *const u8,
        used: *mut i32,
    ) -> i32;
    fn MultiByteToWideChar(cp: u32, flags: u32, s: *const u8, n: i32, out: *mut u16, m: i32)
    -> i32;
    fn SetHandleInformation(h: RawHandle, mask: u32, flags: u32) -> i32;
    fn CreateProcessW(
        app: *const u16,
        cmd: *mut u16,
        pa: *const c_void,
        ta: *const c_void,
        inherit: i32,
        flags: u32,
        env: *const c_void,
        dir: *const u16,
        si: *const StartupInfo,
        pi: *mut ProcessInformation,
    ) -> i32;
    fn WaitForSingleObject(h: RawHandle, ms: u32) -> u32;
    fn GetExitCodeProcess(h: RawHandle, code: *mut u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(root: isize, key: *const u16, opt: u32, sam: u32, out: *mut isize) -> i32;
    fn RegQueryValueExW(
        key: isize,
        name: *const u16,
        res: *mut u32,
        typ: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetFolderPathW(wnd: isize, id: i32, token: isize, flags: u32, out: *mut u16) -> i32;
}

#[repr(C)]
struct StartupInfo {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    pos: [u32; 7],
    flags: u32,
    show: u16,
    reserved2: u16,
    reserved3: *mut u8,
    stdin: RawHandle,
    stdout: RawHandle,
    stderr: RawHandle,
}

#[repr(C)]
struct ProcessInformation {
    process: RawHandle,
    thread: RawHandle,
    pid: u32,
    tid: u32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn until_nul(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    OsString::from_wide(&w[..n]).to_string_lossy().into_owned()
}

pub(super) fn system_dir() -> Option<String> {
    let mut buf = [0u16; 260];
    // SAFETY: The length of the buffer is passed along with the pointer.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| until_nul(&buf))
}

pub(super) fn documents_dir() -> Option<String> {
    const CSIDL_PERSONAL: i32 = 5;
    let mut buf = [0u16; 260];
    // SAFETY: The function requires a buffer of MAX_PATH characters, which this is.
    let hr = unsafe { SHGetFolderPathW(0, CSIDL_PERSONAL, 0, 0, buf.as_mut_ptr()) };
    (hr == 0).then(|| until_nul(&buf)).filter(|s| !s.is_empty())
}

pub(super) fn encode_ansi(s: &str) -> Vec<u8> {
    let w: Vec<u16> = s.encode_utf16().collect();
    let Ok(n) = i32::try_from(w.len()) else {
        return super::encode_cp1252(s);
    };
    if n == 0 {
        return Vec::new();
    }
    // SAFETY: The first call only gets the length; the second writes to a buffer of exactly that length.
    unsafe {
        let m = WideCharToMultiByte(0, 0, w.as_ptr(), n, null_mut(), 0, null(), null_mut());
        let mut out = vec![0u8; m.max(0) as usize];
        WideCharToMultiByte(0, 0, w.as_ptr(), n, out.as_mut_ptr(), m, null(), null_mut());
        out
    }
}

pub(super) fn decode_ansi(data: &[u8]) -> String {
    let Ok(n) = i32::try_from(data.len()) else {
        return super::decode_cp1252(data);
    };
    if n == 0 {
        return String::new();
    }
    // SAFETY: As in encode_ansi.
    unsafe {
        let m = MultiByteToWideChar(0, 0, data.as_ptr(), n, null_mut(), 0);
        let mut out = vec![0u16; m.max(0) as usize];
        MultiByteToWideChar(0, 0, data.as_ptr(), n, out.as_mut_ptr(), m);
        String::from_utf16_lossy(&out)
    }
}

pub(super) fn read_registry(
    root: u32,
    view: RegView,
    key: &str,
    name: &str,
) -> Result<Option<RegValue>, String> {
    let sam = 1 | match view {
        RegView::Default => 0,
        RegView::Bits32 => 0x200,
        RegView::Bits64 => 0x100,
    };
    // As with TRegistry, a leading backslash is not part of the key name
    let key = wide(key.strip_prefix('\\').unwrap_or(key));
    let name = wide(name);
    // Predefined key handles are sign-extended from 32 bits
    let root = root as i32 as isize;
    // SAFETY: The strings end with NUL. The size of the data buffer is passed along with its pointer.
    unsafe {
        let mut h = 0;
        if RegOpenKeyExW(root, key.as_ptr(), 0, sam, &mut h) != 0 {
            return Ok(None);
        }
        let (mut typ, mut size) = (0u32, 0u32);
        let mut data = Vec::new();
        let ok = loop {
            let p = if data.is_empty() {
                null_mut()
            } else {
                data.as_mut_ptr()
            };
            let r = RegQueryValueExW(h, name.as_ptr(), null_mut(), &mut typ, p, &mut size);
            const ERROR_MORE_DATA: i32 = 234;
            if (r == 0 && size as usize > data.len()) || r == ERROR_MORE_DATA {
                data.resize(size as usize, 0);
                continue;
            }
            break r == 0;
        };
        RegCloseKey(h);
        if !ok {
            return Ok(None);
        }
        data.truncate(size as usize);
        Ok(match (typ, data.len()) {
            (1 | 2, _) => {
                let w: Vec<u16> = data
                    .as_chunks()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .collect();
                Some(RegValue::Str(until_nul(&w)))
            }
            (4, 4) => data[..]
                .try_into()
                .ok()
                .map(|b| RegValue::Int(i32::from_le_bytes(b).into())),
            (11, 8) => data[..]
                .try_into()
                .ok()
                .map(|b| RegValue::Int(i64::from_le_bytes(b))),
            _ => None,
        })
    }
}

struct Process(OwnedHandle);

impl PollExit for Process {
    fn poll_exit(&mut self) -> io::Result<Option<i32>> {
        let h = self.0.as_raw_handle();
        // SAFETY: self owns the handle, so it is valid during the call.
        unsafe {
            match WaitForSingleObject(h, 0) {
                0 => {
                    let mut code = 0;
                    Ok(Some(if GetExitCodeProcess(h, &mut code) == 0 {
                        -1
                    } else {
                        code as i32
                    }))
                }
                258 => Ok(None),
                _ => Err(io::Error::other("Exec: WaitForSingleObject failed")),
            }
        }
    }
}

pub(super) fn exec(r: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError> {
    let os = |e: io::Error| ExecError::Code(e.raw_os_error().unwrap_or(-1));
    let mut dir = r.working_dir.clone();
    let cmd = if r.filename == ">" {
        r.params.clone()
    } else {
        let mut cmd = if r.filename.starts_with('"') {
            r.filename.clone()
        } else {
            format!("\"{}\"", r.filename)
        };
        if !r.params.is_empty() {
            cmd = format!("{cmd} {}", r.params);
        }
        let ext = path::extract_ext(&r.filename);
        if ext.eq_ignore_ascii_case(".bat") || ext.eq_ignore_ascii_case(".cmd") {
            let sys = path::add_backslash(&system_dir().unwrap_or_default());
            cmd = format!("\"{sys}cmd.exe\" /C \"{cmd}\"");
        }
        if dir.is_empty() {
            dir = path::extract_dir(&r.filename).to_owned();
        }
        cmd
    };
    const STARTF_USESHOWWINDOW: u32 = 1;
    const STARTF_USESTDHANDLES: u32 = 0x100;
    const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut si = StartupInfo {
        cb: size_of::<StartupInfo>() as u32,
        reserved: null_mut(),
        desktop: null_mut(),
        title: null_mut(),
        pos: [0; 7],
        flags: STARTF_USESHOWWINDOW,
        show: r.show_cmd,
        reserved2: 0,
        reserved3: null_mut(),
        stdin: null_mut(),
        stdout: null_mut(),
        stderr: null_mut(),
    };
    let mut flags = CREATE_DEFAULT_ERROR_MODE;
    let mut handles = None;
    if r.wait {
        let (reader, writer) = io::pipe().map_err(os)?;
        let nul = std::fs::File::open("NUL").map_err(os)?;
        for h in [writer.as_raw_handle(), nul.as_raw_handle()] {
            // SAFETY: Both handles are valid; 1 is HANDLE_FLAG_INHERIT.
            if unsafe { SetHandleInformation(h, 1, 1) } == 0 {
                return Err(os(io::Error::last_os_error()));
            }
        }
        si.flags |= STARTF_USESTDHANDLES;
        (si.stdin, si.stdout, si.stderr) = (
            nul.as_raw_handle(),
            writer.as_raw_handle(),
            writer.as_raw_handle(),
        );
        flags |= CREATE_NO_WINDOW;
        handles = Some((reader, writer, nul));
    }
    let mut cmd = wide(&cmd);
    let dir_w = wide(&dir);
    let dir_p = if dir.is_empty() {
        null()
    } else {
        dir_w.as_ptr()
    };
    let mut pi = ProcessInformation {
        process: null_mut(),
        thread: null_mut(),
        pid: 0,
        tid: 0,
    };
    // SAFETY: All pointers are valid during the call and the command line buffer is writable. On success,
    // we own the two returned handles.
    let process = unsafe {
        let ok = CreateProcessW(
            null(),
            cmd.as_mut_ptr(),
            null(),
            null(),
            i32::from(r.wait),
            flags,
            null(),
            dir_p,
            &si,
            &mut pi,
        );
        if ok == 0 {
            return Err(os(io::Error::last_os_error()));
        }
        drop(OwnedHandle::from_raw_handle(pi.thread));
        OwnedHandle::from_raw_handle(pi.process)
    };
    Ok(match handles {
        Some((reader, writer, nul)) => {
            drop((writer, nul));
            Box::new(Running::new(reader, Process(process)))
        }
        None => Box::new(Detached),
    })
}
