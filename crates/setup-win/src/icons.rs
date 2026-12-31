// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Icons as pictures.

use std::{
    ffi::c_void,
    mem::zeroed,
    ptr::{null, null_mut},
};

use windows::core::Interface;
use windows_sys::{
    Win32::{
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetObjectW, SelectObject,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{HIMAGELIST, ImageList_GetIcon},
            Shell::{SHGSI_SYSICONINDEX, SHGetImageList, SHGetStockIconInfo, SHSTOCKICONINFO},
            WindowsAndMessaging::{
                DI_NORMAL, DestroyIcon, DrawIconEx, GetIconInfo, HICON, ICONINFO, IMAGE_ICON,
                LR_LOADFROMFILE, LoadImageW,
            },
        },
    },
    core::GUID,
};

use crate::text::wide_zero;

/// An icon as dots: red, green, blue and alpha from the top left.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Icon {
    /// How many dots it is wide.
    pub width: u32,
    /// How many dots it is high.
    pub height: u32,
    /// Four bytes for each dot.
    pub dots: Vec<u8>,
}

/// An icon that is released at the end.
struct Handle(HICON);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is this icon's, and is not used after this.
        unsafe { DestroyIcon(self.0) };
    }
}

/// Draws an icon of this program on nothing. The dots are red, green, blue and alpha from the top left.
pub fn draw(name: &str, size: u32) -> Option<Vec<u8>> {
    let name = wide_zero(name);
    let side = i32::try_from(size)
        .ok()
        .filter(|side| (1..=1024).contains(side))?;
    // SAFETY: the name ends with a zero.
    let icon = unsafe {
        let module = GetModuleHandleW(null());
        LoadImageW(module, name.as_ptr(), IMAGE_ICON, side, side, 0)
    };
    match icon.is_null() {
        true => None,
        false => Some(Handle(icon).draw(Some((side, side)))?.dots),
    }
}

/// Reads an icon from a file, in the size that is wanted if it can be loaded so.
pub fn read(file: &str, size: i32) -> Option<Icon> {
    let file = wide_zero(file);
    let load = |size| {
        // SAFETY: the name ends with a zero.
        let icon = unsafe {
            LoadImageW(
                null_mut(),
                file.as_ptr(),
                IMAGE_ICON,
                size,
                size,
                LR_LOADFROMFILE,
            )
        };
        (!icon.is_null()).then_some(Handle(icon))
    };
    load(size).or_else(|| load(0))?.draw(None)
}

/// An icon of Windows by its number, large enough for a size.
pub fn stock(number: i32, size: i32) -> Option<Icon> {
    const EXTRA_LARGE: i32 = 2;
    const JUMBO: i32 = 4;
    const TRANSPARENT: u32 = 1;
    let kind = GUID::from_u128(0x46eb5926_582e_4017_9fdf_e8998daa0950);
    let list_size = if size > 24 { JUMBO } else { EXTRA_LARGE };
    // SAFETY: the structure has its size. The list is an object of COM that is released once, after its last use.
    unsafe {
        let mut info: SHSTOCKICONINFO = zeroed();
        info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
        if SHGetStockIconInfo(number, SHGSI_SYSICONINDEX, &raw mut info) < 0 {
            return None;
        }
        let mut list: *mut c_void = null_mut();
        if SHGetImageList(list_size, &raw const kind, &raw mut list) < 0 || list.is_null() {
            return None;
        }
        let list = windows::core::IUnknown::from_raw(list);
        let icon = ImageList_GetIcon(
            list.as_raw() as HIMAGELIST,
            info.iSysImageIndex,
            TRANSPARENT,
        );
        match icon.is_null() {
            true => None,
            false => Handle(icon).draw(None),
        }
    }
}

impl Handle {
    /// The size that the icon has.
    fn size(&self) -> Option<(i32, i32)> {
        // SAFETY: the bitmaps that Windows makes are deleted once.
        unsafe {
            let mut info: ICONINFO = zeroed();
            if GetIconInfo(self.0, &raw mut info) == 0 {
                return None;
            }
            let has_color = !info.hbmColor.is_null();
            let bitmap = if has_color {
                info.hbmColor
            } else {
                info.hbmMask
            };
            let mut size: BITMAP = zeroed();
            let length = size_of::<BITMAP>() as i32;
            let found = GetObjectW(bitmap, length, (&raw mut size).cast());
            DeleteObject(info.hbmMask);
            if has_color {
                DeleteObject(info.hbmColor);
            }
            // Without colors, the bitmap has two masks above each other.
            let height = if has_color {
                size.bmHeight
            } else {
                size.bmHeight / 2
            };
            (found != 0 && size.bmWidth > 0 && height > 0).then_some((size.bmWidth, height))
        }
    }

    fn draw(&self, size: Option<(i32, i32)>) -> Option<Icon> {
        let (width, height) = size.or_else(|| self.size())?;
        // SAFETY: each handle is released once and not used after that. The bitmap has `height` rows of `width` dots of
        // four bytes, which are copied before it is deleted.
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Rows from the top.
                biHeight: -height,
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
                DrawIconEx(
                    context,
                    0,
                    0,
                    self.0,
                    width,
                    height,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                GdiFlush();
                let length = width as usize * height as usize * 4;
                dots = Some(std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec());
                SelectObject(context, before);
                DeleteObject(bitmap);
            }
            DeleteDC(context);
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
            // An icon without alpha has only its mask, which says nothing in the bitmap.
            if dots.chunks_exact(4).all(|dot| dot[3] == 0) {
                return None;
            }
            Some(Icon {
                width: width as u32,
                height: height as u32,
                dots,
            })
        }
    }
}
