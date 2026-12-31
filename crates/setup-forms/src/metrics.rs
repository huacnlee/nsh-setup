// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! How large text is.

use crate::control::{Font, Weight};

/// Measures text.
pub trait Metrics {
    /// The dots per inch of the main screen.
    fn dpi(&self) -> i32 {
        96
    }

    /// Whether a font is installed.
    fn has_font(&self, name: &str) -> bool;

    /// The mean width of the letters of a font, and the height of its lines.
    fn base_units(&self, font: &Font) -> (i32, i32);

    /// The width of a line of text. `&` marks a letter where `has_mnemonic` is set.
    fn width(&self, text: &str, font: &Font, has_mnemonic: bool) -> i32;

    /// The height of a text that is broken into lines of this width.
    fn height(&self, text: &str, font: &Font, width: i32) -> i32;
}

/// Guesses sizes, for tests and previews on systems without the fonts of Windows.
#[derive(Clone, Copy, Debug)]
pub struct Approximate;

fn letter_width(letter: char) -> f64 {
    match letter {
        '\u{1100}'.. => 1.0,
        'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' => 0.25,
        ' ' | 'f' | 't' | 'r' | '(' | ')' | '[' | ']' => 0.33,
        'm' | 'w' | 'M' | 'W' => 0.88,
        'A'..='Z' => 0.65,
        _ => 0.54,
    }
}

impl Approximate {
    fn measure(text: &str, font: &Font) -> f64 {
        let em = f64::from(font.height);
        let weight = if font.weight == Weight::Bold {
            1.06
        } else {
            1.0
        };
        text.chars().map(letter_width).sum::<f64>() * em * weight
    }
}

impl Metrics for Approximate {
    fn has_font(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case("Segoe UI") || name.eq_ignore_ascii_case("Tahoma")
    }

    fn base_units(&self, font: &Font) -> (i32, i32) {
        // Those of Segoe UI.
        ((font.height * 7 + 6) / 12, (font.height * 15 + 6) / 12)
    }

    fn width(&self, text: &str, font: &Font, has_mnemonic: bool) -> i32 {
        let text = match has_mnemonic {
            true => text.replacen('&', "", 1),
            false => text.to_owned(),
        };
        Self::measure(&text, font).ceil() as i32
    }

    fn height(&self, text: &str, font: &Font, width: i32) -> i32 {
        let width = f64::from(width.max(1));
        let space = Self::measure(" ", font);
        let mut lines = 0;
        for line in text.split('\n') {
            lines += 1;
            let mut used = 0.0;
            for word in line.trim_end_matches('\r').split(' ') {
                let word = Self::measure(word, font);
                if used > 0.0 && used + word > width {
                    lines += 1;
                    used = 0.0;
                }
                // A word that is too long is broken anywhere.
                let rest = if word > width {
                    lines += (word / width) as i32;
                    word % width
                } else {
                    word
                };
                used += rest + space;
            }
        }
        lines * self.base_units(font).1
    }
}
