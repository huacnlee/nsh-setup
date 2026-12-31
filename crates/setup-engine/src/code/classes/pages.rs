// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The pages of the wizard as a script sees them, and the ones that it adds.

use pascal_script::vm::{self, ObjectRef, ProcRef, Value};
use setup_format::{
    issig,
    model::{Verification, VerificationKind},
};
use setup_forms::{
    Data, Id,
    check_list::{Item, ItemKind, State},
};
use setup_win::{
    browse::FileQuestion,
    dialogs::{self, Answer as Button, Buttons, Kind as BoxKind},
};

use super::{Body, controls, graphics, object_at};
use crate::{
    Error, Result,
    app::{App, Cx},
    browse::{Browse, Source},
    code::{
        call::{Answer, Call, answer},
        download::allowed_keys,
        report_progress,
    },
    download::{Login, Received, signature_url},
    events::Handler,
    forms::{WindowsMetrics, page_control},
    path,
    throttle::Throttle,
    wizard::{self, PageId},
};

type Found = std::result::Result<Option<Value>, vm::Error>;

/// The first number for a page of a script.
const FIRST_ID: i32 = 100;

/// Where things are on a page, in the units of the layouts.
mod place {
    pub(super) const LABEL_HEIGHT: i32 = 14;
    pub(super) const BOX_TOP: i32 = 24;
    pub(super) const BOX_BOTTOM: i32 = 237;
}

/// A page.
#[derive(Debug)]
pub(super) struct Page {
    id: PageId,
    /// The control with the controls of the page.
    surface: Id,
    kind: Kind,
}

/// An edit box with what belongs to it.
#[derive(Clone, Copy, Debug)]
struct Row {
    label: Option<Id>,
    edit: Id,
    button: Option<Id>,
}

/// Edit boxes below each other.
#[derive(Debug)]
struct Rows {
    sub_caption: Id,
    /// Where the next one goes.
    top: i32,
    list: Vec<Row>,
}

/// A page that shows how far some work is.
#[derive(Clone, Copy, Debug)]
struct Progress {
    labels: [Id; 2],
    bar: Id,
    /// The page that was shown before.
    before: Option<PageId>,
    /// Whether the bar runs when it is not known how much there is to do.
    has_marquee: bool,
}

/// What downloads and extractions have in common.
#[derive(Clone, Copy, Debug)]
struct Stopper {
    button: Id,
    is_aborted: bool,
    /// Whether the bar and the second label come back with the next progress.
    is_waiting: bool,
    /// Whether the short of two names is shown.
    is_other_name: bool,
    proc: ProcRef,
}

/// A file to download.
#[derive(Clone)]
struct Download {
    url: String,
    name: String,
    login: Login,
    verification: Verification,
}

/// An archive to extract.
#[derive(Clone)]
struct Archive {
    file: String,
    dest: String,
    password: String,
    has_full_paths: bool,
}

// Without the passwords.
impl std::fmt::Debug for Download {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("Download").field(&self.name).finish()
    }
}

impl std::fmt::Debug for Archive {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("Archive").field(&self.file).finish()
    }
}

/// What is on a page.
#[derive(Debug)]
enum Kind {
    /// A page of the wizard, or an empty one.
    Plain,
    Query(Rows),
    Option {
        sub_caption: Id,
        list: Id,
        is_exclusive: bool,
    },
    Dir {
        rows: Rows,
        appends: bool,
        new_name: String,
    },
    File {
        rows: Rows,
        /// The filter and the extension of each box.
        kinds: Vec<(String, String)>,
    },
    Message(Id),
    Memo {
        sub_caption: Option<Id>,
        viewer: Id,
    },
    Progress(Progress),
    Marquee(Progress),
    Download {
        progress: Progress,
        stopper: Stopper,
        files: Vec<Download>,
        last: String,
    },
    Extraction {
        progress: Progress,
        stopper: Stopper,
        archives: Vec<Archive>,
    },
}

impl Kind {
    fn rows(&self) -> Option<&Rows> {
        match self {
            Self::Query(rows) | Self::Dir { rows, .. } | Self::File { rows, .. } => Some(rows),
            _ => None,
        }
    }

    fn rows_mut(&mut self) -> Option<&mut Rows> {
        match self {
            Self::Query(rows) | Self::Dir { rows, .. } | Self::File { rows, .. } => Some(rows),
            _ => None,
        }
    }

    fn progress(&self) -> Option<&Progress> {
        match self {
            Self::Progress(progress)
            | Self::Marquee(progress)
            | Self::Download { progress, .. }
            | Self::Extraction { progress, .. } => Some(progress),
            _ => None,
        }
    }

    fn progress_mut(&mut self) -> Option<&mut Progress> {
        match self {
            Self::Progress(progress)
            | Self::Marquee(progress)
            | Self::Download { progress, .. }
            | Self::Extraction { progress, .. } => Some(progress),
            _ => None,
        }
    }

    fn stopper(&self) -> Option<&Stopper> {
        match self {
            Self::Download { stopper, .. } | Self::Extraction { stopper, .. } => Some(stopper),
            _ => None,
        }
    }

    fn stopper_mut(&mut self) -> Option<&mut Stopper> {
        match self {
            Self::Download { stopper, .. } | Self::Extraction { stopper, .. } => Some(stopper),
            _ => None,
        }
    }
}

impl App {
    fn page(&self, object: ObjectRef) -> Result<&Page> {
        match &self.object(object)?.body {
            Body::Page(page) => Ok(page),
            _ => Err(self.internal_error("The object is not a page")),
        }
    }

    fn page_mut(&mut self, object: ObjectRef) -> Result<&mut Page> {
        self.page(object)?;
        match &mut self.object_mut(object)?.body {
            Body::Page(page) => Ok(page),
            _ => unreachable!("the object was just seen to be a page"),
        }
    }

    /// The page as the wizard has it.
    fn wizard_page(&mut self, object: ObjectRef) -> Result<&mut wizard::Page> {
        let id = self.page(object)?.id;
        let index = self.page_index(id)?;
        Ok(&mut self.wizard.pages[index])
    }

    fn page_index(&self, id: PageId) -> Result<usize> {
        self.wizard
            .index(id)
            .ok_or_else(|| self.internal_error(format!("Could not find page with ID {}", id.0)))
    }

    /// Fails while there is no wizard.
    pub(in crate::code) fn check_wizard(&self) -> Result<()> {
        match self.wizard.pages.is_empty() {
            true => Err(self.internal_error(
                "An attempt was made to access WizardForm before it has been created",
            )),
            false => Ok(()),
        }
    }

    /// Creates the objects of the pages that every wizard has.
    pub(crate) fn create_page_objects(&mut self) {
        let Some(form) = self.ui.get().wizard.clone() else {
            return;
        };
        let owner = self.object_of(form.form);
        for index in 0..self.wizard.pages.len() {
            let page = &self.wizard.pages[index];
            let (id, control) = (page.id, page_control(&form, page));
            let Some(surface) = control.filter(|_| page.object == ObjectRef::NIL) else {
                continue;
            };
            let object = self.code.objects.add(
                "TWizardPage",
                Body::Page(Box::new(Page {
                    id,
                    surface,
                    kind: Kind::Plain,
                })),
            );
            self.code.objects.set_owner(object, owner);
            self.wizard.pages[index].object = object;
        }
    }

    /// The size of the pages, and by how much they are larger than usual.
    fn surface_size(&self, surface: Id) -> [(i32, i32); 2] {
        let forms = self.ui.get();
        let tree = &forms.tree;
        let bounds = tree[tree[surface].parent.unwrap_or(surface)].bounds;
        let form = tree.form_of(surface).unwrap_or(surface);
        let extra = match &tree[form].data {
            Data::Form { base_size, .. } => (
                tree[form].bounds.width - base_size.0,
                tree[form].bounds.height - base_size.1,
            ),
            _ => (0, 0),
        };
        [(bounds.width, bounds.height), extra]
    }

    /// Adds a control to a page.
    fn add_control(&mut self, page: ObjectRef, class: &'static str, goes_back: bool) -> Result<Id> {
        let surface = self.page(page)?.surface;
        let id = controls::add(self, class)
            .ok_or_else(|| self.internal_error(format!("The \"{class}\" class is unknown")))?;
        let object = self.code.objects.add(class, Body::Control(id));
        self.code.objects.set_owner(object, page);
        controls::set_parent(self, id, Some(surface))?;
        if goes_back {
            self.change_tree(|tree| {
                let children = &mut tree[surface].children;
                children.retain(|child| *child != id);
                children.insert(0, id);
            });
        }
        Ok(id)
    }

    /// Changes where a control is.
    fn place(&self, id: Id, act: impl FnOnce(&mut setup_forms::Rect)) {
        self.change_tree(|tree| {
            let mut bounds = tree[id].bounds;
            act(&mut bounds);
            tree.set_bounds(id, bounds);
        });
    }

    /// Adds a text over the whole width. Returns by how much it is higher than one line.
    fn add_label(
        &mut self,
        page: ObjectRef,
        text: &str,
        top: i32,
        goes_back: bool,
    ) -> Result<(Id, i32)> {
        let id = self.add_control(page, "TNewStaticText", goes_back)?;
        let height = self.scale().y(place::LABEL_HEIGHT);
        let surface = self.page(page)?.surface;
        let width = self.surface_size(surface)[0].0;
        let grown = self.change_tree(|tree| {
            if let Data::Text {
                is_auto_size,
                wraps,
                ..
            } = &mut tree[id].data
            {
                (*is_auto_size, *wraps) = (false, true);
            }
            text.clone_into(&mut tree[id].text);
            tree.set_bounds(id, setup_forms::Rect::new(0, top, width, height));
            tree.adjust_label_height(id, &WindowsMetrics)
        });
        Ok((id, grown))
    }

    fn button_width(&self, id: Id, caption: &str) -> i32 {
        let scale = self.scale();
        self.read_tree(|tree| {
            setup_forms::Tree::button_width(&tree.font(id), scale, &[caption], &WindowsMetrics)
        })
    }

    fn label_text(&self, id: Id, text: &str) {
        self.change_tree(|tree| tree.set_label(id, text, &WindowsMetrics));
    }

    /// Adds an edit box. Its label and its button are there when they have a text.
    fn add_row(
        &mut self,
        page: ObjectRef,
        class: &'static str,
        prompt: &str,
        has_button: bool,
    ) -> Result<usize> {
        const LABEL: i32 = 16;
        const ROW: i32 = 40;
        const GAP: i32 = 8;
        let scale = self.scale();
        let surface = self.page(page)?.surface;
        let width = self.surface_size(surface)[0].0;
        let rows = |page: &mut Page| page.kind.rows_mut().map(|rows| (rows.top, rows.list.len()));
        let Some((mut top, index)) = rows(self.page_mut(page)?) else {
            return Err(self.internal_error("The page has no edit boxes"));
        };
        let label = match prompt.is_empty() {
            true => None,
            false => {
                let (label, grown) = self.add_label(page, prompt, top, true)?;
                top += grown + scale.y(LABEL);
                Some(label)
            }
        };
        let edit = self.add_control(page, class, true)?;
        let caption = self.messages.get("ButtonWizardBrowse").to_owned();
        let form = self.ui.get().wizard.clone();
        let button_width = match has_button {
            true => self.button_width(edit, &caption) + scale.x(GAP),
            false => 0,
        };
        let own_height = form
            .as_ref()
            .map(|form| self.read_tree(|tree| tree[form.next_button].bounds.height));
        self.place(edit, |bounds| {
            (bounds.top, bounds.width) = (top, width - button_width);
            bounds.height = own_height.unwrap_or(bounds.height);
        });
        let mut button = None;
        if let Some(form) = form.filter(|_| has_button) {
            let id = self.add_control(page, "TNewButton", true)?;
            let own = button_width - scale.x(GAP);
            // Only the first one keeps the letter that presses it.
            let caption = match index {
                0 => caption,
                _ => wizard::without_accelerator(&caption),
            };
            self.change_tree(|tree| {
                let height = tree[form.next_button].bounds.height;
                tree[id].text = caption;
                tree.set_bounds(id, setup_forms::Rect::new(width - own, top, own, height));
            });
            self.set_handler(id, "onclick", Handler::BrowsePage);
            button = Some(id);
        }
        if let Some(label) = label {
            self.change_tree(|tree| {
                if let Data::Text { focus_control, .. } = &mut tree[label].data {
                    *focus_control = Some(edit);
                }
            });
        }
        if let Some(rows) = self.page_mut(page)?.kind.rows_mut() {
            rows.top = top + scale.y(ROW);
            rows.list.push(Row {
                label,
                edit,
                button,
            });
        }
        Ok(index)
    }

    fn set_handler(&mut self, id: Id, event: &str, handler: Handler) {
        let object = self.object_of(id);
        if let Some(object) = self.code.objects.get_mut(object) {
            object.handlers.insert(event.to_owned(), handler.proc());
        }
    }

    /// Creates the text and the place for edit boxes.
    fn create_rows(&mut self, page: ObjectRef, sub_caption: &str) -> Result<Rows> {
        let (sub_caption, grown) = self.add_label(page, sub_caption, 0, false)?;
        Ok(Rows {
            sub_caption,
            top: grown + self.scale().y(place::BOX_TOP),
            list: Vec::new(),
        })
    }

    fn create_progress(&mut self, page: ObjectRef, has_marquee: bool) -> Result<Progress> {
        const SECOND_LABEL: i32 = 18;
        const BAR: (i32, i32) = (44, 8);
        let scale = self.scale();
        let surface = self.page(page)?.surface;
        let width = self.surface_size(surface)[0].0;
        let form = self.ui.get().wizard.clone();
        let heights = form.map(|form| {
            self.read_tree(|tree| {
                [form.status_label, form.filename_label].map(|label| {
                    let wraps = matches!(tree[label].data, Data::Text { wraps: true, .. });
                    (tree[label].bounds.height, wraps)
                })
            })
        });
        let heights = heights.unwrap_or([(scale.y(place::LABEL_HEIGHT), false); 2]);
        let mut labels = [Id(0); 2];
        for (index, label) in labels.iter_mut().enumerate() {
            *label = self.add_control(page, "TNewStaticText", index != 0)?;
            let (id, top) = (*label, index as i32 * scale.y(SECOND_LABEL));
            let (height, own_wraps) = heights[index];
            self.change_tree(|tree| {
                if let Data::Text {
                    is_auto_size,
                    wraps,
                    has_mnemonic,
                    ..
                } = &mut tree[id].data
                {
                    (*is_auto_size, *has_mnemonic) = (false, false);
                    *wraps = own_wraps && index == 0;
                }
                tree.set_bounds(id, setup_forms::Rect::new(0, top, width, height));
            });
        }
        let bar = self.add_control(page, "TNewProgressBar", true)?;
        self.change_tree(|tree| {
            let (top, height) = (scale.y(BAR.0), scale.y(BAR.1));
            tree.set_bounds(bar, setup_forms::Rect::new(0, top, width, height));
            tree[bar].is_visible = false;
        });
        Ok(Progress {
            labels,
            bar,
            before: None,
            has_marquee,
        })
    }

    /// Adds the text and the button of a page that can be stopped.
    fn create_stopper(
        &mut self,
        page: ObjectRef,
        progress: &Progress,
        [label, caption]: [&str; 2],
        proc: ProcRef,
    ) -> Result<Stopper> {
        const GAP: i32 = 8;
        let (label, caption) = (
            self.messages.get(label).to_owned(),
            self.messages.get(caption).to_owned(),
        );
        self.label_text(progress.labels[0], &label);
        let button = self.add_control(page, "TNewButton", true)?;
        let width = self.button_width(button, &caption);
        let gap = self.scale().y(GAP);
        let form = self.ui.get().wizard.clone();
        self.change_tree(|tree| {
            let top = tree[progress.bar].bounds.bottom() + gap;
            let height = form.map_or(0, |form| tree[form.cancel_button].bounds.height);
            tree[button].text = caption;
            tree.set_bounds(button, setup_forms::Rect::new(0, top, width, height));
        });
        self.set_handler(button, "onclick", Handler::Abort);
        Ok(Stopper {
            button,
            is_aborted: false,
            is_waiting: false,
            is_other_name: false,
            proc,
        })
    }

    /// The page that a control was created for.
    fn page_of(&mut self, id: Id) -> Option<ObjectRef> {
        let object = self.object_of(id);
        let owner = self.code.objects.get(object)?.owner;
        self.page(owner).is_ok().then_some(owner)
    }

    fn is_current(&self, page: ObjectRef) -> Result<bool> {
        Ok(self.page(page)?.id == self.wizard.current)
    }
}

/// Adds a page behind the one with a number, or at the end.
fn add_page(
    cx: &mut Cx<'_>,
    class: &'static str,
    after: i32,
    [caption, description]: [&str; 2],
) -> Result<ObjectRef> {
    cx.check_wizard()?;
    let index = match after {
        -1 => cx.wizard.pages.len(),
        after => cx.page_index(PageId(after))? + 1,
    };
    let Some(form) = cx.ui.get().wizard.clone() else {
        return Err(cx.internal_error("The wizard has no window"));
    };
    let surface = cx.change_tree(|tree| form.add_page(tree));
    let id = PageId(FIRST_ID + cx.code.objects.next_page);
    cx.code.objects.next_page += 1;
    let object = cx.code.objects.add(
        class,
        Body::Page(Box::new(Page {
            id,
            surface,
            kind: Kind::Plain,
        })),
    );
    let owner = cx.object_of(form.form);
    cx.code.objects.set_owner(object, owner);
    let own = cx.object_of(surface);
    cx.code.objects.set_owner(own, object);
    let texts = [caption, description].map(|text| page_text(cx, text));
    let [caption, description] = texts;
    let is_progress = super::is_below(class, "TOutputProgressWizardPage");
    cx.wizard.pages.insert(
        index,
        wizard::Page {
            id,
            caption,
            description,
            always_skip: is_progress,
            no_buttons: is_progress,
            control: Some(surface),
            object,
        },
    );
    Ok(object)
}

fn page_text(cx: &Cx<'_>, text: &str) -> String {
    cx.expand_message_text(text, cx.sizes.minimum)
}

/// Creates a page that a script asks for.
pub(in crate::code) fn create(call: &mut Call<'_>) -> Answer {
    let key = call.name.to_ascii_lowercase();
    let has_place = !matches!(
        key.as_str(),
        "createoutputprogresspage"
            | "createoutputmarqueeprogresspage"
            | "createdownloadpage"
            | "createextractionpage"
    );
    let first = usize::from(has_place);
    let after = if has_place { call.int(0) } else { -1 };
    let texts = [call.text(first), call.text(first + 1)];
    let class = match key.as_str() {
        "createcustompage" => "TWizardPage",
        "createinputquerypage" => "TInputQueryWizardPage",
        "createinputoptionpage" => "TInputOptionWizardPage",
        "createinputdirpage" => "TInputDirWizardPage",
        "createinputfilepage" => "TInputFileWizardPage",
        "createoutputmsgpage" => "TOutputMsgWizardPage",
        "createoutputmsgmemopage" => "TOutputMsgMemoWizardPage",
        "createoutputprogresspage" => "TOutputProgressWizardPage",
        "createoutputmarqueeprogresspage" => "TOutputMarqueeProgressWizardPage",
        "createdownloadpage" => "TDownloadWizardPage",
        _ => "TExtractionWizardPage",
    };
    let page = add_page(call, class, after, texts.each_ref().map(String::as_str))?;
    let text = match has_place && class != "TWizardPage" {
        true => call.text(3),
        false => String::new(),
    };
    let kind = match class {
        "TInputQueryWizardPage" => Kind::Query(call.create_rows(page, &text)?),
        "TInputOptionWizardPage" => {
            let (is_exclusive, has_box) = (call.flag(4), call.flag(5));
            create_options(call, page, &text, is_exclusive, has_box)?
        }
        "TInputDirWizardPage" => Kind::Dir {
            rows: call.create_rows(page, &text)?,
            appends: call.flag(4),
            new_name: call.text(5),
        },
        "TInputFileWizardPage" => Kind::File {
            rows: call.create_rows(page, &text)?,
            kinds: Vec::new(),
        },
        "TOutputMsgWizardPage" => Kind::Message(call.add_label(page, &text, 0, false)?.0),
        "TOutputMsgMemoWizardPage" => {
            let document = call.bytes(4);
            create_memo(call, page, &text, document)?
        }
        "TOutputProgressWizardPage" => Kind::Progress(call.create_progress(page, false)?),
        "TOutputMarqueeProgressWizardPage" => Kind::Marquee(call.create_progress(page, true)?),
        "TDownloadWizardPage" => {
            let proc = call.proc(2);
            create_download(call, page, proc)?
        }
        "TExtractionWizardPage" => {
            let proc = call.proc(2);
            let progress = call.create_progress(page, true)?;
            let texts = ["ExtractingLabel", "ButtonStopExtraction"];
            Kind::Extraction {
                stopper: call.create_stopper(page, &progress, texts, proc)?,
                progress,
                archives: Vec::new(),
            }
        }
        _ => Kind::Plain,
    };
    let is_marquee = matches!(kind, Kind::Marquee(_));
    call.page_mut(page)?.kind = kind;
    if is_marquee {
        set_progress(call, page, 0, 0)?;
    }
    answer(page)
}

fn create_download(cx: &mut Cx<'_>, page: ObjectRef, proc: ProcRef) -> Result<Kind> {
    let progress = cx.create_progress(page, true)?;
    let texts = ["DownloadingLabel2", "ButtonStopDownload"];
    Ok(Kind::Download {
        stopper: cx.create_stopper(page, &progress, texts, proc)?,
        progress,
        files: Vec::new(),
        last: String::new(),
    })
}

fn create_options(
    cx: &mut Cx<'_>,
    page: ObjectRef,
    sub_caption: &str,
    is_exclusive: bool,
    has_box: bool,
) -> Result<Kind> {
    const ITEM: i32 = 26;
    let (sub_caption, grown) = cx.add_label(page, sub_caption, 0, false)?;
    let list = cx.add_control(page, "TNewCheckListBox", true)?;
    let scale = cx.scale();
    let surface = cx.page(page)?.surface;
    let [(width, _), (_, extra)] = cx.surface_size(surface);
    let top = grown + scale.y(place::BOX_TOP);
    let height = scale.y(place::BOX_BOTTOM) + extra - top;
    cx.change_tree(|tree| {
        let color = controls::color(tree, surface);
        tree.set_bounds(list, setup_forms::Rect::new(0, top, width, height));
        if !has_box {
            tree[list].color = Some(color);
            if let Data::CheckList {
                has_border,
                min_item_height,
                wants_tabs,
                ..
            } = &mut tree[list].data
            {
                (*has_border, *min_item_height) = (false, scale.y(ITEM));
                *wants_tabs = true;
            }
        }
    });
    Ok(Kind::Option {
        sub_caption,
        list,
        is_exclusive,
    })
}

fn create_memo(
    cx: &mut Cx<'_>,
    page: ObjectRef,
    sub_caption: &str,
    document: Vec<u8>,
) -> Result<Kind> {
    let mut top = 0;
    let mut label = None;
    if !sub_caption.is_empty() {
        let (id, grown) = cx.add_label(page, sub_caption, 0, false)?;
        top = grown + cx.scale().y(place::BOX_TOP);
        label = Some(id);
    }
    let viewer = cx.add_control(page, "TRichEditViewer", true)?;
    let surface = cx.page(page)?.surface;
    let [(width, _), (_, extra)] = cx.surface_size(surface);
    let height = cx.scale().y(place::BOX_BOTTOM) + extra - top;
    cx.change_tree(|tree| {
        tree.set_bounds(viewer, setup_forms::Rect::new(0, top, width, height));
        controls::set_document(tree, viewer, document);
        if let Data::Edit {
            is_read_only,
            has_vertical_scroll_bar,
            ..
        } = &mut tree[viewer].data
        {
            (*is_read_only, *has_vertical_scroll_bar) = (true, true);
        }
    });
    let object = cx.object_of(viewer);
    let own = cx.object_mut(object)?;
    own.values.insert("bevelkind".into(), 3.into());
    own.values.insert("borderstyle".into(), 0.into());
    own.values.insert("wantreturns".into(), false.into());
    Ok(Kind::Memo {
        sub_caption: label,
        viewer,
    })
}

/// `CreateDownloadPage` for the wizard itself, with the short name of each file.
pub(crate) fn create_own_download_page(cx: &mut Cx<'_>, texts: [&str; 2]) -> Result<ObjectRef> {
    let page = add_page(cx, "TDownloadWizardPage", -1, texts)?;
    let mut kind = create_download(cx, page, ProcRef::Nil)?;
    if let Some(stopper) = kind.stopper_mut() {
        stopper.is_other_name = true;
    }
    cx.page_mut(page)?.kind = kind;
    Ok(page)
}

/// Downloads one file for the wizard itself while its page is shown.
pub(crate) fn download_on_page(
    cx: &mut Cx<'_>,
    page: ObjectRef,
    (url, name): (&str, &str),
    verification: &Verification,
    login: &Login,
) -> Result<()> {
    if let Kind::Download { files, .. } = &mut cx.page_mut(page)?.kind {
        *files = vec![Download {
            url: url.to_owned(),
            name: name.to_owned(),
            login: login.clone(),
            verification: verification.clone(),
        }];
    }
    download(cx, page).map(drop)
}

/// Whether the user stopped what a page does.
pub(crate) fn was_stopped(cx: &mut Cx<'_>, page: ObjectRef) -> bool {
    let page = cx.page_mut(page).ok();
    let stopper = page.and_then(|page| page.kind.stopper_mut());
    stopper.is_some_and(|stopper| stopper.is_aborted)
}

/// Does what the user did while a page is shown.
fn process(cx: &mut Cx<'_>, page: ObjectRef) -> Result<()> {
    match cx.is_current(page)? {
        true => cx.process_inputs(),
        false => Ok(()),
    }
}

fn no_progress(cx: &Cx<'_>) -> Error {
    cx.internal_error("The page shows no progress")
}

/// Opens a page that shows progress.
pub(crate) fn show(cx: &mut Cx<'_>, page: ObjectRef) -> Result<()> {
    if cx.is_current(page)? {
        return Ok(());
    }
    let current = cx.wizard.current;
    let own = cx.page_mut(page)?;
    let id = own.id;
    if let Some(stopper) = own.kind.stopper_mut() {
        stopper.is_waiting = true;
        let Some(progress) = own.kind.progress().copied() else {
            return Err(no_progress(cx));
        };
        cx.change_tree(|tree| {
            tree[progress.labels[1]].is_visible = false;
            tree[progress.bar].is_visible = false;
        });
    }
    let own = cx.page_mut(page)?;
    let Some(progress) = own.kind.progress_mut() else {
        return Err(no_progress(cx));
    };
    progress.before = Some(current);
    let bar = progress.bar;
    cx.show_page(id);
    cx.ui.change().bars.push(bar);
    process(cx, page)
}

/// Goes back to the page before.
pub(crate) fn hide(cx: &mut Cx<'_>, page: ObjectRef) -> Result<()> {
    if !cx.is_current(page)? {
        return Ok(());
    }
    let own = cx.page_mut(page)?;
    let Some(progress) = own.kind.progress_mut() else {
        return Err(no_progress(cx));
    };
    let (before, bar) = (progress.before.take(), progress.bar);
    if let Some(before) = before {
        cx.ui.change().bars.retain(|own| *own != bar);
        cx.show_page(before);
    }
    Ok(())
}

fn set_progress(cx: &mut Cx<'_>, page: ObjectRef, position: i32, maximum: i32) -> Result<()> {
    let Some(progress) = cx.page(page)?.kind.progress().copied() else {
        return Err(no_progress(cx));
    };
    cx.change_tree(|tree| {
        let bar = &mut tree[progress.bar];
        if let Data::Progress {
            maximum: own_maximum,
            position: own_position,
            minimum,
            is_marquee,
            ..
        } = &mut bar.data
        {
            *is_marquee = maximum <= 0 && progress.has_marquee;
            if maximum > 0 {
                *own_maximum = maximum;
                *own_position = position.clamp(*minimum, maximum);
            }
        }
        bar.is_visible = maximum > 0 || progress.has_marquee;
    });
    process(cx, page)
}

/// Sets the second text of a page, which is shortened if it is a path.
fn set_second_text(cx: &mut Cx<'_>, progress: &Progress, text: &str) {
    let label = progress.labels[1];
    let (font, width) = cx.read_tree(|tree| (tree.font(label), tree[label].bounds.width));
    let text = path::minimize(text, |text| {
        setup_forms::Metrics::width(&WindowsMetrics, text, &font, false) <= width
    });
    cx.label_text(label, &text);
}

/// Shows progress of a download or an extraction. Returns false when the user stopped it.
fn advance(
    cx: &mut Cx<'_>,
    page: ObjectRef,
    names: [&str; 2],
    received: Option<Received>,
) -> Result<bool> {
    let own = cx.page_mut(page)?;
    let is_download = matches!(own.kind, Kind::Download { .. });
    let (Some(progress), Some(stopper)) = (own.kind.progress().copied(), own.kind.stopper_mut())
    else {
        return Err(no_progress(cx));
    };
    let stopper_now = *stopper;
    if received.is_some() {
        stopper.is_waiting = false;
    }
    if stopper_now.is_aborted {
        cx.log(match is_download {
            true => "Need to abort download.",
            false => "Need to abort extraction.",
        });
        return Ok(false);
    }
    let Some(Received {
        progress: done,
        maximum,
    }) = received
    else {
        process(cx, page)?;
        return Ok(true);
    };
    if stopper_now.is_waiting {
        cx.change_tree(|tree| {
            tree[progress.labels[1]].is_visible = true;
            tree[progress.bar].is_visible = true;
        });
    }
    let text = names[usize::from(stopper_now.is_other_name)];
    match is_download {
        true => cx.label_text(progress.labels[1], text),
        false => set_second_text(cx, &progress, text),
    }
    let (position, all) = match i32::try_from(maximum) {
        Ok(all) => (i32::try_from(done).unwrap_or(all), all),
        Err(_) => (
            (i128::from(done) * i128::from(i32::MAX) / i128::from(maximum.max(1))) as i32,
            i32::MAX,
        ),
    };
    set_progress(cx, page, position, all)?;
    Ok(true)
}

/// Downloads the files of a page. Returns how large they are together.
fn download(cx: &mut Cx<'_>, page: ObjectRef) -> Result<i64> {
    let (files, proc) = match &mut cx.page_mut(page)?.kind {
        Kind::Download { files, stopper, .. } => {
            stopper.is_aborted = false;
            (files.clone(), stopper.proc)
        }
        _ => return Err(cx.internal_error("The page has no downloads")),
    };
    let mut all = 0;
    for file in &files {
        let mut throttle = Throttle::default();
        let base = path::name(&file.name);
        if let Kind::Download { stopper, last, .. } = &mut cx.page_mut(page)?.kind {
            let shown = if stopper.is_other_name {
                base
            } else {
                file.url.as_str()
            };
            shown.clone_into(last);
        }
        cx.download_login = file.login.clone();
        let result = cx.download_temporary_file(
            &file.url,
            &file.name,
            &file.verification,
            &mut |cx, url, received| {
                if !advance(cx, page, [url, base], received)? {
                    return Ok(false);
                }
                let Some(Received { progress, maximum }) = received else {
                    return Ok(true);
                };
                if !throttle.accepts(progress, maximum) {
                    return Ok(true);
                }
                cx.log(match maximum {
                    1.. => format!("  {progress} of {maximum} bytes done."),
                    _ => format!("  {progress} bytes done."),
                });
                match proc {
                    ProcRef::Nil => Ok(true),
                    proc => report_progress(cx, proc, [url, &file.name], progress, maximum),
                }
            },
        );
        cx.download_login = Login::default();
        all += result?;
    }
    Ok(all)
}

/// Extracts the archives of a page.
fn extract(cx: &mut Cx<'_>, page: ObjectRef) -> Result<()> {
    let (archives, proc) = match &mut cx.page_mut(page)?.kind {
        Kind::Extraction {
            archives, stopper, ..
        } => {
            stopper.is_aborted = false;
            (archives.clone(), stopper.proc)
        }
        _ => return Err(cx.internal_error("The page has no archives")),
    };
    for own in &archives {
        let mut throttle = Throttle::default();
        let on_progress =
            &mut |cx: &mut Cx<'_>, archive: &str, file: &str, progress: i64, maximum: i64| {
                let received = Some(Received { progress, maximum });
                if !advance(cx, page, [file, archive], received)? {
                    return Ok(false);
                }
                match proc {
                    ProcRef::Nil => Ok(true),
                    _ if !throttle.accepts(progress, maximum) => Ok(true),
                    proc => report_progress(cx, proc, [archive, file], progress, maximum),
                }
            };
        let (file, dest, password) = (&own.file, &own.dest, &own.password);
        let result = match cx.has_archive_library() {
            true => cx.extract_archive(file, dest, password, own.has_full_paths, on_progress),
            false => {
                cx.extract_basic_archive(file, dest, password, own.has_full_paths, on_progress)
            }
        };
        result.map_err(|error| cx.extraction_error(error))?;
    }
    Ok(())
}

impl App {
    /// What a script hears of a failed extraction.
    pub(in crate::code) fn extraction_error(&self, error: Error) -> Error {
        match error {
            Error::Abort => self.messages.get("ErrorExtractionAborted").into(),
            error => self
                .messages
                .error("ErrorExtractionFailed", &[&error.sentence()]),
        }
    }
}

impl Cx<'_> {
    /// Checks the folders on a page before the user leaves it.
    pub(crate) fn leave_custom_page(&mut self, current: PageId) -> Result<bool> {
        let Some(index) = self.wizard.index(current) else {
            return Ok(true);
        };
        let object = self.wizard.pages[index].object;
        let edits: Vec<Id> = match self.page(object).map(|page| &page.kind) {
            Ok(Kind::Dir { rows, .. }) => rows.list.iter().map(|row| row.edit).collect(),
            _ => return Ok(true),
        };
        for edit in edits {
            let dir = wizard::tidy_dir(&self.read_tree(|tree| tree[edit].text.clone()));
            controls::set_text(self, edit, &dir)?;
            if !self.validate_directory(&dir, true, true, true) {
                if self.wizard.is_visible {
                    self.change_tree(|tree| tree.focus(edit));
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Does what a browse button on a page does.
    pub(crate) fn browse_page(&mut self, sender: Option<Id>) -> Result<()> {
        let Some(page) = sender.and_then(|sender| self.page_of(sender)) else {
            return Ok(());
        };
        let own = self.page(page)?;
        let rows = own.kind.rows();
        let Some((index, row)) = rows.and_then(|rows| {
            let mut list = rows.list.iter().copied().enumerate();
            list.find(|(_, row)| row.button == sender)
        }) else {
            return Ok(());
        };
        let text = self.read_tree(|tree| tree[row.edit].text.clone());
        let found = match &own.kind {
            Kind::Dir {
                appends, new_name, ..
            } => {
                let (appends, new_name) = (*appends, new_name.clone());
                self.browse(Browse {
                    appends,
                    new_name: &new_name,
                    path: &text,
                    source: Source::Drives,
                })
            }
            Kind::File { kinds, .. } => {
                let (filter, extension) = kinds[index].clone();
                let prompt = wizard::without_accelerator(self.messages.get("ButtonWizardBrowse"));
                let question = FileQuestion {
                    prompt: &prompt,
                    file: &text,
                    folder: path::dir(&text),
                    filter: &filter,
                    extension: &extension,
                    saves: self.is_save_button(page, index)?,
                };
                question.ask(dialogs::front_window()).map_err(|code| {
                    let function = match question.saves {
                        true => "GetSaveFileName",
                        false => "GetOpenFileName",
                    };
                    Error::from(format!("{function} failed with error code 0x{code:X}"))
                })?
            }
            _ => None,
        };
        match found {
            Some(text) => controls::set_text(self, row.edit, &text),
            None => Ok(()),
        }
    }

    /// Asks whether to stop a download or an extraction.
    pub(crate) fn abort_page(&mut self, sender: Option<Id>) {
        let Some(page) = sender.and_then(|sender| self.page_of(sender)) else {
            return;
        };
        let text = match self.page(page).map(|page| &page.kind) {
            Ok(Kind::Download { .. }) => "StopDownload",
            Ok(Kind::Extraction { .. }) => "StopExtraction",
            _ => return,
        };
        let text = self.messages.get(text).to_owned();
        let answer = self.message_box(
            &text,
            "",
            BoxKind::Confirmation,
            Buttons::YES_NO,
            Some(Button::YES),
        );
        if let Ok(page) = self.page_mut(page)
            && let Some(stopper) = page.kind.stopper_mut()
        {
            stopper.is_aborted = answer == Button::YES;
        }
    }
}

impl App {
    fn is_save_button(&self, page: ObjectRef, index: usize) -> Result<bool> {
        let button = self.row(page, index as i64)?.button;
        let object = button.and_then(|id| self.code.objects.controls.get(&id).copied());
        let tag = object.and_then(|object| {
            let own = self.code.objects.get(object)?;
            own.values.get("tag")?.as_int()
        });
        Ok(tag == Some(1))
    }

    fn row(&self, page: ObjectRef, index: i64) -> Result<Row> {
        let rows = self.page(page)?.kind.rows();
        let row = rows.and_then(|rows| rows.list.get(usize::try_from(index).ok()?).copied());
        row.ok_or_else(|| "Argument out of range".into())
    }
}

/// The hash that a script wants a file to have.
fn hash_check(hash: &str) -> Result<Verification> {
    Ok(match hash {
        "" => Verification::default(),
        hash => Verification {
            kind: VerificationKind::Hash,
            hash: issig::parse_hash(hash).map_err(Error::from)?,
            ..Verification::default()
        },
    })
}

/// Adds a file to a download page.
fn add_download(
    call: &mut Call<'_>,
    page: ObjectRef,
    is_signed: bool,
    has_login: bool,
) -> Result<i64> {
    let login = |call: &mut Call<'_>, first: usize| match has_login {
        true => Login {
            user: call.text(first),
            password: call.text(first + 1),
        },
        false => Login::default(),
    };
    let url = call.text(0);
    let new = match is_signed {
        false => vec![Download {
            name: call.text(1),
            verification: hash_check(&call.text(2))?,
            login: login(call, 3),
            url,
        }],
        true => {
            let (signature, name) = (call.text(1), call.text(2));
            let login = login(call, 3);
            let last = call.args.len() - 1;
            let verification = Verification {
                kind: VerificationKind::IsSig,
                allowed_keys: allowed_keys(call, last)?,
                ..Verification::default()
            };
            vec![
                Download {
                    url: signature_url(&url, &signature)?,
                    name: format!("{name}.issig"),
                    login: login.clone(),
                    verification: Verification::default(),
                },
                Download {
                    url,
                    name,
                    login,
                    verification,
                },
            ]
        }
    };
    let Kind::Download { files, .. } = &mut call.page_mut(page)?.kind else {
        return Err(call.internal_error("The page has no downloads"));
    };
    files.extend(new);
    Ok(files.len() as i64 - 1)
}

fn add_option(call: &mut Call<'_>, page: ObjectRef, list: Id, is_exclusive: bool) -> Result<i64> {
    let has_level = call.args.len() > 1;
    let is_radio = match has_level {
        true => call.flag(2),
        false => is_exclusive,
    };
    let item = Item {
        kind: if is_radio {
            ItemKind::Radio
        } else {
            ItemKind::Check
        },
        caption: call.text(0),
        level: if has_level { call.long(1) as u8 } else { 0 },
        state: State::Unchecked,
        is_enabled: true,
        has_internal_children: !is_radio,
        follows_parent: true,
        ..Item::default()
    };
    let index = call.change_tree(|tree| match &mut tree[list].data {
        Data::CheckList { list, .. } => Some(list.add(item)),
        _ => None,
    });
    index
        .map(|index| index as i64)
        .ok_or_else(|| call.internal_error(format!("The page {} has no list", page.0)))
}

pub(super) fn method(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    enum Is {
        Query,
        Option(Id, bool),
        Dir,
        File,
        Progress(bool),
        Download,
        Extraction,
        Other,
    }
    let kind = match &call.page(object)?.kind {
        Kind::Query(_) => Is::Query,
        Kind::Option {
            list, is_exclusive, ..
        } => Is::Option(*list, *is_exclusive),
        Kind::Dir { .. } => Is::Dir,
        Kind::File { .. } => Is::File,
        Kind::Progress(_) => Is::Progress(false),
        Kind::Marquee(_) => Is::Progress(true),
        Kind::Download { .. } => Is::Download,
        Kind::Extraction { .. } => Is::Extraction,
        _ => Is::Other,
    };
    let value: Value = match (kind, key) {
        (Is::Query, "add") => {
            let (prompt, is_password) = (call.text(0), call.flag(1));
            let index = call.add_row(object, "TPasswordEdit", &prompt, false)?;
            let edit = call.row(object, index as i64)?.edit;
            call.change_tree(|tree| {
                if let Data::Edit {
                    is_password: own, ..
                } = &mut tree[edit].data
                {
                    *own = is_password;
                }
            });
            (index as i64).into()
        }
        (Is::Option(list, is_exclusive), "add" | "addex") => {
            add_option(call, object, list, is_exclusive)?.into()
        }
        (Is::Dir, "add") => {
            let prompt = call.text(0);
            (call.add_row(object, "TNewPathEdit", &prompt, true)? as i64).into()
        }
        (Is::File, "add") => {
            let (prompt, filter, extension) = (call.text(0), call.text(1), call.text(2));
            let index = call.add_row(object, "TNewPathEdit", &prompt, true)?;
            let edit = call.row(object, index as i64)?.edit;
            let edit = call.object_of(edit);
            let own = call.object_mut(edit)?;
            own.values.insert("autocompletefiles".into(), true.into());
            if let Kind::File { kinds, .. } = &mut call.page_mut(object)?.kind {
                kinds.push((filter, extension));
            }
            (index as i64).into()
        }
        (Is::Progress(true), "setprogress") => {
            return Err(call
                .internal_error("Cannot call TOutputMarqueeProgressWizardPage.SetProgress")
                .into());
        }
        (Is::Progress(true), "animate") => {
            process(call, object)?;
            Value::None
        }
        (Is::Progress(_) | Is::Download | Is::Extraction, "show") => {
            show(call, object)?;
            Value::None
        }
        (Is::Progress(_) | Is::Download | Is::Extraction, "hide") => {
            hide(call, object)?;
            Value::None
        }
        (Is::Progress(_) | Is::Download | Is::Extraction, "setprogress") => {
            let (position, maximum) = (call.int(0), call.int(1));
            set_progress(call, object, position, maximum)?;
            Value::None
        }
        (Is::Progress(_) | Is::Download | Is::Extraction, "settext") => {
            let (first, second) = (call.text(0), call.text(1));
            if let Some(progress) = call.page(object)?.kind.progress().copied() {
                call.label_text(progress.labels[0], &first);
                set_second_text(call, &progress, &second);
            }
            process(call, object)?;
            Value::None
        }
        (Is::Download, "add") => add_download(call, object, false, false)?.into(),
        (Is::Download, "addex") => add_download(call, object, false, true)?.into(),
        (Is::Download, "addwithissigverify") => add_download(call, object, true, false)?.into(),
        (Is::Download, "addexwithissigverify") => add_download(call, object, true, true)?.into(),
        (Is::Download, "download") => download(call, object)?.into(),
        (Is::Extraction, "add" | "addex") => {
            let has_password = key == "addex";
            let own = Archive {
                file: call.text(0),
                dest: call.text(1),
                password: match has_password {
                    true => call.text(2),
                    false => String::new(),
                },
                has_full_paths: call.flag(2 + usize::from(has_password)),
            };
            match &mut call.page_mut(object)?.kind {
                Kind::Extraction { archives, .. } => {
                    archives.push(own);
                    (archives.len() as i64 - 1).into()
                }
                _ => Value::None,
            }
        }
        (Is::Extraction, "extract") => {
            extract(call, object)?;
            Value::None
        }
        (Is::Download | Is::Extraction, "clear") => {
            match &mut call.page_mut(object)?.kind {
                Kind::Download { files, .. } => files.clear(),
                Kind::Extraction { archives, .. } => archives.clear(),
                _ => {}
            }
            Value::None
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

/// The control behind a property of a page. The second value is whether the page has such a property.
fn control_property(call: &Call<'_>, object: ObjectRef, key: &str) -> Result<(Option<Id>, bool)> {
    let page = call.page(object)?;
    if matches!(key, "edits" | "promptlabels" | "buttons") && page.kind.rows().is_some() {
        let row = call.row(object, call.long(0))?;
        return Ok(match key {
            "edits" => (Some(row.edit), true),
            "promptlabels" => (row.label, true),
            _ => (row.button, true),
        });
    }
    let found = match (&page.kind, key) {
        (_, "surface") => Some(page.surface),
        (Kind::Option { sub_caption, .. }, "subcaptionlabel") => Some(*sub_caption),
        (Kind::Option { list, .. }, "checklistbox") => Some(*list),
        (Kind::Memo { sub_caption, .. }, "subcaptionlabel") => return Ok((*sub_caption, true)),
        (Kind::Memo { viewer, .. }, "richeditviewer") => Some(*viewer),
        (Kind::Message(label), "msglabel") => Some(*label),
        (kind, "subcaptionlabel") => kind.rows().map(|rows| rows.sub_caption),
        (kind, "msg1label") => kind.progress().map(|progress| progress.labels[0]),
        (kind, "msg2label") => kind.progress().map(|progress| progress.labels[1]),
        (kind, "progressbar") => kind.progress().map(|progress| progress.bar),
        (kind, "abortbutton") => kind.stopper().map(|stopper| stopper.button),
        _ => None,
    };
    Ok((found, found.is_some()))
}

pub(super) fn get(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Found {
    let (control, is_control) = control_property(call, object, key)?;
    if is_control {
        return Ok(Some(call.object_or_nil(control).into()));
    }
    if let Some(value) = get_text(call, object, key)? {
        return Ok(Some(value));
    }
    let page = call.page(object)?;
    let [(width, height), (extra_width, extra_height)] = call.surface_size(page.surface);
    let value: Value = match (key, &page.kind) {
        ("id", _) => page.id.0.into(),
        ("surfacewidth", _) => width.into(),
        ("surfaceheight", _) => height.into(),
        ("surfaceextrawidth", _) => extra_width.into(),
        ("surfaceextraheight", _) => extra_height.into(),
        ("surfacecolor", _) => {
            let color = call.read_tree(|tree| {
                controls::color(tree, tree[page.surface].parent.unwrap_or(page.surface))
            });
            graphics::script_color(color).into()
        }
        ("newfoldername", Kind::Dir { new_name, .. }) => new_name.as_str().into(),
        ("lastbasenameorurl", Kind::Download { last, .. }) => last.as_str().into(),
        ("issavebutton", Kind::File { .. }) => {
            let index = call.long(0);
            call.row(object, index)?;
            call.is_save_button(object, index as usize)?.into()
        }
        ("ondownloadprogress" | "onextractionprogress", kind) => match kind.stopper() {
            Some(stopper) => stopper.proc.into(),
            None => return Ok(None),
        },
        ("abortedbyuser", kind) => match kind.stopper() {
            Some(stopper) => stopper.is_aborted.into(),
            None => return Ok(None),
        },
        ("showbasenameinsteadofurl", Kind::Download { stopper, .. })
        | ("showarchiveinsteadoffile", Kind::Extraction { stopper, .. }) => {
            stopper.is_other_name.into()
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

/// Reads the texts and values of a page.
fn get_text(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Result<Option<Value>> {
    let list = match &call.page(object)?.kind {
        Kind::Option { list, .. } => Some(*list),
        _ => None,
    };
    Ok(Some(match (key, list) {
        ("caption", _) => call.wizard_page(object)?.caption.as_str().into(),
        ("description", _) => call.wizard_page(object)?.description.as_str().into(),
        ("values", Some(list)) => {
            let index = call.long(0);
            call.read_tree(|tree| match &tree[list].data {
                Data::CheckList { list, .. } => {
                    let index = controls::place("TList", index, list.items.len())?;
                    Ok::<_, Error>(list.items[index].state != State::Unchecked)
                }
                _ => Ok(false),
            })?
            .into()
        }
        ("values", None) if call.page(object)?.kind.rows().is_some() => {
            let edit = call.row(object, call.long(0))?.edit;
            call.read_tree(|tree| tree[edit].text.as_str().into())
        }
        ("selectedvalueindex", Some(list)) => {
            let index = call.read_tree(|tree| match &tree[list].data {
                Data::CheckList { list, .. } => list
                    .items
                    .iter()
                    .position(|item| item.level == 0 && item.state != State::Unchecked),
                _ => None,
            });
            index.map_or(-1, |index| index as i64).into()
        }
        _ => return Ok(None),
    }))
}

pub(super) fn set(call: &mut Call<'_>, object: ObjectRef, key: &str) -> Result<bool> {
    let last = call.args.len().saturating_sub(1);
    let list = match &call.page(object)?.kind {
        Kind::Option { list, .. } => Some(*list),
        _ => None,
    };
    let flag = call.flag(last);
    match (key, list) {
        ("caption" | "description", _) => {
            let text = page_text(call, &call.text(last));
            let is_caption = key == "caption";
            let page = call.wizard_page(object)?;
            match is_caption {
                true => page.caption = text,
                false => page.description = text,
            }
            call.sync_wizard_form();
        }
        ("values", Some(list)) => {
            let index = call.long(0);
            call.change_tree(|tree| match &mut tree[list].data {
                Data::CheckList { list, .. } => {
                    let index = controls::place("TList", index, list.items.len())?;
                    list.set_checked(index, flag);
                    Ok::<_, Error>(())
                }
                _ => Ok(()),
            })?;
        }
        ("selectedvalueindex", Some(list)) => {
            let selected = usize::try_from(call.int(last)).ok();
            call.change_tree(|tree| {
                if let Data::CheckList { list, .. } = &mut tree[list].data {
                    for index in 0..list.items.len() {
                        if list.items[index].level == 0 {
                            list.set_checked(index, Some(index) == selected);
                        }
                    }
                }
            });
        }
        ("values", None) if call.page(object)?.kind.rows().is_some() => {
            let edit = call.row(object, call.long(0))?.edit;
            let mut text = call.text(last);
            if matches!(call.page(object)?.kind, Kind::Dir { .. }) {
                text = path::expand_or_empty(&text);
                text = path::remove_backslash_unless_root(&text).to_owned();
            }
            controls::set_text(call, edit, &text)?;
        }
        ("newfoldername", _) => {
            let text = call.text(last);
            match &mut call.page_mut(object)?.kind {
                Kind::Dir { new_name, .. } => *new_name = text,
                _ => return Ok(false),
            }
        }
        ("issavebutton", _) => {
            let index = call.long(0);
            let Some(button) = call.row(object, index)?.button else {
                return Ok(false);
            };
            let button = call.object_of(button);
            let own = call.object_mut(button)?;
            own.values.insert("tag".into(), i64::from(flag).into());
        }
        ("showbasenameinsteadofurl" | "showarchiveinsteadoffile", _) => {
            match call.page_mut(object)?.kind.stopper_mut() {
                Some(stopper) => stopper.is_other_name = flag,
                None => return Ok(false),
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `PageFromID`
pub(in crate::code) fn page_from_id(call: &mut Call<'_>) -> Answer {
    call.check_wizard()?;
    let index = call.page_index(PageId(call.int(0)))?;
    answer(call.wizard.pages[index].object)
}

/// `PageIndexFromID`
pub(in crate::code) fn index_from_id(call: &mut Call<'_>) -> Answer {
    call.check_wizard()?;
    answer(call.page_index(PageId(call.int(0)))? as i64)
}

/// `MinimizePathName`
pub(in crate::code) fn minimize_path(call: &mut Call<'_>) -> Answer {
    let (name, width) = (call.text(0), call.int(2));
    let font = call.font(object_at(call, 1))?.letters();
    answer(path::minimize(&name, |text| {
        setup_forms::Metrics::width(&WindowsMetrics, text, &font, false) <= width
    }))
}
