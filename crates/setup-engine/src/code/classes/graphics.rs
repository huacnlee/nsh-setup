// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Fonts, pens, brushes, and pictures that a script draws on.

use pascal_script::vm::{self, ObjectRef, Value};
use setup_forms::{
    Data, Font as Letters, Id, Metrics, Rect, Weight,
    check_list::TextStyle,
    picture::{Alpha, Picture},
};
use setup_win::canvas::{self, Figure};

use super::{Body, controls::tree_color, is_below, object_at};
use crate::{
    Error, Result,
    app::App,
    code::call::Call,
    delphi::mul_div,
    forms::{NO_COLOR, WindowsMetrics, font as windows_font},
};

type Found = std::result::Result<Option<Value>, vm::Error>;

const BLACK: i32 = 0;
const WHITE: i32 = 0x00FF_FFFF;

/// A font of the script.
#[derive(Clone, Debug)]
pub(super) struct Font {
    letters: Letters,
    pitch: i64,
    dots_per_inch: i32,
}

#[derive(Clone, Debug)]
pub(super) struct Pen {
    color: i32,
    mode: i64,
    style: i64,
    width: i32,
}

#[derive(Clone, Debug)]
pub(super) struct Brush {
    color: i32,
    style: i64,
}

/// What draws on a picture.
#[derive(Debug)]
pub(super) struct Canvas {
    target: ObjectRef,
    position: (i32, i32),
    copy_mode: i64,
}

/// A bitmap or a PNG.
#[derive(Clone, Debug, Default)]
pub(super) struct Graphic {
    picture: Picture,
    /// The file that it was read from, as long as nothing changed.
    file: Option<Vec<u8>>,
    alpha: Alpha,
    /// The control that shows it.
    control: Option<Id>,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            color: BLACK,
            mode: 4,
            style: 0,
            width: 1,
        }
    }
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            color: WHITE,
            style: 0,
        }
    }
}

impl Font {
    pub(super) fn letters(self) -> Letters {
        self.letters
    }

    /// The font that Delphi starts with.
    pub(super) fn new() -> Self {
        let dots_per_inch = WindowsMetrics.dpi();
        Self {
            letters: Letters {
                name: "Segoe UI".to_owned(),
                height: mul_div(9, dots_per_inch, 72),
                ..Letters::default()
            },
            pitch: 0,
            dots_per_inch,
        }
    }
}

/// A color of Windows as a script writes it, and any other as it is.
pub(super) fn script_color(color: i32) -> i32 {
    match color as u32 >> 24 {
        0x80 => color | 0x7F00_0000,
        _ => color,
    }
}

/// The styles of letters as a set.
pub(super) fn style_set(style: TextStyle) -> Value {
    let bits = u8::from(style.is_bold)
        | u8::from(style.is_italic) << 1
        | u8::from(style.is_underlined) << 2
        | u8::from(style.is_struck_out) << 3;
    Value::Set(vec![bits].into())
}

pub(super) fn style_of(value: &Value) -> TextStyle {
    let bits = match value {
        Value::Set(bytes) => bytes.first().copied().unwrap_or_default(),
        _ => 0,
    };
    TextStyle {
        is_bold: bits & 1 != 0,
        is_italic: bits & 2 != 0,
        is_underlined: bits & 4 != 0,
        is_struck_out: bits & 8 != 0,
    }
}

impl App {
    pub(super) fn font(&self, object: ObjectRef) -> Result<Font> {
        match &self.object(object)?.body {
            Body::Font(font) => Ok(font.clone()),
            Body::ControlFont(id) => {
                let pitch = self.object(object)?.values.get("pitch");
                Ok(Font {
                    letters: self.ui.get().tree.font(*id),
                    pitch: pitch.and_then(Value::as_int).unwrap_or_default(),
                    dots_per_inch: WindowsMetrics.dpi(),
                })
            }
            _ => Err(self.internal_error("The object is not a font")),
        }
    }

    fn graphic(&self, object: ObjectRef) -> Result<&Graphic> {
        match &self.object(object)?.body {
            Body::Graphic(graphic) => Ok(graphic),
            _ => Err(self.internal_error("The object is not a picture")),
        }
    }

    /// The picture behind a property of a control.
    pub(super) fn control_picture(
        &mut self,
        object: ObjectRef,
        id: Id,
        is_png: bool,
    ) -> Result<ObjectRef> {
        let (name, class) = match is_png {
            true => ("pngimage", "TPngImage"),
            false => ("bitmap", "TBitmap"),
        };
        let picture = match is_png {
            true => None,
            false => self.ui.get().picture_of(id),
        };
        self.part(object, name, class, || {
            Body::Graphic(Graphic {
                picture: picture.unwrap_or_default(),
                control: Some(id),
                ..Graphic::default()
            })
        })
    }

    /// The dots of a picture object.
    pub(in crate::code) fn picture(&self, object: ObjectRef) -> Result<Picture> {
        Ok(self.graphic(object)?.picture.clone())
    }

    /// Shows a picture in a control of a given size, which it fills.
    pub(in crate::code) fn show_own_picture(
        &mut self,
        id: Id,
        bounds: Rect,
        color: i64,
        picture: Picture,
    ) -> Result<()> {
        let control = self.object_of(id);
        self.change_tree(|tree| {
            tree.set_bounds(id, bounds);
            if let Data::Image(image) = &mut tree[id].data {
                image.stretches = true;
                image.back_color = (color as i32 != NO_COLOR).then(|| tree_color(color));
            }
        });
        let own = self.object_mut(control)?;
        own.values.insert("autosize".into(), 0.into());
        let bitmap = self.control_picture(control, id, false)?;
        self.set_picture(bitmap, picture, None)
    }

    /// Reads a picture into an object.
    fn load(&mut self, object: ObjectRef, bytes: Vec<u8>) -> Result<()> {
        let own = self.object(object)?;
        let is_png = own.class == "TPngImage";
        if !is_png && bytes.len() < 14 {
            return Err("Stream read error".into());
        }
        if is_png != bytes.starts_with(b"\x89PNG") {
            return Err(match is_png {
                true => "The file being readed is not a valid \"Portable Network Graphics\" \
                         image because it contains an invalid header."
                    .into(),
                false => "Bitmap image is not valid".into(),
            });
        }
        let alpha = self.graphic(object)?.alpha;
        let picture =
            Picture::read(&bytes, alpha).map_err(|error| Error::from(error.to_string()))?;
        self.set_picture(object, picture, Some(bytes))
    }

    /// Gives an object another picture, which its control shows as well.
    fn set_picture(
        &mut self,
        object: ObjectRef,
        picture: Picture,
        file: Option<Vec<u8>>,
    ) -> Result<()> {
        let is_png = self.object(object)?.class == "TPngImage";
        let Body::Graphic(graphic) = &mut self.object_mut(object)?.body else {
            return Ok(());
        };
        graphic.picture = picture;
        graphic.file = file;
        let Some(id) = graphic.control else {
            return Ok(());
        };
        if is_png {
            // The control takes its bitmap from it.
            let picture = self.graphic(object)?.picture.clone();
            let control = self.object_of(id);
            let bitmap = self.control_picture(control, id, false)?;
            if let Body::Graphic(own) = &mut self.object_mut(bitmap)?.body {
                own.alpha = Alpha::Defined;
            }
            return self.set_picture(bitmap, picture, None);
        }
        self.show_picture(id)
    }

    /// Shows the bitmap of a control, after the script changed it or what belongs to it.
    pub(super) fn show_picture(&mut self, id: Id) -> Result<()> {
        let control = self.object_of(id);
        let bitmap = self.control_picture(control, id, false)?;
        let mut picture = self.graphic(bitmap)?.picture.clone();
        let own = self.object(control)?;
        let number = |name: &str, default| {
            let value = own.values.get(name).and_then(Value::as_int);
            value.map_or(default, |value| value as i32)
        };
        let is_auto_size = number("autosize", 0) != 0;
        let (from, to) = (
            number("replacecolor", NO_COLOR),
            number("replacewithcolor", NO_COLOR),
        );
        if from != NO_COLOR && to != NO_COLOR {
            let (from, to) = (canvas::color(from), canvas::color(to));
            let [from, to] = [from, to].map(u32::to_le_bytes);
            for dot in picture.dots.chunks_exact_mut(4) {
                if dot[..3] == from[..3] {
                    dot[..3].copy_from_slice(&to[..3]);
                }
            }
        }
        let mut forms = self.ui.change();
        if is_auto_size && picture.width > 0 && picture.height > 0 {
            let mut bounds = forms.tree[id].bounds;
            // A button keeps two pixels around its picture for the focus.
            let edge = match forms.tree[id].kind {
                setup_forms::Kind::BitmapButton => 4,
                _ => 0,
            };
            bounds.width = picture.width as i32 + edge;
            bounds.height = picture.height as i32 + edge;
            forms.tree.set_bounds(id, bounds);
        }
        forms.set_picture(id, &picture);
        Ok(())
    }

    fn canvas(&self, object: ObjectRef) -> Result<&Canvas> {
        match &self.object(object)?.body {
            Body::Canvas(canvas) => Ok(canvas),
            _ => Err(self.internal_error("The object is not a canvas")),
        }
    }

    fn canvas_font(&mut self, object: ObjectRef) -> Result<ObjectRef> {
        let font = Font::new();
        self.part(object, "font", "TFont", || Body::Font(font))
    }

    fn canvas_pen(&mut self, object: ObjectRef) -> Result<ObjectRef> {
        self.part(object, "pen", "TPen", || Body::Pen(Pen::default()))
    }

    fn canvas_brush(&mut self, object: ObjectRef) -> Result<ObjectRef> {
        self.part(object, "brush", "TBrush", || Body::Brush(Brush::default()))
    }

    fn draw(&mut self, object: ObjectRef, figure: Figure<'_>) -> Result<()> {
        let target = self.canvas(object)?.target;
        let (pen, brush) = (self.canvas_pen(object)?, self.canvas_brush(object)?);
        let Body::Pen(pen) = self.object(pen)?.body.clone_pen() else {
            return Ok(());
        };
        let Body::Brush(brush) = self.object(brush)?.body.clone_pen() else {
            return Ok(());
        };
        let mut picture = self.graphic(target)?.picture.clone();
        const MODES: [i32; 16] = [1, 16, 11, 6, 13, 4, 14, 5, 12, 3, 15, 2, 9, 8, 7, 10];
        const HATCHES: [usize; 6] = [0, 1, 2, 3, 4, 5];
        let own_pen = canvas::Pen {
            color: pen.color,
            style: pen.style as i32,
            width: pen.width,
            mode: MODES.get(pen.mode as usize).copied().unwrap_or(MODES[4]),
        };
        let own_brush = canvas::Brush {
            color: brush.color,
            hatch: usize::try_from(brush.style - 2)
                .ok()
                .and_then(|index| HATCHES.get(index).copied()),
            is_clear: brush.style == 1,
        };
        let size = (picture.width, picture.height);
        if canvas::draw(size, &mut picture.dots, own_pen, own_brush, figure) {
            self.set_picture(target, picture, None)?;
        }
        Ok(())
    }
}

impl Body {
    /// A copy of a pen or a brush.
    fn clone_pen(&self) -> Self {
        match self {
            Self::Pen(pen) => Self::Pen(pen.clone()),
            Self::Brush(brush) => Self::Brush(brush.clone()),
            _ => Self::None,
        }
    }
}

pub(super) fn canvas_method(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    fn numbers<const COUNT: usize>(call: &Call<'_>) -> [i32; COUNT] {
        std::array::from_fn(|index| call.int(index))
    }
    let position = call.canvas(object)?.position;
    let move_to = |call: &mut Call<'_>, to| -> Result<()> {
        if let Body::Canvas(canvas) = &mut call.object_mut(object)?.body {
            canvas.position = to;
        }
        Ok(())
    };
    match key {
        "arc" => {
            let figure = Figure::Arc(numbers(call));
            call.draw(object, figure)?;
        }
        "chord" => {
            let figure = Figure::Chord(numbers(call));
            call.draw(object, figure)?;
        }
        "pie" => {
            let figure = Figure::Pie(numbers(call));
            call.draw(object, figure)?;
        }
        "ellipse" => {
            let figure = Figure::Ellipse(numbers(call));
            call.draw(object, figure)?;
        }
        "rectangle" => {
            let figure = Figure::Rectangle(numbers(call));
            call.draw(object, figure)?;
        }
        "roundrect" => {
            let figure = Figure::RoundRect(numbers(call));
            call.draw(object, figure)?;
        }
        "fillrect" => {
            let parts = call.items(0);
            let part = |index: usize| {
                let value = parts.get(index).and_then(Value::as_int);
                value.unwrap_or_default() as i32
            };
            call.draw(object, Figure::Fill([part(0), part(1), part(2), part(3)]))?;
        }
        "floodfill" => {
            let [x, y, color, style] = numbers(call);
            call.draw(object, Figure::Flood(x, y, color, style != 0))?;
        }
        "moveto" => {
            let [x, y] = numbers(call);
            move_to(call, (x, y))?;
        }
        "lineto" => {
            let [x, y] = numbers(call);
            call.draw(object, Figure::Line([position.0, position.1, x, y]))?;
            move_to(call, (x, y))?;
        }
        "refresh" => {}
        "textout" => {
            let (x, y, text) = (call.int(0), call.int(1), call.text(2));
            let font = call.canvas_font(object)?;
            let font = call.font(font)?.letters;
            let figure = Figure::Text(x, y, &text, windows_font(&font), font.color);
            call.draw(object, figure)?;
            let width = setup_win::fonts::size(windows_font(&font), &text, None).0;
            move_to(call, (x + width, y))?;
        }
        "textheight" | "textwidth" => {
            let font = call.canvas_font(object)?;
            let font = call.font(font)?.letters;
            let size = setup_win::fonts::size(windows_font(&font), &call.text(0), None);
            return Ok(Some(Value::from(match key {
                "textwidth" => size.0,
                _ => size.1,
            })));
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::None))
}

pub(super) fn graphic_method(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    let file = |call: &Call<'_>| -> Result<Vec<u8>> {
        let is_png = call.object(object)?.class == "TPngImage";
        let graphic = call.graphic(object)?;
        Ok(match (&graphic.file, is_png) {
            (Some(file), _) => file.clone(),
            (None, true) => graphic.picture.to_png(),
            (None, false) => graphic.picture.to_bitmap(),
        })
    };
    match key {
        "loadfromfile" => {
            let bytes = super::streams::read_file(&call.text(0))?;
            call.load(object, bytes)?;
        }
        "savetofile" => super::streams::write_file(&call.text(0), &file(call)?)?,
        "loadfromstream" => {
            let stream = object_at(call, 0);
            let mut bytes = call.stream(stream)?.rest()?;
            let end = end_of_picture(&bytes);
            call.stream(stream)?.go_back(bytes.len() - end)?;
            bytes.truncate(end);
            call.load(object, bytes)?;
        }
        "savetostream" => {
            let bytes = file(call)?;
            let stream = object_at(call, 0);
            call.stream(stream)?.put(&bytes)?;
        }
        _ => return Ok(None),
    }
    Ok(Some(Value::None))
}

/// Where a picture ends in the bytes that it starts.
fn end_of_picture(bytes: &[u8]) -> usize {
    const END: &[u8] = b"IEND";
    if bytes.starts_with(b"BM") {
        let size = bytes.get(2..6).and_then(|size| size.try_into().ok());
        let size = size.map_or(0, u32::from_le_bytes) as usize;
        return match size {
            0 => bytes.len(),
            size => size.min(bytes.len()),
        };
    }
    let end = bytes.windows(END.len()).position(|window| window == END);
    // Four bytes with a check sum follow.
    end.map_or(bytes.len(), |end| (end + END.len() + 4).min(bytes.len()))
}

pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    match &call.object(object)?.body {
        Body::Pen(pen) => {
            return Ok(Some(match key {
                "color" => Value::from(pen.color),
                "mode" => Value::from(pen.mode),
                "style" => Value::from(pen.style),
                "width" => Value::from(pen.width),
                _ => return Ok(None),
            }));
        }
        Body::Brush(brush) => {
            return Ok(Some(match key {
                "color" => Value::from(brush.color),
                "style" => Value::from(brush.style),
                _ => return Ok(None),
            }));
        }
        Body::Canvas(canvas) => {
            let (copy_mode, target) = (canvas.copy_mode, canvas.target);
            return Ok(Some(match key {
                "font" => call.canvas_font(object)?.into(),
                "pen" => call.canvas_pen(object)?.into(),
                "brush" => call.canvas_brush(object)?.into(),
                "copymode" => copy_mode.into(),
                "pixels" => {
                    let (x, y) = (call.int(0), call.int(1));
                    let place = u32::try_from(x).ok().zip(u32::try_from(y).ok());
                    let picture = &call.graphic(target)?.picture;
                    let dot = place.and_then(|(x, y)| picture.dot(x, y));
                    // `CLR_INVALID` is there for places outside.
                    dot.map_or(-1, |[red, green, blue, _]| {
                        i32::from_le_bytes([red, green, blue, 0])
                    })
                    .into()
                }
                _ => return Ok(None),
            }));
        }
        Body::Graphic(graphic) => {
            return Ok(Some(match key {
                "width" => graphic.picture.width.into(),
                "height" => graphic.picture.height.into(),
                "empty" => (graphic.picture.width == 0 || graphic.picture.height == 0).into(),
                "alphaformat" => (graphic.alpha as i64).into(),
                "canvas" => {
                    let part = call.part(object, "canvas", "TCanvas", || {
                        Body::Canvas(Canvas {
                            target: object,
                            position: (0, 0),
                            copy_mode: 0x00CC_0020,
                        })
                    })?;
                    part.into()
                }
                _ => return Ok(None),
            }));
        }
        _ => {}
    }
    let font = call.font(object)?;
    let letters = &font.letters;
    Ok(Some(match key {
        "color" => script_color(letters.color).into(),
        "height" => (-letters.height).into(),
        "size" => mul_div(letters.height, 72, font.dots_per_inch).into(),
        "name" => letters.name.as_str().into(),
        "pitch" => font.pitch.into(),
        "pixelsperinch" => font.dots_per_inch.into(),
        "style" => style_set(TextStyle {
            is_bold: letters.weight == Weight::Bold,
            is_italic: letters.is_italic,
            is_underlined: letters.is_underlined,
            is_struck_out: letters.is_struck_out,
        }),
        _ => return Ok(None),
    }))
}

pub(super) fn set(
    call: &mut Call<'_>,
    object: ObjectRef,
    key: &str,
) -> std::result::Result<bool, vm::Error> {
    let value = call.long(0);
    match &mut call.object_mut(object)?.body {
        Body::Pen(pen) => {
            match key {
                "color" => pen.color = value as i32,
                "mode" => pen.mode = value,
                "style" => pen.style = value,
                "width" => pen.width = value.max(0) as i32,
                _ => return Ok(false),
            }
            call.fire_object(object, "onchange")?;
            return Ok(true);
        }
        Body::Brush(brush) => {
            match key {
                "color" => brush.color = value as i32,
                "style" => brush.style = value,
                _ => return Ok(false),
            }
            call.fire_object(object, "onchange")?;
            return Ok(true);
        }
        Body::Canvas(canvas) => {
            let target = canvas.target;
            match key {
                "copymode" => canvas.copy_mode = value,
                "pixels" => {
                    let (x, y, color) = (call.int(0), call.int(1), call.int(2));
                    let [red, green, blue, _] = canvas::color(color).to_le_bytes();
                    let mut picture = call.graphic(target)?.picture.clone();
                    if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) {
                        picture.set_dot(x, y, [red, green, blue, 255]);
                    }
                    call.set_picture(target, picture, None)?;
                }
                _ => return Ok(false),
            }
            return Ok(true);
        }
        Body::Graphic(graphic) => {
            match key {
                "width" | "height" if graphic.file.is_none() || graphic.control.is_some() => {}
                "width" | "height" => {}
                "alphaformat" => {
                    graphic.alpha = match value {
                        1 => Alpha::Defined,
                        2 => Alpha::Premultiplied,
                        _ => Alpha::Ignored,
                    };
                    if let Some(file) = graphic.file.clone() {
                        call.load(object, file)?;
                    }
                    return Ok(true);
                }
                _ => return Ok(false),
            }
            if call.object(object)?.class == "TPngImage" {
                return Ok(false);
            }
            let picture = &call.graphic(object)?.picture;
            let size = value.max(0) as u32;
            let picture = match key {
                "width" => picture.resized(size, picture.height, [255; 3]),
                _ => picture.resized(picture.width, size, [255; 3]),
            };
            call.set_picture(object, picture, None)?;
            call.fire_object(object, "onchange")?;
            return Ok(true);
        }
        _ => {}
    }
    let mut font = call.font(object)?;
    let letters = &mut font.letters;
    let height = |height: i32| match height {
        // Letters are lower than their cell by the space above them.
        1.. => {
            let probe = Letters {
                height,
                ..Letters::default()
            };
            let cell = WindowsMetrics.base_units(&probe).1.max(1);
            mul_div(height, height, cell)
        }
        _ => -height,
    };
    match key {
        "color" => letters.color = value as i32,
        "height" => letters.height = height(value as i32),
        "size" => letters.height = height(-mul_div(value as i32, font.dots_per_inch, 72)),
        "name" => letters.name = call.text(0),
        "pitch" => font.pitch = value,
        "pixelsperinch" => font.dots_per_inch = value as i32,
        "style" => {
            let style = style_of(&call.args[0]);
            letters.weight = match style.is_bold {
                true => Weight::Bold,
                false => Weight::Normal,
            };
            letters.is_italic = style.is_italic;
            letters.is_underlined = style.is_underlined;
            letters.is_struck_out = style.is_struck_out;
        }
        _ => return Ok(false),
    }
    set_font(call, object, font)?;
    Ok(true)
}

fn set_font(call: &mut Call<'_>, object: ObjectRef, font: Font) -> Result<()> {
    let own = call.object_mut(object)?;
    match &mut own.body {
        Body::Font(own) => *own = font,
        Body::ControlFont(id) => {
            let id = *id;
            own.values.insert("pitch".to_owned(), font.pitch.into());
            call.set_control_font(id, Some(font.letters));
        }
        _ => {}
    }
    call.fire_object(object, "onchange")
}

pub(super) fn assign(call: &mut Call<'_>, object: ObjectRef, source: ObjectRef) -> Result<bool> {
    if let Ok(font) = call.font(source) {
        if call.font(object).is_err() {
            return Ok(false);
        }
        set_font(call, object, font)?;
        return Ok(true);
    }
    let Some(from) = call.code.objects.get(source) else {
        // Nothing instead of a picture makes it empty.
        if call.graphic(object).is_err() || source != ObjectRef::NIL {
            return Ok(false);
        }
        call.set_picture(object, Picture::default(), None)?;
        return Ok(true);
    };
    let is_png = is_below(from.class, "TPngImage");
    match (&from.body, &call.object(object)?.body) {
        (Body::Pen(_), Body::Pen(_)) | (Body::Brush(_), Body::Brush(_)) => {
            let copy = from.body.clone_pen();
            call.object_mut(object)?.body = copy;
            call.fire_object(object, "onchange")?;
            Ok(true)
        }
        (Body::Graphic(from), Body::Graphic(own)) => {
            let (picture, file, alpha) = (from.picture.clone(), from.file.clone(), from.alpha);
            let control = own.control;
            let same = is_png == is_below(call.object(object)?.class, "TPngImage");
            if let Body::Graphic(own) = &mut call.object_mut(object)?.body {
                own.alpha = match is_png {
                    true => Alpha::Defined,
                    false => alpha,
                };
                own.control = control;
            }
            call.set_picture(object, picture, file.filter(|_| same))?;
            call.fire_object(object, "onchange")?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

impl App {
    /// Changes the font of a control, and the sizes that follow it.
    pub(super) fn set_control_font(&mut self, id: Id, font: Option<Letters>) {
        let ui = self.ui.clone();
        let mut forms = ui.change();
        forms.tree[id].font = font;
        self.font_changed(&mut forms, id);
        forms.touch();
    }

    /// Adjusts a control and those in it after their font changed.
    pub(super) fn font_changed(&self, forms: &mut crate::forms::Forms, id: Id) {
        let mut rest = vec![id];
        while let Some(id) = rest.pop() {
            let tree = &mut forms.tree;
            let children = tree[id].children.iter().copied();
            rest.extend(children.filter(|child| tree[*child].font.is_none()));
            match tree[id].data {
                // An empty one keeps the size that it was created with.
                Data::Text { .. }
                    if tree[id].text.is_empty()
                        && (tree[id].class == "TLabel"
                            || tree[id].kind == setup_forms::Kind::LinkLabel) => {}
                Data::Text { .. } => tree.adjust_label(id, &WindowsMetrics),
                Data::Edit { .. } | Data::List(_)
                    if matches!(
                        tree[id].kind,
                        setup_forms::Kind::Edit | setup_forms::Kind::ComboBox
                    ) && self.follows_font(id) =>
                {
                    let height = WindowsMetrics.base_units(&tree.font(id)).1 + 8;
                    let mut bounds = tree[id].bounds;
                    bounds.height = height;
                    tree.set_bounds(id, bounds);
                }
                _ => {}
            }
        }
    }

    /// Whether the height of a box for text follows its font.
    fn follows_font(&self, id: Id) -> bool {
        let object = self.code.objects.controls.get(&id);
        let object = object.and_then(|object| self.code.objects.get(*object));
        object.is_some_and(|object| {
            let value = object.values.get("autosize").and_then(Value::as_bool);
            value.unwrap_or(true)
        })
    }
}
