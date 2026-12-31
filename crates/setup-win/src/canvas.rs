// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Drawing on pictures.

use std::{mem::zeroed, ptr::null_mut};

use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        Arc, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, Chord, CreateBrushIndirect, CreateCompatibleDC,
        CreateDIBSection, CreatePen, DIB_RGB_COLORS, DeleteDC, DeleteObject, Ellipse, ExtFloodFill,
        FillRect, GdiFlush, GetSysColor, LOGBRUSH, LineTo, MoveToEx, OPAQUE, Pie, Rectangle,
        RoundRect, SelectObject, SetBkColor, SetBkMode, SetROP2, SetTextColor, TRANSPARENT,
        TextOutW,
    },
};

use crate::{
    fonts::{self, Font},
    text::wide,
};

/// How lines are drawn. The numbers are those of Windows.
#[derive(Clone, Copy, Debug)]
pub struct Pen {
    /// The color.
    pub color: i32,
    /// The style.
    pub style: i32,
    /// The width.
    pub width: i32,
    /// How the color is mixed with the one below.
    pub mode: i32,
}

/// How areas are filled.
#[derive(Clone, Copy, Debug)]
pub struct Brush {
    /// The color.
    pub color: i32,
    /// The pattern, or nothing for the color alone.
    pub hatch: Option<usize>,
    /// Whether it draws nothing.
    pub is_clear: bool,
}

/// What to draw.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs, reason = "each is the function of its name")]
pub enum Figure<'a> {
    Arc([i32; 8]),
    Chord([i32; 8]),
    Ellipse([i32; 4]),
    Fill([i32; 4]),
    /// A place, a color, and whether that is the color of the border instead of the area.
    Flood(i32, i32, i32, bool),
    /// From one place to another.
    Line([i32; 4]),
    Pie([i32; 8]),
    Rectangle([i32; 4]),
    RoundRect([i32; 6]),
    Text(i32, i32, &'a str, Font<'a>, i32),
}

/// The color that a number of Delphi stands for, as `0x00BBGGRR`.
pub fn color(color: i32) -> u32 {
    let color = color as u32;
    match color >> 24 {
        0xFF | 0x80 => {
            // SAFETY: the function has no requirements.
            unsafe { GetSysColor((color & 0xFF) as i32) }
        }
        _ => color & 0x00FF_FFFF,
    }
}

/// Draws on a picture, whose dots are red, green, blue and alpha from the top left. Returns whether that was possible.
pub fn draw(
    (width, height): (u32, u32),
    dots: &mut [u8],
    pen: Pen,
    brush: Brush,
    figure: Figure<'_>,
) -> bool {
    let length = width as usize * height as usize * 4;
    if length == 0 || dots.len() != length {
        return false;
    }
    // SAFETY: the bitmap has as many dots as said, which are only touched while it exists. Each object is deleted once,
    // after others were selected again.
    unsafe {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Rows from the top.
            biHeight: -(height as i32),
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
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(context);
            return false;
        }
        let canvas = std::slice::from_raw_parts_mut(bits.cast::<u8>(), length);
        for (to, from) in canvas.chunks_exact_mut(4).zip(dots.chunks_exact(4)) {
            // What Windows draws on loses this mark.
            to.copy_from_slice(&[from[2], from[1], from[0], 255]);
        }
        let before = SelectObject(context, bitmap);
        let own_pen = CreatePen(pen.style, pen.width, color(pen.color));
        let logical = LOGBRUSH {
            lbStyle: match (brush.is_clear, brush.hatch) {
                (true, _) => 1,
                (false, Some(_)) => 2,
                (false, None) => 0,
            },
            lbColor: color(brush.color),
            lbHatch: brush.hatch.unwrap_or_default(),
        };
        let own_brush = CreateBrushIndirect(&raw const logical);
        let pen_before = SelectObject(context, own_pen);
        let brush_before = SelectObject(context, own_brush);
        SetROP2(context, pen.mode);
        SetBkColor(context, color(brush.color));
        SetBkMode(
            context,
            match brush.is_clear || brush.hatch.is_some() {
                true => TRANSPARENT as i32,
                false => OPAQUE as i32,
            },
        );
        match figure {
            Figure::Arc([a, b, c, d, e, f, g, h]) => {
                Arc(context, a, b, c, d, e, f, g, h);
            }
            Figure::Chord([a, b, c, d, e, f, g, h]) => {
                Chord(context, a, b, c, d, e, f, g, h);
            }
            Figure::Pie([a, b, c, d, e, f, g, h]) => {
                Pie(context, a, b, c, d, e, f, g, h);
            }
            Figure::Ellipse([a, b, c, d]) => {
                Ellipse(context, a, b, c, d);
            }
            Figure::Rectangle([a, b, c, d]) => {
                Rectangle(context, a, b, c, d);
            }
            Figure::RoundRect([a, b, c, d, e, f]) => {
                RoundRect(context, a, b, c, d, e, f);
            }
            Figure::Fill([left, top, right, bottom]) => {
                let area = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                FillRect(context, &raw const area, own_brush);
            }
            Figure::Flood(x, y, edge, is_border) => {
                ExtFloodFill(context, x, y, color(edge), u32::from(!is_border));
            }
            Figure::Line([a, b, c, d]) => {
                MoveToEx(context, a, b, null_mut::<POINT>());
                LineTo(context, c, d);
            }
            Figure::Text(x, y, text, font, own_color) => {
                let handle = fonts::create(font);
                let font_before = SelectObject(context, handle);
                SetTextColor(context, color(own_color));
                let text = wide(text);
                TextOutW(context, x, y, text.as_ptr(), text.len() as i32);
                SelectObject(context, font_before);
                DeleteObject(handle);
            }
        }
        GdiFlush();
        for (from, to) in canvas.chunks_exact(4).zip(dots.chunks_exact_mut(4)) {
            if from[3] != 255 || from[..3] != [to[2], to[1], to[0]] {
                to.copy_from_slice(&[from[2], from[1], from[0], 255]);
            }
        }
        SelectObject(context, pen_before);
        SelectObject(context, brush_before);
        SelectObject(context, before);
        DeleteObject(own_pen);
        DeleteObject(own_brush);
        DeleteObject(bitmap);
        DeleteDC(context);
    }
    true
}
