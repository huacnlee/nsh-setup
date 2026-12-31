// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Fonts, and how large texts are in them.

use std::{mem::zeroed, ptr::null_mut};

use windows_sys::Win32::{
    Foundation::{LPARAM, RECT, SIZE},
    Graphics::Gdi::{
        CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_QUALITY, DT_CALCRECT,
        DT_EXPANDTABS, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, DeleteObject, DrawTextW,
        EnumFontFamiliesExW, FF_DONTCARE, FW_BOLD, FW_NORMAL, GetDC, GetDeviceCaps,
        GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, LOGFONTW, LOGPIXELSY,
        OUT_DEFAULT_PRECIS, ReleaseDC, SelectObject, TEXTMETRICW,
    },
};

use crate::text::wide_zero;

/// A font of Windows.
#[derive(Clone, Copy, Debug)]
pub struct Font<'a> {
    /// Its name.
    pub name: &'a str,
    /// The height of its letters in pixels, without the space above them.
    pub height: i32,
    /// Whether it is bold.
    pub is_bold: bool,
    /// Whether it is slanted.
    pub is_italic: bool,
    /// Whether it is underlined.
    pub is_underlined: bool,
    /// Whether it is struck out.
    pub is_struck_out: bool,
}

/// The screen, as far as texts are measured on it.
struct Screen(HDC);

impl Screen {
    fn new() -> Self {
        // SAFETY: the function has no requirements.
        Self(unsafe { GetDC(null_mut()) })
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the context is one of the screen, and nothing uses it any more.
        unsafe { ReleaseDC(null_mut(), self.0) };
    }
}

/// Creates a font, which the caller deletes.
pub(crate) fn create(font: Font<'_>) -> HFONT {
    let name = wide_zero(font.name);
    let weight = match font.is_bold {
        true => FW_BOLD,
        false => FW_NORMAL,
    };
    // SAFETY: the name ends with a zero.
    unsafe {
        CreateFontW(
            -font.height,
            0,
            0,
            0,
            weight as i32,
            font.is_italic.into(),
            font.is_underlined.into(),
            font.is_struck_out.into(),
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            DEFAULT_QUALITY.into(),
            FF_DONTCARE.into(),
            name.as_ptr(),
        )
    }
}

/// Uses a font for as long as `measure` runs.
fn with_font<Value>(font: Font<'_>, measure: impl FnOnce(HDC) -> Value) -> Value {
    let screen = Screen::new();
    let handle = create(font);
    // SAFETY: the font is not selected any more when it is deleted.
    unsafe {
        let before = SelectObject(screen.0, handle);
        let value = measure(screen.0);
        SelectObject(screen.0, before);
        DeleteObject(handle);
        value
    }
}

/// How many pixels an inch of the main screen has.
pub fn dpi() -> i32 {
    let screen = Screen::new();
    // SAFETY: the context is valid.
    unsafe { GetDeviceCaps(screen.0, LOGPIXELSY as i32) }
}

unsafe extern "system" fn found(
    _: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    exists: LPARAM,
) -> i32 {
    // SAFETY: `exists` passes the address of a value that outlives the search.
    unsafe { *(exists as *mut bool) = true };
    0
}

/// Whether a font is installed.
pub fn exists(name: &str) -> bool {
    let screen = Screen::new();
    let mut exists = false;
    // SAFETY: a structure of numbers may be zero. The name keeps its zero at the end, as it is cut before that.
    unsafe {
        let mut wanted: LOGFONTW = zeroed();
        wanted.lfCharSet = DEFAULT_CHARSET;
        let length = wanted.lfFaceName.len() - 1;
        for (to, from) in wanted.lfFaceName[..length]
            .iter_mut()
            .zip(name.encode_utf16())
        {
            *to = from;
        }
        let result = &raw mut exists as LPARAM;
        EnumFontFamiliesExW(screen.0, &raw const wanted, Some(found), result, 0);
    }
    exists
}

/// The average width and the height of letters, as dialog boxes count them.
pub fn base_units(font: Font<'_>) -> (i32, i32) {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let letters = wide_zero(LETTERS);
    with_font(font, |context| {
        // SAFETY: the structures are as large as said, and the text is as long as said.
        unsafe {
            let mut size = SIZE::default();
            let mut metrics: TEXTMETRICW = zeroed();
            GetTextMetricsW(context, &raw mut metrics);
            let count = LETTERS.len() as i32;
            GetTextExtentPoint32W(context, letters.as_ptr(), count, &raw mut size);
            ((size.cx / 26 + 1) / 2, metrics.tmHeight)
        }
    })
}

/// The size of a text. With a width, longer lines are broken there. Without one, the text has one line.
pub fn size(font: Font<'_>, text: &str, width: Option<i32>) -> (i32, i32) {
    let mut text = wide_zero(text);
    let format = match width {
        Some(_) => DT_WORDBREAK,
        None => DT_SINGLELINE,
    };
    with_font(font, |context| {
        let mut place = RECT {
            right: width.unwrap_or(0),
            ..RECT::default()
        };
        // SAFETY: the text ends with a zero, and the function writes to the rectangle only.
        unsafe {
            DrawTextW(
                context,
                text.as_mut_ptr(),
                -1,
                &raw mut place,
                format | DT_CALCRECT | DT_NOPREFIX | DT_EXPANDTABS,
            );
        }
        (place.right - place.left, place.bottom - place.top)
    })
}
