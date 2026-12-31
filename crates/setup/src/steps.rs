// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! A screen that nobody sees, for tests. It does the steps in a file as a user would, and writes down what the windows
//! show.
//!
//! Each line is a step: `click NextButton`, `text DirEdit C:\App`, `select TypesCombo 1`, `toggle TasksList 0`,
//! `expand FolderTreeView 0`, `rename FolderTreeView 3 Name`, `answer yes` to a box, `close` or
//! `dump`. Controls are those of the window in front.

use std::{collections::VecDeque, fmt::Write as _, fs, io::Write as _, time::Duration};

use setup_engine::{forms::Screen, ui::Question};
use setup_forms::{Data, Id, Input, Tree};
use setup_win::dialogs::Answer;

pub(crate) struct Steps {
    steps: VecDeque<String>,
    out: fs::File,
    tree: Tree,
}

/// The names of the variables with the files of the steps and of what is written down.
const FILES: [&str; 2] = ["NSH_SETUP_STEPS", "NSH_SETUP_STEPS_OUT"];

impl Steps {
    /// Reads the steps, if there are any to do.
    pub(crate) fn from_environment() -> Option<Self> {
        let [steps, out] = FILES.map(std::env::var_os);
        Some(Self {
            steps: fs::read_to_string(steps?)
                .ok()?
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_owned)
                .collect(),
            out: fs::File::create(out?).ok()?,
            tree: Tree::default(),
        })
    }

    fn front(&self) -> Option<Id> {
        let forms = self.tree.forms().iter().rev();
        forms.copied().find(|form| self.tree[*form].is_visible)
    }

    fn describe(&self, id: Id, level: usize, out: &mut String) {
        let control = &self.tree[id];
        let page = match control.data {
            Data::Notebook(page) => page,
            _ => None,
        };
        let state = match &control.data {
            Data::Check(checked) => format!(" {checked:?}"),
            Data::List(list) => format!(" {:?} {:?}", list.index, list.items),
            Data::CheckList { list, .. } => list
                .items
                .iter()
                .map(|item| {
                    format!(
                        "\n{:level$}- {:?} {:?} {:?}{}",
                        "",
                        item.state,
                        item.caption,
                        item.sub_item,
                        if item.is_enabled { "" } else { " disabled" },
                        level = level + 2,
                    )
                })
                .collect(),
            Data::Progress {
                maximum, position, ..
            } => format!(" {position}/{maximum}"),
            Data::Folders(folders) => {
                let mut text = format!(" {:?}", folders.directory());
                for folder in &folders.items {
                    let _ = write!(text, "\n{:level$}- {}", "", folder.path, level = level + 2);
                }
                text
            }
            _ => String::new(),
        };
        let disabled = if control.is_enabled { "" } else { " disabled" };
        let _ = writeln!(
            out,
            "{:level$}{} {:?}{disabled}{state}",
            "", control.name, control.text
        );
        for child in &control.children {
            let is_hidden = matches!(control.data, Data::Notebook(_)) && page != Some(*child);
            if self.tree[*child].is_visible && !is_hidden {
                self.describe(*child, level + 2, out);
            }
        }
    }

    fn note(&mut self, text: &str) {
        let _ = writeln!(self.out, "{text}");
    }

    /// Does a step. Returns nothing for one that is no input.
    fn act(&mut self, step: &str) -> Option<Input> {
        self.note(&format!("> {step}"));
        let form = self.front()?;
        let mut words = step.splitn(3, ' ');
        let (action, name, rest) = (words.next()?, words.next(), words.next().unwrap_or(""));
        match action {
            "dump" => {
                let mut text = String::new();
                self.describe(form, 0, &mut text);
                self.note(&text);
                return None;
            }
            "close" => return Some(Input::Close(form)),
            _ => {}
        }
        let Some(id) = self.tree.find(form, name?) else {
            self.note("no such control");
            return None;
        };
        if !self.tree.is_shown(id) || !self.tree.is_usable(id) {
            self.note("cannot be used");
            return None;
        }
        let (index, tail) = rest.split_once(' ').unwrap_or((rest, ""));
        let index = index.parse();
        Some(match (action, index) {
            ("click", _) => Input::Click(id),
            ("text", _) => Input::Change(id, rest.to_owned()),
            ("select", Ok(index)) => Input::Select(id, index),
            ("toggle", Ok(index)) => Input::Toggle(id, index),
            ("expand", Ok(index)) => Input::Expand(id, index, true),
            ("rename", Ok(index)) => Input::Rename(id, index, tail.to_owned()),
            _ => {
                self.note("no such step");
                return None;
            }
        })
    }
}

impl Screen for Steps {
    fn show(&mut self, tree: &Tree, _: i32, _: bool) {
        self.tree.clone_from(tree);
    }

    fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        // A busy program is left alone.
        if time.is_some() {
            return None;
        }
        while let Some(step) = self.steps.pop_front() {
            if let Some(input) = self.act(&step) {
                return Some(input);
            }
        }
        self.note("no more steps");
        std::process::exit(99);
    }

    fn answer(&mut self, question: &Question<'_>) -> Option<(Answer, bool)> {
        self.note(&format!("box {:?}: {:?}", question.caption, question.text));
        let step = self.steps.pop_front().unwrap_or_default();
        self.note(&format!("> {step}"));
        let answer = match step.as_str() {
            "answer ok" => Answer::OK,
            "answer cancel" => Answer::CANCEL,
            "answer yes" => Answer::YES,
            "answer no" => Answer::NO,
            _ => {
                self.note("the box needs an answer");
                std::process::exit(98);
            }
        };
        Some((answer, false))
    }

    fn set_image(&mut self, number: u32, png: &[u8]) {
        let size = setup_forms::picture::size(png);
        self.note(&format!("image {number}: {size:?}"));
    }
}
