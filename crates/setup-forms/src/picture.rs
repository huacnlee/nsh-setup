//! Pictures in the formats of Windows, and as PNG.

use std::fmt;

/// A picture, as red, green, blue and alpha of each dot from the top left.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Picture {
    /// How many dots are in a row.
    pub width: u32,
    /// How many rows there are.
    pub height: u32,
    /// The dots.
    pub dots: Vec<u8>,
}

/// Why a picture cannot be read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Bitmap image is not valid")
    }
}

impl std::error::Error for Unreadable {}

/// What the fourth byte of a dot of a bitmap means.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Alpha {
    /// Nothing.
    #[default]
    Ignored,
    /// How much of the dot can be seen.
    Defined,
    /// The same, and the colors are already darkened by it.
    Premultiplied,
}

const HEADER: usize = 14;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn number<const COUNT: usize>(data: &[u8], offset: usize) -> Result<[u8; COUNT], Unreadable> {
    let bytes = data.get(offset..offset + COUNT).ok_or(Unreadable)?;
    bytes.try_into().map_err(|_| Unreadable)
}

fn long(data: &[u8], offset: usize) -> Result<u32, Unreadable> {
    number(data, offset).map(u32::from_le_bytes)
}

fn short(data: &[u8], offset: usize) -> Result<u16, Unreadable> {
    number(data, offset).map(u16::from_le_bytes)
}

impl Picture {
    /// Reads a file with a bitmap or a PNG.
    pub fn read(data: &[u8], alpha: Alpha) -> Result<Self, Unreadable> {
        match data {
            _ if data.starts_with(PNG) => Self::read_png(data),
            _ if data.starts_with(b"BM") => Self::read_bitmap(data, alpha),
            _ => Err(Unreadable),
        }
    }

    fn read_png(data: &[u8]) -> Result<Self, Unreadable> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|_| Unreadable)?;
        let mut bytes = vec![0; reader.output_buffer_size().ok_or(Unreadable)?];
        let info = reader.next_frame(&mut bytes).map_err(|_| Unreadable)?;
        bytes.truncate(info.buffer_size());
        let dots = match info.color_type {
            png::ColorType::Rgba => bytes,
            png::ColorType::Rgb => bytes
                .chunks_exact(3)
                .flat_map(|dot| [dot[0], dot[1], dot[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => bytes
                .chunks_exact(2)
                .flat_map(|dot| [dot[0], dot[0], dot[0], dot[1]])
                .collect(),
            png::ColorType::Grayscale => bytes
                .iter()
                .flat_map(|gray| [*gray, *gray, *gray, 255])
                .collect(),
            png::ColorType::Indexed => return Err(Unreadable),
        };
        Ok(Self {
            width: info.width,
            height: info.height,
            dots,
        })
    }

    fn read_bitmap(data: &[u8], alpha: Alpha) -> Result<Self, Unreadable> {
        let start = long(data, 10)? as usize;
        let info = data.get(HEADER..).ok_or(Unreadable)?;
        let (size, width, height) = (long(info, 0)? as usize, long(info, 4)?, long(info, 8)?);
        let is_from_top = (height as i32) < 0;
        let height = (height as i32).unsigned_abs();
        let (depth, compression) = (short(info, 14)?, long(info, 16)?);
        const NONE: u32 = 0;
        const BIT_FIELDS: u32 = 3;
        if size < 40
            || !matches!(compression, NONE | BIT_FIELDS)
            || width == 0
            || height == 0
            || width > 1 << 15
            || height > 1 << 15
        {
            return Err(Unreadable);
        }
        let masks = match (compression, depth) {
            (BIT_FIELDS, _) => [long(info, 40)?, long(info, 44)?, long(info, 48)?],
            (_, 16) => [0x7C00, 0x03E0, 0x001F],
            _ => [0x00FF_0000, 0x0000_FF00, 0x0000_00FF],
        };
        let colors = match long(info, 32)? {
            0 => 1 << depth.min(8),
            count => count.min(256) as usize,
        };
        let palette = info.get(size..).ok_or(Unreadable)?;
        let bits = usize::from(depth);
        let stride = (width as usize * bits).div_ceil(32) * 4;
        let rows = data.get(start..).ok_or(Unreadable)?;
        if rows.len() < stride * height as usize {
            return Err(Unreadable);
        }
        let part = |value: u32, mask: u32| {
            if mask == 0 {
                return 0;
            }
            let most = u64::from(mask >> mask.trailing_zeros());
            let value = u64::from((value & mask) >> mask.trailing_zeros());
            (value * 255 / most) as u8
        };
        let mut dots = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height as usize {
            let row = match is_from_top {
                true => y,
                false => height as usize - 1 - y,
            };
            let row = &rows[row * stride..][..stride];
            for x in 0..width as usize {
                let dot = match depth {
                    1 | 4 | 8 => {
                        let shift = 8 - bits - (x * bits) % 8;
                        let index = usize::from(row[x * bits / 8] >> shift) & ((1 << bits) - 1);
                        if index >= colors {
                            return Err(Unreadable);
                        }
                        let color = long(palette, index * 4)?;
                        [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255]
                    }
                    16 => {
                        let value = u32::from(short(row, x * 2)?);
                        let [red, green, blue] = masks.map(|mask| part(value, mask));
                        [red, green, blue, 255]
                    }
                    24 => [row[x * 3 + 2], row[x * 3 + 1], row[x * 3], 255],
                    32 => {
                        let value = long(row, x * 4)?;
                        let [red, green, blue] = masks.map(|mask| part(value, mask));
                        let opacity = match alpha {
                            Alpha::Ignored => 255,
                            _ => (value >> 24) as u8,
                        };
                        let restore = |color: u8| match alpha {
                            Alpha::Premultiplied if opacity > 0 => {
                                (u32::from(color) * 255 / u32::from(opacity)).min(255) as u8
                            }
                            _ => color,
                        };
                        [restore(red), restore(green), restore(blue), opacity]
                    }
                    _ => return Err(Unreadable),
                };
                dots.extend(dot);
            }
        }
        Ok(Self {
            width,
            height,
            dots,
        })
    }

    /// A picture in one color.
    pub fn filled(width: u32, height: u32, [red, green, blue]: [u8; 3]) -> Self {
        let count = width as usize * height as usize;
        Self {
            width,
            height,
            dots: [red, green, blue, 255].repeat(count),
        }
    }

    /// The color of a dot.
    pub fn dot(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let start = (y as usize * self.width as usize + x as usize) * 4;
        self.dots.get(start..start + 4)?.try_into().ok()
    }

    /// Changes the color of a dot.
    pub fn set_dot(&mut self, x: u32, y: u32, dot: [u8; 4]) {
        if x < self.width && y < self.height {
            let start = (y as usize * self.width as usize + x as usize) * 4;
            self.dots[start..start + 4].copy_from_slice(&dot);
        }
    }

    /// The same picture with another size. What is new has one color.
    pub fn resized(&self, width: u32, height: u32, color: [u8; 3]) -> Self {
        let mut out = Self::filled(width, height, color);
        for y in 0..height.min(self.height) {
            for x in 0..width.min(self.width) {
                if let Some(dot) = self.dot(x, y) {
                    out.set_dot(x, y, dot);
                }
            }
        }
        out
    }

    /// Writes the picture as a file with a bitmap of 32 bits for each dot. It has no alpha.
    pub fn to_bitmap(&self) -> Vec<u8> {
        const INFO: u32 = 40;
        let start = HEADER as u32 + INFO;
        let length = self.dots.len() as u32;
        let mut out = b"BM".to_vec();
        for part in [start + length, 0, start, INFO, self.width, self.height] {
            out.extend(part.to_le_bytes());
        }
        out.extend([1, 0, 32, 0]);
        for part in [0, length, 0, 0, 0, 0] {
            out.extend(u32::to_le_bytes(part));
        }
        let row = (self.width as usize * 4).max(1);
        for row in self.dots.chunks_exact(row).rev() {
            for dot in row.chunks_exact(4) {
                out.extend([dot[2], dot[1], dot[0], 0]);
            }
        }
        out
    }

    /// Writes the picture as a PNG.
    pub fn to_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        // Writing to memory only fails when the size is wrong, which leaves an empty picture.
        let written = encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&self.dots));
        if written.is_err() {
            out.clear();
        }
        out
    }
}

/// The size of a picture, without reading all of it.
pub fn size(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(PNG) {
        let part = |offset| number(data, offset).map(u32::from_be_bytes).ok();
        return Some((part(16)?, part(20)?));
    }
    if !data.starts_with(b"BM") {
        return None;
    }
    let part = |offset| long(data, offset).ok();
    Some((part(HEADER + 4)?, (part(HEADER + 8)? as i32).unsigned_abs()))
}

/// Chooses the picture for a place by their sizes: the first of those with the nearest area.
pub fn choose(sizes: &[(u32, u32)], place: (u32, u32)) -> Option<usize> {
    let area = |(width, height): (u32, u32)| u64::from(width) * u64::from(height);
    (0..sizes.len()).min_by_key(|index| area(sizes[*index]).abs_diff(area(place)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap(depth: u16, palette: &[u8], rows: &[u8]) -> Vec<u8> {
        let mut out = b"BM".to_vec();
        out.extend([0; 8]);
        out.extend((54 + palette.len() as u32).to_le_bytes());
        out.extend(40_u32.to_le_bytes());
        out.extend(2_u32.to_le_bytes());
        out.extend(2_u32.to_le_bytes());
        out.extend(1_u16.to_le_bytes());
        out.extend(depth.to_le_bytes());
        out.extend([0; 24]);
        out.extend(palette);
        out.extend(rows);
        out
    }

    #[test]
    fn rows_of_a_bitmap_start_at_the_bottom() {
        let rows = [
            1, 2, 3, 4, 5, 6, 0, 0, // The lower row, blue first.
            7, 8, 9, 10, 11, 12, 0, 0,
        ];
        let picture = Picture::read(&bitmap(24, &[], &rows), Alpha::Ignored).unwrap();
        assert_eq!((picture.width, picture.height), (2, 2));
        assert_eq!(picture.dots[..8], [9, 8, 7, 255, 12, 11, 10, 255]);
        assert_eq!(picture.dots[8..], [3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn a_bitmap_can_have_a_palette() {
        let mut palette = [0; 1024];
        palette[4..8].copy_from_slice(&[30, 20, 10, 0]);
        let data = bitmap(8, &palette, &[1, 0, 0, 0, 0, 1, 0, 0]);
        let picture = Picture::read(&data, Alpha::Ignored).unwrap();
        assert_eq!(picture.dots[4..8], [10, 20, 30, 255]);
        assert_eq!(picture.dots[8..12], [10, 20, 30, 255]);
    }

    #[test]
    fn alpha_is_only_used_where_it_is_defined() {
        let rows = [50_u8, 50, 50, 128].repeat(4);
        let data = bitmap(32, &[], &rows);
        let first = |alpha| Picture::read(&data, alpha).unwrap().dots[..4].to_vec();
        assert_eq!(first(Alpha::Ignored), [50, 50, 50, 255]);
        assert_eq!(first(Alpha::Defined), [50, 50, 50, 128]);
        assert_eq!(first(Alpha::Premultiplied), [99, 99, 99, 128]);
    }

    #[test]
    fn a_picture_survives_as_png() {
        let picture = Picture {
            width: 2,
            height: 1,
            dots: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        let data = picture.to_png();
        assert_eq!(size(&data), Some((2, 1)));
        assert_eq!(Picture::read(&data, Alpha::Ignored), Ok(picture));
        assert_eq!(Picture::read(&data[..20], Alpha::Ignored), Err(Unreadable));
    }

    #[test]
    fn chooses_by_area() {
        let sizes = [(10, 10), (20, 20), (30, 30)];
        assert_eq!(choose(&sizes, (14, 14)), Some(0));
        assert_eq!(choose(&sizes, (18, 18)), Some(1));
        assert_eq!(choose(&sizes, (90, 90)), Some(2));
        assert_eq!(choose(&[], (90, 90)), None);
    }

    #[test]
    fn writes_bitmaps() {
        let mut picture = Picture::filled(3, 2, [1, 2, 3]);
        picture.set_dot(2, 1, [9, 8, 7, 255]);
        assert_eq!(picture.dot(2, 1), Some([9, 8, 7, 255]));
        assert_eq!(picture.dot(3, 1), None);
        let read = Picture::read(&picture.to_bitmap(), Alpha::Ignored).unwrap();
        assert_eq!(read, picture);
    }
}
