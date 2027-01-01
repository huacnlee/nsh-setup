// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Libraries of other programs, and calls of functions whose parameters are only known at run time.

use std::{ffi::c_void, ptr::null_mut};

use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::{
        Diagnostics::Debug::{FlushInstructionCache, SEM_NOOPENFILEERRORBOX, SetErrorMode},
        LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW},
        Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc,
            VirtualProtect,
        },
        Threading::GetCurrentProcess,
    },
};

use crate::{
    error::{Code, Result},
    text::wide_zero,
};

/// The handle of a loaded library.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Library(pub isize);

/// The address of a function in a library.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Function(usize);

/// Loads a library. `altered` lets it find other libraries in its directory.
pub fn load_with_messages(path: &str, altered: bool) -> Result<Library> {
    let flags = if altered {
        LOAD_WITH_ALTERED_SEARCH_PATH
    } else {
        0
    };
    // SAFETY: the path ends with a zero.
    let library = unsafe { LoadLibraryExW(wide_zero(path).as_ptr(), null_mut(), flags) };
    match library.is_null() {
        true => Err(Code::last()),
        false => Ok(Library(library as isize)),
    }
}

/// Like [`load_with_messages`], but Windows shows no message when a file is missing.
pub fn load(path: &str, altered: bool) -> Result<Library> {
    // SAFETY: the functions have no conditions.
    unsafe {
        let mode = SetErrorMode(SEM_NOOPENFILEERRORBOX);
        SetErrorMode(mode | SEM_NOOPENFILEERRORBOX);
        let library = load_with_messages(path, altered);
        SetErrorMode(mode);
        library
    }
}

impl Function {
    /// A function of this program.
    pub(crate) fn at(address: usize) -> Self {
        Self(address)
    }

    pub(crate) fn address(self) -> usize {
        self.0
    }

    /// The method of an object, by its place in the table of methods.
    ///
    /// # Safety
    /// `object` must be an interface with so many methods.
    pub unsafe fn method(object: *mut c_void, index: usize) -> Self {
        // SAFETY: an interface starts with the address of its table.
        Self(unsafe { *(*object.cast::<*const usize>()).add(index) })
    }
}

/// Finds a function of a library.
pub fn function(library: Library, name: &str) -> Result<Function> {
    let name: Vec<u8> = name.bytes().chain([0]).collect();
    // SAFETY: the name ends with a zero, and Windows checks the handle.
    unsafe { GetProcAddress(library.0 as *mut c_void, name.as_ptr()) }
        .map(|function| Function(function as usize))
        .ok_or_else(Code::last)
}

/// Lets go of a library.
///
/// # Safety
/// Nothing may use the library afterwards, unless something else has loaded it too.
pub unsafe fn free(library: Library) -> bool {
    // SAFETY: as the caller says.
    unsafe { FreeLibrary(library.0 as *mut c_void) != 0 }
}

/// What a function left in the registers for results.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Returned {
    /// The register for whole numbers and addresses.
    pub integer: u64,
    /// The bits of the register for floating-point numbers. A `Single` is in the lower half.
    pub real: u64,
}

/// Calls a function. Each argument is one place of 8 bytes, whatever its type is.
///
/// The first four go into both kinds of registers, so that it does not matter which one the function reads.
///
/// # Safety
/// The function must take these arguments.
#[cfg(target_arch = "x86_64")]
pub unsafe fn call(function: Function, arguments: &[u64]) -> Returned {
    let mut returned = Returned::default();
    // SAFETY: the pointers are valid for the call, and the function takes the arguments, as the caller says.
    unsafe {
        call_raw(
            function.0,
            arguments.as_ptr(),
            arguments.len(),
            &raw mut returned,
        )
    };
    returned
}

/// Calls a function with the convention of Windows. Each argument is one place of 4 bytes, and so is the result.
///
/// # Safety
/// The function must take these arguments.
#[cfg(target_arch = "x86")]
pub unsafe fn call(function: Function, arguments: &[u64]) -> Returned {
    let stack: Vec<u32> = arguments.iter().map(|&place| place as u32).collect();
    // SAFETY: as the caller says.
    let returned = unsafe { call_with(function, [0; 3], &stack, Real::None) };
    Returned {
        // EDX means nothing for results of 4 bytes.
        integer: returned.integer & 0xffff_ffff,
        real: 0,
    }
}

/// What a function leaves on the stack for floating-point numbers, in a 32-bit process.
#[cfg(target_arch = "x86")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Real {
    /// Nothing.
    None,
    /// A number. [`Returned::real`] has it as a `Double`.
    Number,
    /// A `Currency`, which is a whole number there. [`Returned::real`] has it.
    Currency,
}

/// Calls a function. `registers` are EAX, EDX and ECX, and `stack` starts at the lowest address.
///
/// # Safety
/// The function must take these arguments, and leave what `real` says.
#[cfg(target_arch = "x86")]
pub unsafe fn call_with(
    function: Function,
    registers: [u32; 3],
    stack: &[u32],
    real: Real,
) -> Returned {
    let mut returned = Returned::default();
    // SAFETY: the pointers are valid for the call, and the function takes the arguments, as the caller says.
    unsafe {
        call_raw(
            function.0,
            registers.as_ptr(),
            stack.as_ptr(),
            stack.len(),
            real,
            &raw mut returned,
        )
    };
    returned
}

/// Copies the arguments onto the stack and into the registers. It does not matter who takes them from the stack.
#[cfg(target_arch = "x86")]
#[unsafe(naked)]
unsafe extern "C" fn call_raw(
    function: usize,
    registers: *const u32,
    stack: *const u32,
    count: usize,
    real: Real,
    returned: *mut Returned,
) {
    std::arch::naked_asm!(
        "push ebp",
        "mov ebp, esp",
        "push ebx",
        "push esi",
        "push edi",
        "mov esi, [ebp + 16]",
        "mov ecx, [ebp + 20]",
        "lea eax, [ecx * 4]",
        "sub esp, eax",
        "and esp, -16",
        "mov edi, esp",
        "cld",
        "rep movsd",
        "mov ebx, [ebp + 12]",
        "mov eax, [ebx]",
        "mov edx, [ebx + 4]",
        "mov ecx, [ebx + 8]",
        "call dword ptr [ebp + 8]",
        "lea esp, [ebp - 12]",
        "mov ebx, [ebp + 28]",
        "mov [ebx], eax",
        "mov [ebx + 4], edx",
        "mov ecx, [ebp + 24]",
        "cmp ecx, 1",
        "jb 3f",
        "ja 2f",
        "fstp qword ptr [ebx + 8]",
        "jmp 3f",
        "2:",
        "fistp qword ptr [ebx + 8]",
        "3:",
        "pop edi",
        "pop esi",
        "pop ebx",
        "pop ebp",
        "ret",
    )
}

/// Copies the arguments onto the stack and into the registers.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "system" fn call_raw(
    function: usize,
    arguments: *const u64,
    count: usize,
    returned: *mut Returned,
) {
    std::arch::naked_asm!(
        "push rbp",
        "push rbx",
        "push rsi",
        "push rdi",
        "mov rbp, rsp",
        "mov rax, rcx",
        "mov rsi, rdx",
        "mov rbx, r9",
        // Room for at least four arguments. The stack stays aligned to 16 bytes.
        "mov rcx, 4",
        "cmp r8, rcx",
        "cmova rcx, r8",
        "lea rcx, [rcx * 8 + 15]",
        "and rcx, -16",
        "sub rsp, 8",
        "sub rsp, rcx",
        "mov rdi, rsp",
        "mov rcx, r8",
        "cld",
        "rep movsq",
        "mov rcx, [rsp]",
        "mov rdx, [rsp + 8]",
        "mov r8, [rsp + 16]",
        "mov r9, [rsp + 24]",
        "movq xmm0, rcx",
        "movq xmm1, rdx",
        "movq xmm2, r8",
        "movq xmm3, r9",
        "call rax",
        "mov [rbx], rax",
        "movq [rbx + 8], xmm0",
        "mov rsp, rbp",
        "pop rdi",
        "pop rsi",
        "pop rbx",
        "pop rbp",
        "ret",
    )
}

/// The arguments of a call from outside.
#[cfg(target_arch = "x86")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Incoming {
    /// What is on the stack, from the lowest address.
    pub stack: *const u32,
    /// EDX and ECX.
    pub registers: *const u32,
}

/// The arguments of a call from outside.
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Incoming {
    places: *const u64,
    reals: *const u64,
}

#[cfg(target_arch = "x86_64")]
impl Incoming {
    /// An argument that is a whole number or an address.
    ///
    /// # Safety
    /// The caller must have passed so many arguments.
    pub unsafe fn integer(self, index: usize) -> u64 {
        // SAFETY: as the caller says.
        unsafe { *self.places.add(index) }
    }

    /// The bits of an argument that is a floating-point number.
    ///
    /// # Safety
    /// The caller must have passed so many arguments.
    pub unsafe fn real(self, index: usize) -> u64 {
        // SAFETY: as the caller says. The first four came in registers.
        unsafe {
            match index < 4 {
                true => *self.reals.add(index),
                false => *self.places.add(index),
            }
        }
    }
}

/// What handles the calls of a callback. It gets the number that the callback was made with.
pub type Handler = extern "system" fn(context: usize, arguments: Incoming) -> Returned;

/// Makes a function that other programs can call. Returns its address, which stays valid until the program ends.
///
/// The function takes `places` of 4 bytes from the stack, and leaves there what `real` says.
#[cfg(target_arch = "x86")]
pub fn create_callback(
    handler: Handler,
    context: usize,
    places: usize,
    real: Real,
) -> Result<usize> {
    let common: unsafe extern "C" fn() = enter;
    let mut code = Vec::new();
    for value in [context, handler as usize, real as usize, places * 4] {
        // push value
        code.push(0x68);
        code.extend((value as u32).to_le_bytes());
    }
    // mov eax, enter
    code.push(0xb8);
    code.extend((common as usize as u32).to_le_bytes());
    // jmp eax
    code.extend([0xff, 0xe0]);
    new_code(&code)
}

/// Makes a function that other programs can call. Returns its address, which stays valid until the program ends.
#[cfg(target_arch = "x86_64")]
pub fn create_callback(handler: Handler, context: usize) -> Result<usize> {
    let common: unsafe extern "system" fn() = enter;
    let mut code = Vec::new();
    // mov r10, context
    code.extend([0x49, 0xba]);
    code.extend((context as u64).to_le_bytes());
    // mov r11, handler
    code.extend([0x49, 0xbb]);
    code.extend((handler as usize as u64).to_le_bytes());
    // mov rax, enter
    code.extend([0x48, 0xb8]);
    code.extend((common as usize as u64).to_le_bytes());
    // jmp rax
    code.extend([0xff, 0xe0]);
    new_code(&code)
}

/// Puts instructions into memory of their own.
fn new_code(code: &[u8]) -> Result<usize> {
    // SAFETY: the new memory is larger than the code.
    unsafe {
        let memory = VirtualAlloc(
            std::ptr::null(),
            code.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if memory.is_null() {
            return Err(Code::last());
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), memory.cast(), code.len());
        let mut old = 0;
        Code::check(VirtualProtect(
            memory,
            code.len(),
            PAGE_EXECUTE_READ,
            &raw mut old,
        ))?;
        FlushInstructionCache(GetCurrentProcess(), memory, code.len());
        Ok(memory as usize)
    }
}

/// Runs the handler of a callback.
#[cfg(target_arch = "x86")]
extern "system" fn dispatch(
    handler: Handler,
    context: usize,
    stack: *const u32,
    registers: *const u32,
    returned: *mut Returned,
) {
    let result = handler(context, Incoming { stack, registers });
    // SAFETY: `enter` has room for it.
    unsafe { returned.write_unaligned(result) };
}

/// Calls the handler, and returns what it returns. The function of the callback has pushed four values: the context, the
/// handler, the kind of the result, and the size of the arguments on the stack.
#[cfg(target_arch = "x86")]
#[unsafe(naked)]
unsafe extern "C" fn enter() {
    std::arch::naked_asm!(
        "push ebp",
        "mov ebp, esp",
        // The result, and the registers after it
        "sub esp, 24",
        "mov [ebp - 8], edx",
        "mov [ebp - 4], ecx",
        "lea eax, [ebp - 24]",
        "push eax",
        "lea eax, [ebp - 8]",
        "push eax",
        "lea eax, [ebp + 24]",
        "push eax",
        "push dword ptr [ebp + 16]",
        "push dword ptr [ebp + 12]",
        "call {dispatch}",
        "mov eax, [ebp + 8]",
        "cmp eax, 1",
        "jb 3f",
        "ja 2f",
        "fld qword ptr [ebp - 16]",
        "jmp 3f",
        "2:",
        "fild qword ptr [ebp - 16]",
        "3:",
        "mov eax, [ebp - 24]",
        "mov edx, [ebp - 20]",
        "mov ecx, [ebp + 4]",
        "mov esp, ebp",
        "pop ebp",
        "add esp, 16",
        // The address to return to goes where the last argument ends.
        "add ecx, esp",
        "push eax",
        "mov eax, [esp + 4]",
        "mov [ecx], eax",
        "pop eax",
        "mov esp, ecx",
        "ret",
        dispatch = sym dispatch,
    )
}

/// Runs the handler of a callback.
#[cfg(target_arch = "x86_64")]
extern "system" fn dispatch(
    context: usize,
    places: *const u64,
    reals: *const u64,
    handler: Handler,
) -> *const Returned {
    thread_local! {
        static RETURNED: std::cell::Cell<Returned> = const { std::cell::Cell::new(Returned { integer: 0, real: 0 }) };
    }
    let returned = handler(context, Incoming { places, reals });
    RETURNED.with(|place| {
        place.set(returned);
        place.as_ptr()
    })
}

/// Stores the arguments, and returns what the handler returns.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "system" fn enter() {
    std::arch::naked_asm!(
        // The caller has left room for the first four arguments, before the others.
        "mov [rsp + 8], rcx",
        "mov [rsp + 16], rdx",
        "mov [rsp + 24], r8",
        "mov [rsp + 32], r9",
        "push rbp",
        "mov rbp, rsp",
        "sub rsp, 64",
        "movq [rsp + 32], xmm0",
        "movq [rsp + 40], xmm1",
        "movq [rsp + 48], xmm2",
        "movq [rsp + 56], xmm3",
        "mov rcx, r10",
        "lea rdx, [rbp + 16]",
        "lea r8, [rsp + 32]",
        "mov r9, r11",
        "call {dispatch}",
        "movq xmm0, [rax + 8]",
        "mov rax, [rax]",
        "mov rsp, rbp",
        "pop rbp",
        "ret",
        dispatch = sym dispatch,
    )
}
