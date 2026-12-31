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
use setup_forms::{Id, Input, Tree};

/// How long a line waits for its control.
const LIMIT: Duration = Duration::from_secs(10);

const PAUSE: Duration = Duration::from_millis(20);

pub(crate) struct Windows {
    tree: Tree,
    inputs: VecDeque<String>,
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
            verb => panic!("unknown input {verb}"),
        })
    }

    fn next(&mut self) -> Option<Input> {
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
}
