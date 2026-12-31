// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The images of the wizard.

use iss::color;
use setup_format::model::DarkStyle;

use crate::{
    compiler::{Compiler, same_text, wildcards},
    error::{Result, abort, message},
    path,
};

const WIZARD_IMAGE: &[u8] = include_bytes!("../assets/WizardImage150.png");
const WIZARD_IMAGE_DARK: &[u8] = include_bytes!("../assets/WizardImage150_Dark.png");
const SMALL_IMAGE: &[u8] = include_bytes!("../assets/WizardSmallImage250.png");
const SMALL_IMAGE_DARK: &[u8] = include_bytes!("../assets/WizardSmallImage250_Dark.png");

/// The background of the default image in dark mode.
const DARK_BACK_COLOR: i32 = 0x3f_3a2e;
const LIGHT_BACK_COLOR: i32 = 0xf9_f3e8;

/// An image directive, with the default that applies when the script does not have it.
struct Directive<'a> {
    name: &'a str,
    color_name: &'a str,
    back_image_name: &'a str,
    files: &'a str,
    default_image: &'static [u8],
    default_color: i32,
}

impl Compiler<'_> {
    /// Reads the images for the wizard, and settles the colors behind them.
    pub(crate) fn read_wizard_images(&mut self) -> Result<()> {
        self.read_images_of_mode(false)?;
        if self.setup.header.wizard_dark_style == DarkStyle::Dynamic {
            self.read_images_of_mode(true)?;
        }
        Ok(())
    }

    /// Reads the images for the installer's mode, or those that it uses while Windows is in dark mode.
    fn read_images_of_mode(&mut self, dynamic_dark: bool) -> Result<()> {
        let is_dark = dynamic_dark || self.setup.header.wizard_dark_style == DarkStyle::Dark;
        let suffix = if dynamic_dark { "DynamicDark" } else { "" };
        let mut files = if dynamic_dark {
            self.settings.wizard_dark.clone()
        } else {
            self.settings.wizard.clone()
        };
        if !dynamic_dark {
            self.rename_image(
                &mut files.image,
                "WizModernImage.bmp",
                "WizClassicImage.bmp",
            );
            self.rename_image(
                &mut files.small_image,
                "WizModernSmallImage.bmp",
                "WizClassicSmallImage.bmp",
            );
        }
        let default_color = match self.settings.special_style {
            Some("slate") if !dynamic_dark => 0xe2_d2bc,
            Some("stellar") if !dynamic_dark => 0xe2_c0a7,
            Some("zircon") if !dynamic_dark => 0xee_ead0,
            _ if is_dark => DARK_BACK_COLOR,
            _ => LIGHT_BACK_COLOR,
        };
        let back_image_name = format!("WizardBackImageFile{suffix}");

        let (image, image_color) = self.read_image(&Directive {
            name: &format!("WizardImageFile{suffix}"),
            color_name: &format!("WizardImageBackColor{suffix}"),
            back_image_name: &back_image_name,
            files: &files.image,
            default_image: if is_dark {
                WIZARD_IMAGE_DARK
            } else {
                WIZARD_IMAGE
            },
            default_color,
        })?;
        let (small, small_color) = self.read_image(&Directive {
            name: &format!("WizardSmallImageFile{suffix}"),
            color_name: &format!("WizardSmallImageBackColor{suffix}"),
            back_image_name: &back_image_name,
            files: &files.small_image,
            default_image: if is_dark {
                SMALL_IMAGE_DARK
            } else {
                SMALL_IMAGE
            },
            default_color: color::NONE,
        })?;
        let back = if self.has_directive(&back_image_name) {
            self.at_directive(&back_image_name);
            self.status(&message!(STATUS_READING_FILE, back_image_name))?;
            self.read_image_files(&back_image_name, &files.back_image)?
        } else {
            Vec::new()
        };
        self.at_no_line();

        let (images, header) = (&mut self.setup.images, &mut self.setup.header);
        if dynamic_dark {
            images.wizard_dynamic_dark = image;
            images.wizard_small_dynamic_dark = small;
            images.wizard_back_dynamic_dark = back;
            set(
                &mut header.wizard_image_back_color_dynamic_dark,
                image_color,
            );
            set(
                &mut header.wizard_small_image_back_color_dynamic_dark,
                small_color,
            );
        } else {
            images.wizard = image;
            images.wizard_small = small;
            images.wizard_back = back;
            set(&mut header.wizard_image_back_color, image_color);
            set(&mut header.wizard_small_image_back_color, small_color);
        }
        Ok(())
    }

    /// Follows the new name of an image that came with old versions of the compiler.
    fn rename_image(&mut self, file: &mut String, old: &str, new: &str) {
        if same_text(file, &format!("compiler:{old}")) {
            let new = format!("compiler:{new}");
            self.warn(message!(WIZ_IMAGE_RENAMED, file, new));
            *file = new;
        }
    }

    /// Reads the images of a directive. Also returns the color behind them, unless a directive sets it.
    fn read_image(&mut self, directive: &Directive<'_>) -> Result<(Vec<Vec<u8>>, Option<i32>)> {
        self.at_directive(directive.name);
        self.status(&message!(STATUS_READING_FILE, directive.name))?;
        let (images, color) = if !directive.files.is_empty() {
            (
                self.read_image_files(directive.name, directive.files)?,
                color::WINDOW,
            )
        } else if self.has_directive(directive.name) {
            (Vec::new(), color::NONE)
        } else {
            (
                vec![directive.default_image.to_vec()],
                directive.default_color,
            )
        };
        let color = if self.has_directive(directive.color_name) {
            None
        } else if self.has_directive(directive.back_image_name) {
            Some(color::NONE)
        } else {
            Some(color)
        };
        Ok((images, color))
    }

    /// Reads the files of a comma-separated list, which may have wildcards.
    fn read_image_files(&mut self, directive: &str, files: &str) -> Result<Vec<Vec<u8>>> {
        // The name of a single file may have a comma in it.
        let single = self.in_source_dir(files)?;
        if path::on_disk(&single).is_file() {
            return Ok(vec![self.read_image_file(&single)?]);
        }
        let mut images = Vec::new();
        for file in wildcards(files, || message!(DIRECTIVE_PATTERN_TOO_LONG, directive))? {
            let file = self.in_source_dir(&file)?;
            if !file.contains(['*', '?']) {
                images.push(self.read_image_file(&file)?);
                continue;
            }
            let found = crate::files::matching_files(&file);
            if found.is_empty() {
                abort!(FILES_WILDCARD_NOT_MATCHED, file);
            }
            for file in found {
                images.push(self.read_image_file(&file)?);
            }
        }
        Ok(images)
    }

    fn read_image_file(&mut self, file: &str) -> Result<Vec<u8>> {
        self.status(&message!(STATUS_READING_IN_FILE, file))?;
        match std::fs::read(path::on_disk(file)) {
            Ok(data) => Ok(data),
            Err(error) => abort!(READ_ERROR, file, ispp::system_message(&error)),
        }
    }
}

fn set(field: &mut i32, color: Option<i32>) {
    if let Some(color) = color {
        *field = color;
    }
}
