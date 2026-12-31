// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Downloads the archives of `[Files]` before the installation starts.

use std::rc::Rc;

use pascal_script::vm::ObjectRef;
use setup_format::model::{File, FileOptions, Verification, VerificationKind};
use setup_win::dialogs::{Answer, Buttons, Kind as BoxKind};

use super::PageId;
use crate::{
    Result,
    app::Cx,
    code::classes::pages,
    download::{Login, signature_url},
    path,
    ui::Question,
};

/// An archive to download.
struct ArchiveDownload {
    /// The number of the entry.
    index: usize,
    /// Where it goes in the directory for temporary files.
    name: String,
    /// Whether its signature is there already.
    has_signature: bool,
}

impl Cx<'_> {
    /// Downloads the archives that entries of `[Files]` extract. These entries then use the files.
    pub(super) fn download_archives(&mut self) -> Result<()> {
        let mut downloads = Vec::new();
        let setup = self.setup.clone();
        for (index, file) in setup.files.iter().enumerate() {
            let is_archive = file
                .options
                .contains(FileOptions::DOWNLOAD | FileOptions::EXTRACT_ARCHIVE);
            if is_archive && self.should_process_file(file)? {
                downloads.push(self.archive_download(index, file)?);
            }
        }
        drop(setup);
        if downloads.is_empty() {
            return Ok(());
        }
        let page = match self.wizard.archives_page {
            Some(page) => page,
            None => {
                let messages = self.messages.clone();
                let texts = ["WizardPreparing", "PreparingDesc"].map(|name| messages.get(name));
                let page = pages::create_own_download_page(self, texts)?;
                *self.wizard.archives_page.insert(page)
            }
        };
        self.show_page(PageId::PREPARING);
        self.wizard.back_button.is_visible = false;
        self.wizard.next_button.is_visible = false;
        self.wizard.cancel_button.is_enabled = false;
        self.show_silent_window();
        let result =
            pages::show(self, page).and_then(|()| self.download_until_done(page, &mut downloads));
        let hidden = pages::hide(self, page);
        self.update_buttons();
        result.and(hidden)
    }

    fn archive_download(&self, index: usize, file: &File) -> Result<ArchiveDownload> {
        if !file.options.contains(FileOptions::CUSTOM_DEST_NAME) {
            return Err(self.internal_error("Expected CustomDestName flag"));
        }
        let own = path::add_backslash(&self.temp_dir) + r"_isetup\";
        let dir = setup_win::temp::unique_name(&own, ".tmp")
            .map_err(|code| self.windows_error("CreateFile", code))?;
        Ok(ArchiveDownload {
            index,
            name: format!(
                r"_isetup\{}\{}",
                path::name(&dir),
                path::name(&file.dest_name)
            ),
            has_signature: false,
        })
    }

    fn download_until_done(
        &mut self,
        page: ObjectRef,
        downloads: &mut Vec<ArchiveDownload>,
    ) -> Result<()> {
        while let Some(download) = downloads.first_mut() {
            let setup = self.setup.clone();
            let file = &setup.files[download.index];
            let is_signed = file.verification.kind == VerificationKind::IsSig;
            let result = self.download_archive(page, file, download);
            drop(setup);
            let error = match result {
                Ok(()) => {
                    let source = path::add_backslash(&self.temp_dir) + &download.name;
                    let file = &mut Rc::make_mut(&mut self.setup).files[download.index];
                    file.source = path::to_normal(&source);
                    file.options -= FileOptions::DOWNLOAD | FileOptions::CUSTOM_DEST_NAME;
                    file.dest_name = path::dir_with_slash(&file.dest_name).to_owned();
                    file.verification = Verification::default();
                    downloads.remove(0);
                    continue;
                }
                Err(error) if pages::was_stopped(self, page) => return Err(error),
                Err(error) => error,
            };
            let end = match is_signed {
                true if !download.has_signature => ".issig",
                _ => "",
            };
            let messages = self.messages.clone();
            let text = format!(
                "{}{end}\r\n\r\n{}\r\n{}",
                path::name(&download.name),
                messages.get("ErrorDownloading"),
                error.sentence()
            );
            let question = Question {
                instruction: messages.get("RetryCancelSelectAction"),
                text: &text,
                caption: "",
                kind: BoxKind::Error,
                buttons: Buttons::RETRY_CANCEL,
                labels: &[
                    messages.get("RetryCancelRetry"),
                    messages.get("RetryCancelCancel"),
                ],
                verification: "",
                right_to_left: false,
                shield: Answer::FAILED,
            };
            if self.ask(&question, Some(Answer::CANCEL)).0 != Answer::RETRY {
                return Err(error.sentence().into());
            }
        }
        Ok(())
    }

    fn download_archive(
        &mut self,
        page: ObjectRef,
        file: &File,
        download: &mut ArchiveDownload,
    ) -> Result<()> {
        let url = self.external_source(file)?;
        let login = Login {
            user: self.expand(&file.download_user_name)?,
            password: self.expand(&file.download_password)?,
        };
        let is_signed = file.verification.kind == VerificationKind::IsSig;
        let mut result = Ok(());
        if is_signed && !download.has_signature {
            let source = self.expand(&file.download_issig_source)?;
            let source = signature_url(&url, &source)?;
            let name = format!("{}.issig", download.name);
            result = pages::download_on_page(
                self,
                page,
                (&source, &name),
                &Verification::default(),
                &login,
            );
            download.has_signature = result.is_ok();
        }
        if result.is_ok() {
            result = pages::download_on_page(
                self,
                page,
                (&url, &download.name),
                &file.verification,
                &login,
            );
        }
        result
    }
}
