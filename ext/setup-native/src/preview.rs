//! A sample installer that installs nothing, to see the windows without Windows.
//!
//! `NSH_SETUP_PREVIEW` names what is shown: `wizard`, which is the default, `uninstall`,
//! `language`, `folder`, `disk` or `shared-file`. With `:dark` or `:light` behind it, the
//! windows are so. `NSH_SETUP_PREVIEW_PAGE` is the name of the page that the wizard opens with.

use std::{collections::HashMap, sync::Once, time::Duration};

use setup_forms::{
    Approximate, Contents, Control, Data, DiskForm, Folder, FolderForm, Id, ImageBox, Input, Kind,
    LanguageForm, LetterCase, Rect, Shape, SharedFileForm, Style, Texts, Tree, UninstallForm,
    WizardForm, check_list, images, modal_result, rich_text::decode_latin,
};

use crate::{Appearance, Remote};

struct English(HashMap<&'static str, String>);

impl English {
    fn new() -> Self {
        let lines = include_str!("../../../files/Default.isl").lines();
        let texts = lines.filter(|line| !line.starts_with(';'));
        let texts = texts.filter_map(|line| line.split_once('='));
        let texts = texts.map(|(name, text)| {
            let text = text.replace("%n", "\n").replace("%1", "My Program");
            let text = text.replace("[name/ver]", "My Program version 1.5");
            (name, text.replace("[name]", "My Program"))
        });
        Self(texts.collect())
    }
}

impl Texts for English {
    fn text(&self, name: &str) -> String {
        self.0.get(name).cloned().unwrap_or_default()
    }

    fn expanded(&self, name: &str) -> String {
        self.text(name)
    }
}

const LICENSE: &str = r#"{\rtf1\ansi\ansicpg1252{\colortbl ;\red0\green102\blue204;}\fs28\b Sample License\b0\fs24\par\par This text is shown by the preview only. It stands for the license of an app.\par\par\b 1. Use\b0\par You may look at this window for as long as you like, on any number of computers.\par\par\b 2. No warranty\b0\par The preview is provided \ldblquote as is\rdblquote , without warranty of any kind.\par\par\b 3. More\b0\par\li360 See {\field{\*\fldinst{HYPERLINK "https://nsh.dev/"}}{\fldrslt{\ul\cf1 nsh.dev}}} for what draws it.\par\pard\par Some more lines, so that there is something to scroll.\par\par One.\par Two.\par Three.\par Four.\par Five.\par Six.\par Seven.\par Eight.\par}"#;

/// Starts the sample, unless there is a real installer.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        if crate::shared().is_some() {
            return;
        }
        let remote = Remote::new();
        std::thread::spawn(move || run(remote));
    });
}

struct Sample {
    tree: Tree,
    remote: Remote,
    texts: English,
    appearance: Appearance,
    /// What the page of the script heard of the keys and the mouse.
    typed: String,
}

fn run(remote: Remote) {
    let wanted = std::env::var("NSH_SETUP_PREVIEW").unwrap_or_default();
    let (window, look) = wanted.split_once(':').unwrap_or((&wanted, ""));
    let mut sample = Sample {
        tree: Tree::default(),
        remote,
        texts: English::new(),
        appearance: match look {
            "dark" => Appearance::Dark,
            "light" => Appearance::Light,
            _ if is_system_dark() => Appearance::Dark,
            _ => Appearance::Light,
        },
        typed: String::new(),
    };
    sample.set_images();
    let theme = std::env::var_os("NSH_SETUP_PREVIEW_THEME");
    if let Some(theme) = theme.and_then(|file| std::fs::read_to_string(file).ok()) {
        sample.remote.set_theme(&theme);
    }
    let form = match window {
        "uninstall" => sample.uninstall(),
        "language" => sample.language(),
        "folder" => sample.folder(None).form,
        "disk" => sample.disk(),
        "shared-file" => sample.shared_file(),
        _ => return sample.wizard(),
    };
    sample.wait_for_dialog(form);
    std::process::exit(0);
}

impl Sample {
    /// The pictures that installers have without some of their own.
    fn set_images(&self) {
        macro_rules! picture {
            ($name:literal) => {
                include_bytes!(concat!("../../../crates/iss-compiler/assets/", $name)).as_slice()
            };
        }
        let (wizard, small) = match self.appearance {
            Appearance::Dark => (
                picture!("WizardImage150_Dark.png"),
                picture!("WizardSmallImage250_Dark.png"),
            ),
            _ => (
                picture!("WizardImage150.png"),
                picture!("WizardSmallImage250.png"),
            ),
        };
        for (number, image) in [
            (images::WIZARD, wizard),
            (images::WIZARD_SMALL, small),
            (images::SETUP, small),
            (images::UNINSTALL, small),
        ] {
            self.remote.set_image(number, "image/png", image);
        }
    }

    fn show(&mut self) {
        let (tree, appearance) = (&self.tree, self.appearance);
        self.remote.show(tree, 96, appearance, &decode_latin);
    }

    /// Does what each control does by itself.
    fn apply(&mut self, input: &Input) {
        if !self.tree.apply(input) {
            return;
        }
        if let Input::Expand(id, index, is_open) = input
            && let Data::Folders(folders) = &mut self.tree[*id].data
        {
            folders.items[*index].is_expanded = *is_open;
        }
        let add =
            matches!(input, Input::Click(button) if self.tree[*button].name == "NewFolderButton");
        if (add || matches!(input, Input::Rename(..)))
            && let Some(form) = self.tree.form_of(input.control())
            && let Some(id) = self.tree.find(form, "FolderTreeView")
            && let Some(path) = self.tree.find(form, "PathEdit")
            && let Data::Folders(folders) = &mut self.tree[id].data
        {
            if add && let Some(parent) = folders.selected {
                let name = self.texts.text("NewFolderName");
                folders.items[parent].has_children = true;
                folders.items[parent].is_expanded = true;
                folders.selected = Some(folders.items.len());
                folders.renamed = folders.selected;
                folders.items.push(Folder {
                    parent: Some(parent),
                    path: format!("{}\\{name}", folders.items[parent].path),
                    name,
                    is_new: true,
                    ..Folder::default()
                });
            } else if let Input::Rename(_, index, name) = input
                && let Some(parent) = folders.items[*index].parent
            {
                folders.items[*index].name = name.clone();
                folders.items[*index].path = format!("{}\\{name}", folders.items[parent].path);
            } else {
                return;
            }
            let directory = folders.directory().to_owned();
            self.tree.set_edit(path, &directory);
        }
    }

    /// Shows a window until a button ends it, and returns with what.
    fn wait_for_dialog(&mut self, form: Id) -> i32 {
        self.tree[form].is_visible = true;
        loop {
            self.show();
            let Some(input) = self.remote.wait(None) else {
                return modal_result::CANCEL;
            };
            self.apply(&input);
            let result = match input {
                Input::Close(_) => modal_result::CANCEL,
                Input::Click(id) => match self.tree[id].data {
                    Data::Button { modal_result, .. } => modal_result,
                    _ => 0,
                },
                _ => 0,
            };
            if result != 0 {
                return result;
            }
        }
    }

    fn language(&mut self) -> Id {
        let languages = ["English", "Deutsch", "Nederlands", "日本語", "简体中文"];
        let languages = languages.map(str::to_owned);
        let style = Style::default();
        let choice = (languages.as_slice(), 0);
        LanguageForm::new(&mut self.tree, &style, &Approximate, &self.texts, choice).form
    }

    fn folder(&mut self, directory: Option<&str>) -> FolderForm {
        let style = Style::default();
        let form = FolderForm::new(&mut self.tree, &style, &Approximate, &self.texts, false);
        let directory = directory.unwrap_or(r"C:\Program Files\My Program");
        self.tree.set_edit(form.path_edit, directory);
        self.tree[form.new_folder_button].is_enabled = true;
        self.tree[form.ok_button].is_enabled = true;
        if let Data::Folders(folders) = &mut self.tree[form.folder_tree_view].data {
            let add = |parent, name: &str, has_children, is_expanded| Folder {
                parent,
                name: name.to_owned(),
                path: name.to_owned(),
                has_children,
                is_expanded,
                ..Folder::default()
            };
            folders.items = vec![
                add(None, "Windows (C:)", true, true),
                add(Some(0), "Program Files", true, true),
                add(Some(1), "Common Files", true, false),
                add(Some(1), "My Program", false, false),
                add(Some(0), "Users", true, false),
                add(None, "Data (D:)", true, false),
            ];
            folders.selected = Some(3);
            folders.items[3].path = directory.to_owned();
        }
        self.tree.focus(form.folder_tree_view);
        form
    }

    fn disk(&mut self) -> Id {
        let label = self
            .texts
            .text("SelectDiskLabel2")
            .replace("My Program", "2");
        let (style, contents) = (Style::default(), (label.as_str(), r"C:\Downloads"));
        DiskForm::new(&mut self.tree, &style, &Approximate, &self.texts, contents).form
    }

    fn shared_file(&mut self) -> Id {
        let (style, file) = (Style::default(), ("shared.dll", r"C:\Windows\System32"));
        SharedFileForm::new(&mut self.tree, &style, &Approximate, &self.texts, file).form
    }

    fn uninstall(&mut self) -> Id {
        let title = self.texts.text("UninstallAppFullTitle");
        let description = self.texts.text("UninstallStatusLabel");
        let status = self.texts.text("StatusUninstalling");
        let texts = (title.as_str(), description.as_str(), status.as_str());
        let style = Style::default();
        let form = UninstallForm::new(&mut self.tree, &style, &Approximate, &self.texts, texts);
        if let Data::Progress { position, .. } = &mut self.tree[form.progress_bar].data {
            *position = 150;
        }
        form.form
    }

    fn wizard(mut self) {
        let item = |caption: &str, level, sub_item: &str, is_checked| check_list::Item {
            caption: caption.to_owned(),
            sub_item: sub_item.to_owned(),
            level,
            state: match is_checked {
                true => check_list::State::Checked,
                false => check_list::State::Unchecked,
            },
            is_enabled: true,
            ..check_list::Item::default()
        };
        let contents = Contents {
            caption: self
                .texts
                .text("SetupWindowTitle")
                .replace("%1", "My Program"),
            disk_space: "At least 48.2 MB of free disk space is required.".to_owned(),
            types: [
                "Full installation",
                "Compact installation",
                "Custom installation",
            ]
            .map(str::to_owned)
            .to_vec(),
            allows_no_icons: true,
            documents: [LICENSE.into(), "Information.".into(), "Information.".into()],
            image_opacity: 255,
            stretches_images: true,
            has_square_image: true,
            ..Contents::default()
        };
        let (style, metrics) = (Style::default(), Approximate);
        let form = WizardForm::new(&mut self.tree, &style, &metrics, &self.texts, &contents);
        self.tree[form.form].is_visible = true;
        self.tree
            .set_edit(form.dir_edit, r"C:\Program Files\My Program");
        self.tree.set_edit(form.group_edit, "My Program");
        self.tree[form.components_disk_space_label].text =
            "Current selection requires at least 48.2 MB of disk space.".to_owned();
        self.tree[form.license_not_accepted_radio].data = Data::Check(Some(true));
        if let Data::List(list) = &mut self.tree[form.types_combo].data {
            list.index = Some(0);
        }
        if let Data::CheckList { list, .. } = &mut self.tree[form.components_list].data {
            list.items = vec![
                item("Program files", 0, "31.4 MB", true),
                item("Help files", 0, "6.8 MB", true),
                item("English", 1, "3.2 MB", true),
                item("Dutch", 1, "3.6 MB", false),
                item("Samples", 0, "10.0 MB", true),
            ];
        }
        if let Data::CheckList { list, .. } = &mut self.tree[form.tasks_list].data {
            let heading = check_list::Item {
                kind: check_list::ItemKind::Group,
                ..item("Additional shortcuts:", 0, "", false)
            };
            list.items = vec![
                heading,
                item("Create a &desktop shortcut", 1, "", false),
                item("Add to the PATH", 1, "", true),
            ];
        }
        self.tree[form.run_list].is_visible = true;
        if let Data::CheckList { list, .. } = &mut self.tree[form.run_list].data {
            list.items = vec![item("Launch My Program", 0, "", true)];
        }
        let ready = self.texts.text("ReadyLabel2a");
        form.set_ready_label(&mut self.tree, &metrics, &ready);
        self.tree[form.ready_memo].text = "Destination location:\r\n      C:\\Program Files\\My Program\r\n\r\nSetup type:\r\n      Full installation\r\n\r\nSelected components:\r\n      Program files\r\n      Help files\r\n\r\nStart Menu folder:\r\n      My Program".to_owned();
        let finished = self.texts.text("FinishedLabel") + "\n\n" + &self.texts.text("ClickFinish");
        form.set_finished_label(&mut self.tree, &metrics, &finished);
        self.tree[form.yes_radio].is_visible = false;
        self.tree[form.no_radio].is_visible = false;
        self.show_pages(&form);
    }

    /// A page with controls that only scripts use. The first label says what was done last.
    fn script_page(&mut self, form: &WizardForm) -> Id {
        let page = form.add_page(&mut self.tree);
        self.tree[page].name = "ScriptPage".to_owned();
        let mut add = |kind, name: &str, text: &str, place: [i32; 4]| {
            let mut control = Control::new(kind, "", name);
            text.clone_into(&mut control.text);
            let id = self.tree.add(control);
            self.tree.set_parent(id, Some(page));
            let [left, top, width, height] = place;
            self.tree
                .set_bounds(id, Rect::new(left, top, width, height));
            id
        };
        add(Kind::StaticText, "Done", "Nothing done", [0, 0, 260, 16]);
        let label = add(
            Kind::StaticText,
            "ClickLabel",
            "Press this label",
            [0, 24, 160, 16],
        );
        let picture = add(Kind::BitmapButton, "Picture", "", [200, 24, 48, 48]);
        let combo = add(Kind::ComboBox, "Combo", "one", [0, 48, 160, 23]);
        let upper = add(Kind::Edit, "Upper", "", [0, 80, 160, 23]);
        add(Kind::Edit, "Words", "some words", [0, 112, 160, 23]);
        let lines = add(Kind::Memo, "Lines", "first\r\nsecond", [0, 144, 160, 60]);
        let panel = add(Kind::Panel, "Panel", "", [200, 144, 100, 60]);
        add(
            Kind::Button,
            "SelectWord",
            "Select a word",
            [200, 112, 120, 23],
        );
        let bevel = add(Kind::Bevel, "Frame", "", [340, 24, 60, 60]);
        let list = add(Kind::ListBox, "Keys", "", [340, 144, 100, 60]);
        let tree = &mut self.tree;
        for id in [label, panel] {
            tree[id].look.is_clickable = true;
        }
        tree[label].look.cursor = -21;
        tree[label].look.hears.mouse = true;
        tree[combo].look.hears.opening = true;
        tree[lines].look.hears.letters = true;
        tree[list].look.hears.keys = true;
        tree[panel].look.has_edge = true;
        tree[upper].look.letter_case = LetterCase::Upper;
        tree[bevel].look.shape = Shape::Box;
        tree[picture].hint = "Picture".to_owned();
        tree[picture].data = Data::Image(ImageBox {
            image: Some(images::SETUP),
            stretches: true,
            opacity: 255,
            ..ImageBox::default()
        });
        if let Data::List(list) = &mut tree[combo].data {
            list.items = ["one", "two", "three"].map(str::to_owned).to_vec();
            list.is_editable = true;
            list.index = Some(0);
        }
        if let Data::List(own) = &mut tree[list].data {
            own.items = ["first", "second"].map(str::to_owned).to_vec();
        }
        page
    }

    /// Does what the script of that page would do.
    fn run_script(&mut self, page: Id, input: &Input) {
        let id = input.control();
        if self.tree.get(id).is_none_or(|own| own.parent != Some(page))
            || matches!(input, Input::Focus(_))
        {
            return;
        }
        let find = |name| self.tree.find(page, name);
        let (Some(done), Some(words)) = (find("Done"), find("Words")) else {
            return;
        };
        if self.tree[id].name == "SelectWord" {
            let selection = &mut self.tree[words].look.selection;
            (selection.start, selection.length) = (5, 5);
            selection.revision += 1;
            self.tree.focus(words);
        }
        let name = &self.tree[id].name;
        let text = match input {
            Input::Click(_) => format!("{name} clicked"),
            Input::DoubleClick(_) => format!("{name} clicked twice"),
            Input::Change(..) => format!("{name} is {:?}", self.tree[id].text),
            Input::Select(..) => format!("{name} selected {:?}", self.tree[id].text),
            Input::Selection(_, start, length) => {
                format!("{name} has {length} letters from {start}")
            }
            Input::Type(_, letters) => {
                self.typed.push_str(letters);
                return;
            }
            Input::MouseDown(_, mouse) => {
                self.typed = format!("button {}", mouse.button);
                return;
            }
            Input::MouseUp(..) => format!("{name} let go of {}", std::mem::take(&mut self.typed)),
            Input::Open(_) => format!("{name} opens after {:?}", self.typed),
            Input::KeyDown(_, key) => format!("{name} has key {}", key.code),
            _ => return,
        };
        self.tree[done].text = text;
    }

    fn show_pages(&mut self, form: &WizardForm) {
        let script_page = self.script_page(form);
        let pages = [
            (form.welcome_page, ""),
            (form.license_page, "WizardLicense"),
            (form.select_dir_page, "WizardSelectDir"),
            (form.select_components_page, "WizardSelectComponents"),
            (form.select_program_group_page, "WizardSelectProgramGroup"),
            (form.select_tasks_page, "WizardSelectTasks"),
            (script_page, "WizardSelectTasks"),
            (form.ready_page, "WizardReady"),
            (form.installing_page, "WizardInstalling"),
            (form.finished_page, ""),
        ];
        let first = std::env::var("NSH_SETUP_PREVIEW_PAGE").unwrap_or_default();
        let place = |page: &(Id, &str)| self.tree[page.0].name == first;
        let mut current = pages.iter().position(place).unwrap_or(0);
        let mut is_new = true;
        loop {
            let (page, name) = pages[current];
            let is_installing = page == form.installing_page;
            if is_new {
                self.open_page(form, page, name);
            }
            let accepted = matches!(
                self.tree[form.license_accepted_radio].data,
                Data::Check(Some(true))
            );
            self.tree[form.next_button].is_enabled = page != form.license_page || accepted;
            if is_new {
                if let Some(first) = form.first_control(&self.tree, page, false) {
                    self.tree.focus(first);
                }
            }
            is_new = false;
            self.show();
            let input = self
                .remote
                .wait(is_installing.then(|| Duration::from_millis(50)));
            if let Some(input) = &input {
                self.apply(input);
                self.run_script(script_page, input);
            }
            match input {
                None if is_installing => {
                    let Data::Progress {
                        position, maximum, ..
                    } = &mut self.tree[form.progress_gauge].data
                    else {
                        return;
                    };
                    *position += (*maximum / 60).max(1);
                    if position >= maximum {
                        current += 1;
                        is_new = true;
                    }
                }
                None => return,
                Some(Input::Click(id)) if id == form.next_button => {
                    if current + 1 == pages.len() {
                        std::process::exit(0);
                    }
                    current += 1;
                    is_new = true;
                }
                Some(Input::Click(id)) if id == form.back_button => {
                    current -= 1;
                    is_new = true;
                }
                Some(Input::Click(id)) if id == form.dir_browse_button => {
                    let directory = self.tree[form.dir_edit].text.clone();
                    let dialog = self.folder(Some(&directory));
                    if self.wait_for_dialog(dialog.form) == modal_result::OK {
                        let path = self.tree[dialog.path_edit].text.clone();
                        self.tree.set_edit(form.dir_edit, &path);
                    }
                    self.tree.remove(dialog.form);
                }
                Some(Input::Click(id)) if id == form.no_icons_check => {
                    let is_off = matches!(self.tree[id].data, Data::Check(Some(true)));
                    self.tree[form.group_edit].is_enabled = !is_off;
                    self.tree[form.group_browse_button].is_enabled = !is_off;
                }
                Some(Input::Click(id)) if id == form.cancel_button => std::process::exit(0),
                Some(Input::Close(_)) => std::process::exit(0),
                Some(_) => {}
            }
        }
    }

    fn open_page(&mut self, form: &WizardForm, page: Id, name: &str) {
        form.show_page(&mut self.tree, page);
        self.tree[form.page_name_label].text = self.texts.text(name);
        let description = match name {
            "WizardLicense" => "LicenseLabel",
            "WizardSelectDir" => "SelectDirDesc",
            "WizardSelectComponents" => "SelectComponentsDesc",
            "WizardSelectProgramGroup" => "SelectStartMenuFolderDesc",
            "WizardSelectTasks" => "SelectTasksDesc",
            "WizardReady" => "ReadyLabel1",
            _ => "InstallingLabel",
        };
        self.tree[form.page_description_label].text = self.texts.text(description);
        let (is_first, is_last) = (page == form.welcome_page, page == form.finished_page);
        let is_installing = page == form.installing_page;
        self.tree[form.back_button].is_visible = !is_first && !is_last && !is_installing;
        self.tree[form.next_button].is_visible = !is_installing;
        self.tree[form.cancel_button].is_visible = !is_last;
        form.close_gap(&mut self.tree);
        let next = match () {
            () if page == form.ready_page => "ButtonInstall",
            () if is_last => "ButtonFinish",
            () => "ButtonNext",
        };
        self.tree[form.next_button].text = self.texts.text(next);
        self.tree[form.back_button].text = self.texts.text("ButtonBack");
        self.tree[form.cancel_button].text = self.texts.text("ButtonCancel");
        if is_installing {
            self.tree[form.status_label].text = self.texts.text("StatusExtractFiles");
            self.tree[form.filename_label].text = r"C:\Program Files\My Program\app.exe".to_owned();
            if let Data::Progress { position, .. } = &mut self.tree[form.progress_gauge].data {
                *position = 0;
            }
        }
        if let Data::Form { can_close, .. } = &mut self.tree[form.form].data {
            *can_close = !is_last;
        }
    }
}

/// Whether macOS is dark. An installer finds out about Windows by itself, and picks its pictures so too.
fn is_system_dark() -> bool {
    let style = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output();
    style.is_ok_and(|style| style.stdout.starts_with(b"Dark"))
}
