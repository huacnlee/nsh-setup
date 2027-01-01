//! Windows that nobody sees, for tests of what a script does with them.
//!
//! The environment variable `NSH_SETUP_INPUTS` names a file with what the user does, one thing on each line:
//!
//! ```text
//! click NextButton
//! change DirEdit C:\\App
//! select TypesCombo 1
//! toggle ComponentsList 2
//! focus DirEdit
//! close WizardForm
//! key DirEdit 65
//! mouse Label 0 3 4
//! move Label 0 3 4
//! open TypesCombo
//! wait 500
//! ```
//!
//! A line waits until its control is shown. What was done is written to the same name with `.out` behind it.

use std::{
    collections::VecDeque,
    env,
    fs::File,
    io::Write,
    thread,
    time::{Duration, Instant},
};

use setup_engine::forms::Screen;
use setup_forms::{Held, Id, Input, Key, Kind, Mouse, Tree};

/// How long a line waits for its control.
const LIMIT: Duration = Duration::from_secs(10);

const PAUSE: Duration = Duration::from_millis(20);

pub(crate) struct Windows {
    tree: Tree,
    inputs: VecDeque<String>,
    following: VecDeque<Input>,
    output: File,
    /// When the next line began to wait.
    since: Instant,
}

impl Windows {
    /// Windows with a user, if the environment has one.
    pub(crate) fn new() -> Option<Self> {
        let path = env::var("NSH_SETUP_INPUTS").ok()?;
        let inputs = std::fs::read_to_string(&path).expect("the inputs can be read");
        Some(Self {
            tree: Tree::default(),
            inputs: inputs.lines().map(str::to_owned).collect(),
            following: VecDeque::new(),
            output: File::create(format!("{path}.out")).expect("the output can be written"),
            since: Instant::now(),
        })
    }

    fn say(&mut self, text: &str) {
        writeln!(self.output, "{text}").expect("the output can be written");
    }

    fn find(&self, name: &str) -> Option<Id> {
        let forms = self.tree.forms().iter().rev();
        let mut forms = forms.filter(|form| self.tree[**form].is_visible);
        let id = forms.find_map(|form| match self.tree[*form].name == name {
            true => Some(*form),
            false => self.tree.find(*form, name),
        })?;
        (self.tree.is_shown(id) && self.tree.is_usable(id)).then_some(id)
    }

    /// What a line says, once its control is there.
    fn read(&self, line: &str) -> Option<Input> {
        let mut words = line.splitn(3, ' ');
        let (verb, name) = (words.next()?, words.next()?);
        let value = words.next().unwrap_or_default();
        let id = self.find(name)?;
        let index = || value.parse().expect("a number stands behind the control");
        Some(match verb {
            "click" => Input::Click(id),
            "double" => Input::DoubleClick(id),
            "change" => Input::Change(id, value.to_owned()),
            "select" => Input::Select(id, index()),
            "toggle" => Input::Toggle(id, index()),
            "focus" => Input::Focus(id),
            "activate" => Input::Activate(id, true),
            "link" => Input::Link(id, value.to_owned()),
            "close" => Input::Close(id),
            "menu" => Input::Menu(id),
            "open" => Input::Open(id),
            "key" => Input::KeyDown(
                id,
                Key {
                    code: value.parse().expect("the number of a key"),
                    held: Held(0),
                    waits: false,
                },
            ),
            "mouse" | "move" => {
                let numbers: Vec<i32> = value
                    .split(' ')
                    .map(|number| number.parse().expect("a button and a place"))
                    .collect();
                let [button, x, y] = numbers[..] else {
                    panic!("a button and a place stand behind the control");
                };
                let button = button as u8;
                let mouse = |held| Mouse { button, held, x, y };
                match verb {
                    "mouse" => Input::MouseDown(id, mouse(Held(Held::LEFT << button))),
                    _ => Input::MouseMove(id, mouse(Held(0))),
                }
            }
            verb => panic!("unknown input {verb}"),
        })
    }

    /// The other parts of a line that is more than one input.
    fn follow(&mut self, first: &Input) {
        const BACKSPACE: u16 = 8;
        const ENTER: u16 = 13;
        const LEFT: u16 = 37;
        const DELETE: u16 = 46;
        let id = first.control();
        match first {
            Input::KeyDown(_, key) => {
                let letter = match key.code {
                    8 | 13 | 27 | 32 | 48..=57 => char::from(key.code as u8),
                    65..=90 => char::from(key.code as u8).to_ascii_lowercase(),
                    _ => '\0',
                };
                if letter != '\0' {
                    self.following
                        .push_back(Input::Type(id, letter.to_string()));
                }
                let control = &self.tree[id];
                let mut units: Vec<u16> = control.text.encode_utf16().collect();
                let selection = control.look.selection;
                let mut start = selection.start.min(units.len());
                let mut end = (start + selection.length).min(units.len());
                let new: &[u16] = match key.code {
                    BACKSPACE | LEFT => {
                        start = start.saturating_sub(usize::from(start == end));
                        &[]
                    }
                    DELETE => {
                        end = (end + usize::from(start == end)).min(units.len());
                        &[]
                    }
                    ENTER if control.kind == Kind::Memo => &[13, 10],
                    _ if letter >= ' ' => &[letter as u16],
                    _ => &[],
                };
                if matches!(control.kind, Kind::Edit | Kind::Memo) {
                    let is_same = start == end && new.is_empty();
                    if key.code == LEFT || !is_same {
                        let place = start + new.len();
                        self.following.push_back(Input::Selection(id, place, 0));
                    }
                    if key.code != LEFT && !is_same {
                        units.splice(start..end, new.iter().copied());
                        let text = String::from_utf16_lossy(&units);
                        self.following.push_back(Input::Change(id, text));
                    }
                }
                self.following.push_back(Input::KeyUp(id, *key));
            }
            Input::MouseDown(_, mouse) => {
                if mouse.button == 0 && self.tree[id].look.is_clickable {
                    self.following.push_back(Input::Click(id));
                }
                let held = Held(mouse.held.0 & !(Held::LEFT << mouse.button));
                self.following
                    .push_back(Input::MouseUp(id, Mouse { held, ..*mouse }));
            }
            _ => {}
        }
    }

    fn next(&mut self) -> Option<Input> {
        if let Some(input) = self.following.pop_front() {
            return Some(input);
        }
        let line = self.inputs.front()?.clone();
        if let Some(time) = line.strip_prefix("wait ") {
            let time = time.parse().expect("a time stands behind \"wait\"");
            if self.since.elapsed() < Duration::from_millis(time) {
                return None;
            }
        }
        let input = self.read(&line);
        let is_late = self.since.elapsed() > LIMIT;
        if input.is_none() && !is_late && !line.starts_with("wait ") {
            return None;
        }
        self.inputs.pop_front();
        self.since = Instant::now();
        self.say(&match is_late {
            true => format!("not there: {line}"),
            false => line,
        });
        if let Some(input) = &input {
            self.follow(input);
        }
        input
    }
}

impl Screen for Windows {
    fn show(&mut self, tree: &Tree, _dpi: i32, _is_dark: bool) {
        self.tree = tree.clone();
    }

    fn wait(&mut self, time: Option<Duration>) -> Option<Input> {
        let start = Instant::now();
        loop {
            if let Some(input) = self.next() {
                return Some(input);
            }
            if time.is_some_and(|time| start.elapsed() >= time) {
                return None;
            }
            thread::sleep(PAUSE);
        }
    }

    fn set_image(&mut self, _number: u32, _png: &[u8]) {}

    fn tells(&self, kind: Kind, event: &str) -> bool {
        kind != Kind::Form && !event.contains("drag")
    }
}
