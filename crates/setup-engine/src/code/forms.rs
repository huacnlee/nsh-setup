// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The functions that work with windows, pages, fonts and other objects.

use pascal_script::vm::{ObjectRef, Value};
use setup_forms::{Data, Id, ImageBox, images, picture};
use setup_win::{
    browse::FileQuestion,
    dialogs,
    icons::{self, Icon},
};

use super::{
    call::{Answer, Call, DONE, Function, answer},
    classes::{self, pages},
};
use crate::{Error, Result, app::App, forms::NO_COLOR};

impl App {
    /// Finds out how windows look, when nothing had to know it before.
    fn ensure_style(&mut self) {
        let has_form = {
            let forms = self.ui.get();
            forms.wizard.is_some() || forms.uninstaller.is_some()
        };
        if !has_form {
            self.set_style();
        }
    }
}

fn object(call: &Call<'_>, index: usize) -> Result<ObjectRef> {
    let value = call.args.get(index).and_then(Value::as_object);
    value
        .filter(|object| *object != ObjectRef::NIL)
        .ok_or_else(|| "Null pointer exception".into())
}

/// Shows an icon in a control, which takes its size.
fn show_icon(call: &mut Call<'_>, is_stock: bool) -> Answer {
    /// The space around the picture of a button.
    const BORDER: i32 = 4;
    let object = object(call, 0)?;
    let id = call.control_id(object)?;
    let is_button = call.ui.get().tree[id].kind == setup_forms::Kind::BitmapButton;
    let border = if is_button { BORDER } else { 0 };
    let bounds = call.ui.get().tree[id].bounds;
    let sizes = call.items(3);
    let fits = |size: &i64| i64::from(bounds.width) >= *size && i64::from(bounds.height) >= *size;
    let size = match sizes.iter().filter_map(Value::as_int).rev().find(fits) {
        Some(size) if size != 0 => size as i32,
        _ => bounds.width.min(bounds.height),
    };
    let icon = match is_stock {
        true => icons::stock(call.int(1), size),
        false => icons::read(&call.text(1), size),
    };
    let Some(Icon {
        width,
        height,
        dots,
    }) = icon
    else {
        return answer(false);
    };
    let mut bounds = bounds;
    (bounds.width, bounds.height) = match is_stock {
        true => (size + border, size + border),
        false => (width as i32 + border, height as i32 + border),
    };
    let color = call.long(2);
    let picture = picture::Picture {
        width,
        height,
        dots,
    };
    call.show_own_picture(id, bounds, color, picture)?;
    answer(true)
}

/// `WizardSetBackImage`
fn set_back_image(call: &mut Call<'_>) -> Answer {
    let pictures: Vec<picture::Picture> = call
        .items(0)
        .iter()
        .filter_map(Value::as_object)
        .map(|object| call.picture(object))
        .collect::<Result<_>>()?;
    let form = match call.is_uninstaller {
        true => uninstall_form(call)?,
        false => wizard_form(call)?,
    };
    if call.setup.header.wizard_back_color == NO_COLOR {
        return Err(call
            .internal_error(
                "Cannot set a background image at this time: custom wizard background not active",
            )
            .into());
    }
    let (stretches, is_centered, opacity) = (call.flag(1), call.flag(2), call.long(3) as u8);
    let mut forms = call.ui.change();
    let place = forms.tree[form].bounds;
    let place = (place.width.unsigned_abs(), place.height.unsigned_abs());
    let sizes: Vec<_> = pictures.iter().map(|own| (own.width, own.height)).collect();
    let chosen = picture::choose(&sizes, place);
    if let Some(index) = chosen {
        forms.set_image(images::WIZARD_BACK, &pictures[index]);
    }
    if let Data::Form { back_image, .. } = &mut forms.tree[form].data {
        *back_image = ImageBox {
            image: chosen.map(|_| images::WIZARD_BACK),
            stretches,
            is_centered,
            opacity,
            ..ImageBox::default()
        };
    }
    forms.show();
    DONE
}

fn wizard_form(app: &App) -> Result<Id> {
    app.check_wizard()?;
    let form = app.ui.get().wizard.as_ref().map(|form| form.form);
    form.ok_or_else(|| app.internal_error("The wizard has no window"))
}

fn uninstall_form(app: &App) -> Result<Id> {
    let form = app.ui.get().uninstaller.as_ref().map(|form| form.form);
    form.ok_or_else(|| {
        app.internal_error(
            "An attempt was made to access UninstallProgressForm before it has been created",
        )
    })
}

/// `GetOpenFileNameMulti`
fn ask_for_files(call: &mut Call<'_>) -> Answer {
    let question = FileQuestion {
        prompt: &call.text(0),
        file: "",
        folder: &call.text(2),
        filter: &call.text(3),
        extension: &call.text(4),
        saves: false,
    };
    let files = question.ask_many(dialogs::front_window()).map_err(|code| {
        Error::from(format!("GetOpenFileName failed with error code 0x{code:X}"))
    })?;
    if files.is_empty() {
        return answer(false);
    }
    let list = object(call, 1)?;
    classes::set_strings(call, list, files)?;
    answer(true)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("createcustompage", pages::create),
    ("createdownloadpage", pages::create),
    ("createextractionpage", pages::create),
    ("createinputdirpage", pages::create),
    ("createinputfilepage", pages::create),
    ("createinputoptionpage", pages::create),
    ("createinputquerypage", pages::create),
    ("createoutputmarqueeprogresspage", pages::create),
    ("createoutputmsgmemopage", pages::create),
    ("createoutputmsgpage", pages::create),
    ("createoutputprogresspage", pages::create),
    ("pagefromid", pages::page_from_id),
    ("pageindexfromid", pages::index_from_id),
    ("minimizepathname", pages::minimize_path),
    ("createcustomform", |c| {
        c.ensure_style();
        answer(classes::create_custom_form(c)?)
    }),
    ("scalex", |c| {
        c.ensure_style();
        answer(c.scale().x(c.int(0)))
    }),
    ("scaley", |c| {
        c.ensure_style();
        answer(c.scale().y(c.int(0)))
    }),
    ("getwizardform", |c| {
        let form = wizard_form(c)?;
        answer(c.object_of(form))
    }),
    ("getuninstallprogressform", |c| {
        let form = uninstall_form(c)?;
        answer(c.object_of(form))
    }),
    ("getopenfilenamemulti", ask_for_files),
    ("getsha256ofstream", |c| {
        let stream = object(c, 0)?;
        let digest = classes::digest_of_stream(c, stream)?;
        answer(super::hash::hex(&digest))
    }),
    ("initializebitmapimagefromicon", |c| show_icon(c, false)),
    ("initializebitmapbuttonfromicon", |c| show_icon(c, false)),
    ("initializebitmapimagefromstockicon", |c| show_icon(c, true)),
    ("initializebitmapbuttonfromstockicon", |c| {
        show_icon(c, true)
    }),
    ("wizardsetbackimage", set_back_image),
];
