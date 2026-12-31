// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Icons as pictures.

use std::{
    mem::zeroed,
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GdiFlush, SelectObject,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON, IMAGE_ICON, LoadImageW},
};

use crate::text::wide_zero;

/// Draws an icon of this program on nothing. The dots are red, green, blue and alpha from the top left.
pub fn draw(name: &str, size: u32) -> Option<Vec<u8>> {
    let name = wide_zero(name);
    let side = i32::try_from(size)
        .ok()
        .filter(|side| (1..=1024).contains(side))?;
    // SAFETY: each handle is released once and not used after that. The bitmap has `size` rows of `size` dots of four
    // bytes, which are copied before it is deleted.
    unsafe {
        let module = GetModuleHandleW(null());
        let icon: HICON = LoadImageW(module, name.as_ptr(), IMAGE_ICON, side, side, 0);
        if icon.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            // Rows from the top.
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let context = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(
            context,
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            null_mut(),
            0,
        );
        let mut dots = None;
        if !bitmap.is_null() && !bits.is_null() {
            let before = SelectObject(context, bitmap);
            DrawIconEx(context, 0, 0, icon, side, side, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            let length = side as usize * side as usize * 4;
            dots = Some(std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec());
            SelectObject(context, before);
            DeleteObject(bitmap);
        }
        DeleteDC(context);
        DestroyIcon(icon);
        let mut dots = dots?;
        for dot in dots.chunks_exact_mut(4) {
            // Windows drew blue first, and colors that are darkened by the alpha.
            let [blue, green, red, alpha] = [dot[0], dot[1], dot[2], dot[3]];
            let restore = |color: u8| match alpha {
                0 => 0,
                _ => (u32::from(color) * 255 / u32::from(alpha)).min(255) as u8,
            };
            dot.copy_from_slice(&[restore(red), restore(green), restore(blue), alpha]);
        }
        Some(dots)
    }
}
