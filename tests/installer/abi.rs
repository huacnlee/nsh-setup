//! Functions with each calling convention of 32-bit programs, for abi.iss. Their results mix the arguments, so a wrong
//! order shows.
//!
//!     rustc --edition 2024 --crate-type cdylib --target i686-pc-windows-msvc -C panic=abort -o abi.dll abi.rs
#![allow(non_snake_case, clippy::missing_safety_doc, missing_docs)]
use std::arch::naked_asm;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rec8 {
    a: i32,
    b: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rec12 {
    a: i32,
    b: i32,
    c: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rec4 {
    a: i16,
    b: i16,
}

macro_rules! conv { ($conv:tt, $mix:ident, $wide:ident, $real:ident, $rec:ident, $ret:ident, $ret4:ident, $ext:ident, $single:ident, $cur:ident) => {
#[unsafe(no_mangle)] pub extern $conv fn $mix(a: i32, b: u8, c: i16, d: i32, e: i32) -> i32 { a + b as i32 * 10 + c as i32 * 100 + d * 1000 + e * 10000 }
#[unsafe(no_mangle)] pub extern $conv fn $wide(a: i32, b: i64, c: i32) -> i64 { a as i64 + b * 2 + c as i64 * 3 }
#[unsafe(no_mangle)] pub extern $conv fn $real(a: i32, b: f64, c: f32) -> f64 { a as f64 + b * 2.0 + c as f64 * 3.0 }
#[unsafe(no_mangle)] pub extern $conv fn $rec(r: Rec8, tail: i32) -> i32 { r.a + r.b * 10 + tail * 100 }
#[unsafe(no_mangle)] pub extern $conv fn $ret(a: i32, b: i32) -> Rec12 { Rec12 { a, b, c: a + b } }
#[unsafe(no_mangle)] pub extern $conv fn $ret4(a: i32, b: i32) -> i32 { a & 0xffff | b << 16 }
#[unsafe(no_mangle)] #[unsafe(naked)] pub extern "C" fn $single() { naked_asm!("fld dword ptr [esp + 4]", "fadd st(0), st(0)", conv!(@ret $conv, "4")) }
#[unsafe(no_mangle)] #[unsafe(naked)] pub extern "C" fn $ext() { naked_asm!("fld tbyte ptr [esp + 4]", "fadd st(0), st(0)", conv!(@ret $conv, "12")) }
#[unsafe(no_mangle)] #[unsafe(naked)] pub extern "C" fn $cur() { naked_asm!("fild qword ptr [esp + 4]", "fadd st(0), st(0)", conv!(@ret $conv, "8")) }
}; (@ret "stdcall", $n:literal) => { concat!("ret ", $n) }; (@ret "C", $n:literal) => { "ret" } }
conv!(
    "stdcall", StdMix, StdWide, StdReal, StdRec, StdRet, StdRet4, StdExt, StdSingle, StdCur
);
conv!(
    "C", CMix, CWide, CReal, CRec, CRet, CRet4, CExt, CSingle, CCur
);

// register: EAX, EDX, ECX, and the rest from left to right, so that the last one is at [esp + 4].
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegMix() {
    // (a: Integer; b: Byte; c: SmallInt; d, e: Integer)
    naked_asm!(
        "movzx edx, dl",
        "imul edx, edx, 10",
        "add eax, edx",
        "movsx ecx, cx",
        "imul ecx, ecx, 100",
        "add eax, ecx",
        "imul edx, [esp + 8], 1000",
        "add eax, edx",
        "imul edx, [esp + 4], 10000",
        "add eax, edx",
        "ret 8"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegWide() {
    // (a: Integer; b: Int64; c: Integer): a in eax, c in edx
    naked_asm!(
        "push ebx",
        "push esi",
        "mov esi, edx",
        "lea ecx, [eax]",
        "imul esi, esi, 3",
        "add ecx, esi",
        "mov eax, [esp + 12]",
        "mov edx, [esp + 16]",
        "add eax, eax",
        "adc edx, edx",
        "add eax, ecx",
        "adc edx, 0",
        "pop esi",
        "pop ebx",
        "ret 8"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegReal() {
    // (a: Integer; b: Double; c: Single): c at 4, b at 8
    naked_asm!(
        "fld dword ptr [esp + 4]",
        "fld st(0)",
        "fadd st(0), st(0)",
        "faddp st(1), st(0)",
        "fld qword ptr [esp + 8]",
        "fadd st(0), st(0)",
        "faddp st(1), st(0)",
        "push eax",
        "fild dword ptr [esp]",
        "faddp st(1), st(0)",
        "pop eax",
        "ret 12"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegRec() {
    // (r: Rec8 by address; tail: Integer)
    naked_asm!(
        "imul edx, edx, 100",
        "mov ecx, [eax + 4]",
        "imul ecx, ecx, 10",
        "mov eax, [eax]",
        "add eax, ecx",
        "add eax, edx",
        "ret"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegRet() {
    // (a, b: Integer): Rec12 at ecx
    naked_asm!(
        "mov [ecx], eax",
        "mov [ecx + 4], edx",
        "add eax, edx",
        "mov [ecx + 8], eax",
        "ret"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn RegVar() {
    // (var a: Integer; const s: String): length of s
    naked_asm!(
        "mov dword ptr [eax], 77",
        "test edx, edx",
        "jz 2f",
        "mov edx, [edx - 4]",
        "2:",
        "mov eax, edx",
        "ret"
    )
}
// pascal: all on the stack from left to right, so that the last one is at [esp + 4], and the result address after them.
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn PasMix() {
    naked_asm!(
        "mov eax, [esp + 20]",
        "movzx edx, byte ptr [esp + 16]",
        "imul edx, edx, 10",
        "add eax, edx",
        "movsx edx, word ptr [esp + 12]",
        "imul edx, edx, 100",
        "add eax, edx",
        "imul edx, [esp + 8], 1000",
        "add eax, edx",
        "imul edx, [esp + 4], 10000",
        "add eax, edx",
        "ret 20"
    )
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn PasRet() {
    naked_asm!(
        "mov ecx, [esp + 4]",
        "mov eax, [esp + 12]",
        "mov edx, [esp + 8]",
        "mov [ecx], eax",
        "mov [ecx + 4], edx",
        "add eax, edx",
        "mov [ecx + 8], eax",
        "ret 12"
    )
}

#[unsafe(no_mangle)]
pub extern "stdcall" fn CallMix(
    f: extern "stdcall" fn(i32, i32, i32, i32, i32) -> i32,
    a: i32,
) -> i32 {
    f(a, a + 1, a + 2, a + 3, a + 4)
}
#[unsafe(no_mangle)]
pub extern "stdcall" fn CallWide(f: extern "stdcall" fn(i32, i32) -> i64) -> i64 {
    f(1, 2) * 2
}
#[unsafe(no_mangle)]
pub extern "stdcall" fn CallReal(f: extern "stdcall" fn(i32, i32) -> f64) -> f64 {
    f(1, 2) * 2.0
}
#[unsafe(no_mangle)]
pub extern "stdcall" fn CallWideArg(f: extern "stdcall" fn(i32, f64, i32) -> i32) -> i32 {
    f(1, 2.5, 3)
}
#[unsafe(no_mangle)]
pub extern "stdcall" fn CallVar(f: extern "stdcall" fn(*mut i32, i32), v: i32) -> i32 {
    let mut x = v;
    f(&mut x, 5);
    x
}
#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn CallMethod() {
    // stdcall (method: code, data; a, b: Integer): Integer, register inside
    naked_asm!(
        "mov eax, [esp + 8]",
        "mov edx, [esp + 12]",
        "mov ecx, [esp + 16]",
        "push dword ptr [esp + 16]",
        "push dword ptr [esp + 16]",
        "call dword ptr [esp + 12]",
        "ret 16"
    )
}
