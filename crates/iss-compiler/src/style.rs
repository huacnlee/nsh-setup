//! The styles that `WizardStyle` names, and the files of VCL styles for `WizardStyleFile`, as themes.
//!
//! A file of a VCL style has pictures of each control, and lists of colors. Our controls are drawn from tokens, so a
//! style gives them its colors, and the pictures are not used.

use std::{collections::HashMap, io::Read};

use flate2::read::ZlibDecoder;
use serde_json::{Map, Value};

/// What each file of a style starts with. Its version and a compressed stream follow.
const SIGNATURE: &[u8] = b"VCL_STYLE ";
const VERSION_LENGTH: usize = 3;
/// More than any style has. It limits what a file that is not valid can unpack to.
const MAX_SIZE: u64 = 256 << 20;
/// The first entries of the lists of colors. The second is for a style without the first list.
const FIRST_ENTRIES: [&str; 2] = ["Border", "clActiveBorder"];
/// The longest text of an entry.
const MAX_TEXT: usize = 200;

/// Two colors that differ less than this in each part look like one.
const SAME: u8 = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Color(u8, u8, u8);

const BLACK: Color = Color(0, 0, 0);
const WHITE: Color = Color(255, 255, 255);

impl Color {
    const fn rgb(value: u32) -> Self {
        let [_, red, green, blue] = value.to_be_bytes();
        Self(red, green, blue)
    }

    fn css(self) -> String {
        let Self(red, green, blue) = self;
        format!("#{red:02x}{green:02x}{blue:02x}")
    }

    /// This color with `percent` of another in it.
    fn mix(self, other: Self, percent: u16) -> Self {
        let part = |own: u8, other: u8| {
            let sum = u16::from(own) * (100 - percent) + u16::from(other) * percent;
            u8::try_from(sum / 100).unwrap_or(u8::MAX)
        };
        Self(
            part(self.0, other.0),
            part(self.1, other.1),
            part(self.2, other.2),
        )
    }

    fn is_like(self, other: Self) -> bool {
        self.0.abs_diff(other.0) < SAME
            && self.1.abs_diff(other.1) < SAME
            && self.2.abs_diff(other.2) < SAME
    }

    /// How bright the color looks, from 0 to 255.
    fn brightness(self) -> u32 {
        (u32::from(self.0) * 299 + u32::from(self.1) * 587 + u32::from(self.2) * 114) / 1000
    }

    /// `text` if it can be read on this color, and else black or white.
    fn readable(self, text: Self) -> Self {
        if self.brightness().abs_diff(text.brightness()) >= 80 {
            text
        } else if self.brightness() > 128 {
            BLACK
        } else {
            WHITE
        }
    }
}

/// The colors of a style that our windows have a use for.
struct Palette {
    window: Color,
    text: Color,
    disabled_text: Color,
    border: Color,
    field: Color,
    field_text: Color,
    /// The button that the Enter key presses.
    default_button: Color,
    default_button_text: Color,
    button: Color,
    button_text: Color,
}

impl Palette {
    /// The tokens of the theme for one of light and dark.
    fn tokens(&self) -> Map<String, Value> {
        let secondary_text = self.text.mix(self.window, 30);
        let strong_border = self.border.mix(self.text, 15);
        // Lists and documents lie on a card, with the text of the window.
        let card = self.window.mix(self.text, 5);
        let faint = |alpha: &str| format!("{}{alpha}", self.text.css());
        [
            ("background", self.window.css()),
            ("foreground", self.text.css()),
            ("card", card.css()),
            ("card-foreground", self.text.css()),
            ("popover", self.field.css()),
            ("popover-foreground", self.field_text.css()),
            ("primary", self.default_button.css()),
            ("primary-foreground", self.default_button_text.css()),
            ("secondary", self.button.css()),
            ("secondary-foreground", self.button_text.css()),
            ("muted", card.css()),
            ("muted-foreground", self.disabled_text.css()),
            ("accent", self.window.mix(self.text, 14).css()),
            ("accent-foreground", self.text.css()),
            ("border", self.border.css()),
            ("input", self.border.css()),
            ("ring", secondary_text.css()),
            ("fg-secondary", secondary_text.css()),
            ("field", self.field.css()),
            ("input-foreground", self.field_text.css()),
            (
                "select-icon-foreground",
                self.field_text.mix(self.field, 30).css(),
            ),
            ("button-quiet", faint("05")),
            ("button-quiet-hover", faint("0f")),
            ("button-quiet-border", faint("2e")),
            ("glass-hover", faint("0f")),
            ("glass-pressed", faint("1c")),
            ("menu-border", strong_border.css()),
            ("link", self.text.css()),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.into()))
        .collect()
    }
}

/// The tokens of a style that is built in, or `None` for one that has the look of Setup without a style.
///
/// The colors are our own, after what the help of Inno Setup says of each style.
pub(crate) fn built_in(name: &str, is_dark: bool) -> Option<Map<String, Value>> {
    let palette = match name {
        "polar" if is_dark => Palette {
            window: Color::rgb(0x2b_2f40),
            text: Color::rgb(0xee_f1f7),
            disabled_text: Color::rgb(0x83_899c),
            border: Color::rgb(0x41_475c),
            field: Color::rgb(0x22_2635),
            field_text: Color::rgb(0xee_f1f7),
            default_button: Color::rgb(0x8f_c1f5),
            default_button_text: Color::rgb(0x14_1b28),
            button: Color::rgb(0x42_4960),
            button_text: Color::rgb(0xee_f1f7),
        },
        "polar" => Palette {
            window: Color::rgb(0xee_f3fa),
            text: Color::rgb(0x1a_2433),
            disabled_text: Color::rgb(0x83_8f9f),
            border: Color::rgb(0xd0_dae6),
            field: Color::rgb(0xfb_fdff),
            field_text: Color::rgb(0x1a_2433),
            default_button: Color::rgb(0x24_4a78),
            default_button_text: WHITE,
            button: Color::rgb(0xd5_dfeb),
            button_text: Color::rgb(0x1a_2433),
        },
        "slate" => Palette {
            window: Color::rgb(0xd6_d7d9),
            text: Color::rgb(0x1b_1c1e),
            disabled_text: Color::rgb(0x7b_7d81),
            border: Color::rgb(0xb7_b9bc),
            field: Color::rgb(0xf7_f7f8),
            field_text: Color::rgb(0x1b_1c1e),
            default_button: Color::rgb(0x2f_3338),
            default_button_text: WHITE,
            button: Color::rgb(0xe6_e7e8),
            button_text: Color::rgb(0x1b_1c1e),
        },
        "stellar" => Palette {
            window: Color::rgb(0x4a_6f9f),
            text: WHITE,
            disabled_text: Color::rgb(0xa9_bdd6),
            border: Color::rgb(0x6d_8cb5),
            field: Color::rgb(0xe3_ebf5),
            field_text: Color::rgb(0x1d_3049),
            default_button: WHITE,
            default_button_text: Color::rgb(0x2b_4a73),
            button: Color::rgb(0x6d_8cb5),
            button_text: WHITE,
        },
        "zircon" => Palette {
            window: Color::rgb(0xfc_fdfd),
            text: Color::rgb(0x17_2426),
            disabled_text: Color::rgb(0x84_9092),
            border: Color::rgb(0xd3_e1e3),
            field: WHITE,
            field_text: Color::rgb(0x17_2426),
            default_button: Color::rgb(0x8f_d3dc),
            default_button_text: Color::rgb(0x10_2326),
            button: Color::rgb(0xe6_eeef),
            button_text: Color::rgb(0x17_2426),
        },
        _ => return None,
    };
    Some(palette.tokens())
}

/// Reads the colors of a file with a VCL style. Returns the tokens of a theme.
pub(crate) fn read(data: &[u8]) -> Result<Map<String, Value>, String> {
    let stream = data
        .strip_prefix(SIGNATURE)
        .and_then(|rest| rest.get(VERSION_LENGTH..))
        .ok_or("it is no file of a VCL style")?;
    let mut style = Vec::new();
    ZlibDecoder::new(stream)
        .take(MAX_SIZE)
        .read_to_end(&mut style)
        .map_err(|error| error.to_string())?;
    let entries = entries(&style);
    let color = |names: &[&str]| names.iter().find_map(|name| parse(entries.get(*name)?));

    let window = color(&["Window", "GenericBackground", "clBtnFace"])
        .ok_or("it has no color for the window")?;
    let field = color(&["Edit", "clWindow"]).unwrap_or(window);
    let button = color(&["ButtonNormal", "clBtnFace"]).unwrap_or(window);
    let text = window.readable(
        color(&["StaticTextNormal", "WindowTextNormal", "clWindowText"]).unwrap_or(BLACK),
    );
    let border = color(&["Border", "clBtnShadow"])
        .filter(|border| !border.is_like(window))
        .unwrap_or_else(|| window.mix(text, 16));
    // Some styles have the color of a button only in its picture. The opposite of the window stands out on each.
    let (default_button, default_button_text) = match color(&["ButtonFocused", "ButtonHot"]) {
        Some(button) if !button.is_like(window) => (
            button,
            button.readable(color(&["ButtonTextFocused", "ButtonTextNormal"]).unwrap_or(text)),
        ),
        _ => (text, text.readable(window)),
    };
    let palette = Palette {
        window,
        text,
        disabled_text: color(&["StaticTextDisabled", "clGrayText"])
            .filter(|color| !color.is_like(window))
            .unwrap_or_else(|| text.mix(window, 50)),
        border,
        field,
        field_text: field.readable(color(&["EditBoxTextNormal", "clWindowText"]).unwrap_or(text)),
        default_button,
        default_button_text,
        button,
        button_text: button.readable(color(&["ButtonTextNormal", "clBtnText"]).unwrap_or(text)),
    };
    Ok(palette.tokens())
}

/// The named colors and fonts at the end of a style: a name, the number 1, a colon and a value for each.
fn entries(style: &[u8]) -> HashMap<String, String> {
    let mut entries = HashMap::new();
    let Some(mut position) = FIRST_ENTRIES.iter().find_map(|name| find(style, name)) else {
        return entries;
    };
    while position < style.len() {
        if let Some((name, value, next)) = entry(style, position) {
            entries.insert(name, value);
            position = next;
        } else {
            // The number of entries in the next list.
            position += 1;
        }
    }
    entries
}

/// Where the last text of the style that is `name` starts, with its length.
fn find(style: &[u8], name: &str) -> Option<usize> {
    let length = u32::try_from(name.len()).ok()?;
    let mut text = length.to_le_bytes().to_vec();
    text.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    style
        .windows(text.len())
        .rposition(|window| window == text.as_slice())
}

fn entry(style: &[u8], position: usize) -> Option<(String, String, usize)> {
    let (name, position) = text(style, position)?;
    let (colon, position) = text(style, position)?;
    let (value, position) = text(style, position)?;
    (colon == ":").then_some((name, value, position))
}

/// A text with its length before it. Names and colors are ASCII; the name of a font may be not.
fn text(style: &[u8], position: usize) -> Option<(String, usize)> {
    let start = position.checked_add(4)?;
    let length = u32::from_le_bytes(style.get(position..start)?.try_into().ok()?);
    let length = usize::try_from(length)
        .ok()
        .filter(|length| (1..=MAX_TEXT).contains(length))?;
    let end = start + 2 * length;
    let units: Vec<u16> = style
        .get(start..end)?
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    let text = String::from_utf16(&units).ok()?;
    (!text.contains(char::is_control)).then_some((text, end))
}

/// A color, as `$00BBGGRR` or by its name, or that of a font: its name, size, character set, red, green, blue and styles.
fn parse(value: &str) -> Option<Color> {
    if let Some(hex) = value.strip_prefix('$') {
        let [_, blue, green, red] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
        return Some(Color(red, green, blue));
    }
    if value.contains(',') {
        // A name of a font can have a comma too, so the parts are counted from the character set.
        let parts: Vec<&str> = value.split(',').map(str::trim).collect();
        let is_number = |part: &&str| part.parse::<i32>().is_ok();
        let first = parts.iter().position(is_number)?;
        let part = |index: usize| parts.get(first + index)?.parse().ok();
        return Some(Color(part(2)?, part(3)?, part(4)?));
    }
    let color = match value {
        "clBlack" => BLACK,
        "clWhite" => WHITE,
        "clMaroon" => Color::rgb(0x80_0000),
        "clGreen" => Color::rgb(0x00_8000),
        "clOlive" => Color::rgb(0x80_8000),
        "clNavy" => Color::rgb(0x00_0080),
        "clPurple" => Color::rgb(0x80_0080),
        "clTeal" => Color::rgb(0x00_8080),
        "clGray" => Color::rgb(0x80_8080),
        "clSilver" => Color::rgb(0xc0_c0c0),
        "clRed" => Color::rgb(0xff_0000),
        "clLime" => Color::rgb(0x00_ff00),
        "clYellow" => Color::rgb(0xff_ff00),
        "clBlue" => Color::rgb(0x00_00ff),
        "clFuchsia" => Color::rgb(0xff_00ff),
        "clAqua" => Color::rgb(0x00_ffff),
        "clMoneyGreen" => Color::rgb(0xc0_dcc0),
        "clSkyBlue" => Color::rgb(0xa6_caf0),
        "clCream" => Color::rgb(0xff_fbf0),
        "clMedGray" => Color::rgb(0xa0_a0a4),
        _ => return None,
    };
    Some(color)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::{Compression, write::ZlibEncoder};

    use super::*;

    fn style(lists: &[&[(&str, &str)]]) -> Vec<u8> {
        let mut text = vec![7; 300];
        let mut add = |value: &str| {
            text.extend(
                u32::try_from(value.encode_utf16().count())
                    .unwrap()
                    .to_le_bytes(),
            );
            text.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
        };
        for list in lists {
            for (name, value) in *list {
                add(name);
                add(":");
                add(value);
            }
        }
        let mut data = b"VCL_STYLE 2.0".to_vec();
        let mut encoder = ZlibEncoder::new(&mut data, Compression::fast());
        encoder.write_all(&text).unwrap();
        encoder.finish().unwrap();
        data
    }

    #[test]
    fn a_style_gives_its_colors() {
        let data = style(&[
            &[
                ("Border", "$00595143"),
                ("ButtonFocused", "$00E08107"),
                ("Edit", "$003C2C2A"),
                ("Window", "$00483634"),
            ],
            &[("clGrayText", "clGray")],
            &[
                ("ButtonTextFocused", "Segoe UI,9,1,255,255,255,bold"),
                ("StaticTextNormal", "Tahoma,9,1,250,251,252"),
            ],
        ]);
        let tokens = read(&data).unwrap();
        assert_eq!(tokens["background"], "#343648");
        assert_eq!(tokens["foreground"], "#fafbfc");
        assert_eq!(tokens["field"], "#2a2c3c");
        assert_eq!(tokens["primary"], "#0781e0");
        assert_eq!(tokens["primary-foreground"], "#ffffff");
        assert_eq!(tokens["muted-foreground"], "#808080");
    }

    #[test]
    fn a_button_stands_out_and_text_can_be_read() {
        let data = style(&[&[
            ("Border", "$00C3804F"),
            ("ButtonFocused", "$00C3804F"),
            ("Edit", "$00F0D5BE"),
            ("Window", "$00C3804F"),
            ("clWindowText", "clWhite"),
        ]]);
        let tokens = read(&data).unwrap();
        assert_eq!(tokens["foreground"], "#ffffff");
        assert_eq!(tokens["primary"], "#ffffff");
        assert_eq!(tokens["primary-foreground"], "#4f80c3");
        assert_eq!(tokens["input-foreground"], "#000000");
        assert_ne!(tokens["border"], tokens["background"]);
    }

    #[test]
    fn a_file_that_is_no_style_is_an_error() {
        assert!(read(b"").is_err());
        assert!(read(b"VCL_STYLE 2.0 no stream").is_err());
        assert!(read(&style(&[])).is_err());
    }

    #[test]
    fn built_in_styles_have_their_look() {
        for name in ["polar", "slate", "stellar", "zircon"] {
            assert!(built_in(name, false).is_some());
            assert!(built_in(name, true).is_some());
        }
        assert_ne!(built_in("polar", false), built_in("polar", true));
        assert!(built_in("windows11", false).is_none());
    }
}
