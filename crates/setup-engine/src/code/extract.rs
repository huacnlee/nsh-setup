// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions that extract files of the installer.

use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};

use iss::text;
use setup_format::model::{File, FileOptions, LocationFlags};
use setup_win::{files, system};

use super::call::{Answer, Call, DONE, Function, answer};
use crate::{Result, app::Cx, path};

impl Cx<'_> {
    fn extract_temporary(&mut self, name: &str, file: &File, location: u32) -> Result<()> {
        let to = path::add_backslash(&self.temp_dir) + name;
        self.log(format!("Extracting temporary file: {to}"));
        let mut output = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&to)
            .map_err(|error| super::files::system_text(&error))?;
        let setup = self.setup.clone();
        let location = &setup.locations[location as usize];
        let verify = !file.options.contains(FileOptions::DONT_VERIFY_CHECKSUM);
        let result = self.extract(location, &mut output, verify, &mut |_, _| Ok(()));
        if result.is_ok() && location.time_stamp != 0 {
            let is_utc = location.flags.contains(LocationFlags::TIME_STAMP_IN_UTC);
            files::set_written(
                &output,
                match is_utc {
                    true => location.time_stamp,
                    false => system::local_to_utc(location.time_stamp),
                },
            );
        }
        drop(output);
        if result.is_err() {
            let _ = files::delete(&to);
            return result;
        }
        files::add_attributes(&to, file.attribs);
        Ok(())
    }

    /// Extracts a file of the installer to the directory for temporary files.
    pub(crate) fn extract_temporary_file(&mut self, name: &str) -> Result<()> {
        let setup = self.setup.clone();
        let escaped = text::escape_braces(name);
        let found = setup.files.iter().find_map(|file| {
            let is_same = path::name(&file.dest_name).eq_ignore_ascii_case(&escaped);
            file.location
                .filter(|_| is_same)
                .map(|location| (file, location))
        });
        let Some((file, location)) = found else {
            return Err(self.internal_error(format!(
                "ExtractTemporaryFile: The file \"{name}\" was not found"
            )));
        };
        self.extract_temporary(name, file, location)
    }

    fn extract_temporary_files(&mut self, pattern: &str) -> Result<i32> {
        if pattern.encode_utf16().count() >= 260 {
            return Err(self.internal_error("ExtractTemporaryFiles: Pattern too long"));
        }
        let setup = self.setup.clone();
        let lower_pattern = pattern.to_lowercase();
        let mut count = 0;
        for file in &setup.files {
            let Some(location) = file.location else {
                continue;
            };
            let name = text::unescape_braces(&file.dest_name);
            if !text::wildcard_match(&name.to_lowercase(), &lower_pattern) {
                continue;
            }
            let name = &name[path::drive(&name).len()..];
            let name = name.strip_prefix("{tmp}\\").unwrap_or(name);
            if name.contains(':') {
                return Err(self.internal_error(
                    "ExtractTemporaryFiles: Invalid character in matched file name",
                ));
            }
            let directory = path::add_backslash(&self.temp_dir) + path::dir(name);
            // When this fails, so does the file.
            let _ = crate::files::force_directories(path::remove_backslash_unless_root(&directory));
            self.extract_temporary(name, file, location)?;
            count += 1;
        }
        if count == 0 {
            return Err(self.internal_error(format!(
                "ExtractTemporaryFiles: No files matching \"{pattern}\" found"
            )));
        }
        Ok(count)
    }
}

fn file(call: &mut Call<'_>) -> Answer {
    let name = call.text(0);
    call.extract_temporary_file(&name)?;
    DONE
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("extracttemporaryfile", file),
    ("extracttemporaryfiles", |c| {
        let pattern = c.text(0);
        answer(c.extract_temporary_files(&pattern)?)
    }),
];
