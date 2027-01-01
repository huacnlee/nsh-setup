// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Which entries of the script count.

use iss::expression::{ExpressionError, Options, Scope, Value, evaluate};
use pascal_script::vm;
use setup_format::model::{Conditions, File, FileOptions, Icon, Run, RunOptions, VersionRange};
use setup_win::system::{Architecture, Version};

use crate::{
    Error, Result,
    app::{App, Cx},
    command_line::Mode,
};

/// Why an entry does not fit the version of Windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fit {
    /// It fits.
    Yes,
    /// Only the service pack is too old.
    ServicePackTooLow,
    /// Windows is too old or too new.
    No,
}

/// Compares the version of Windows with `MinVersion` and `OnlyBelowVersion`.
pub fn fits(windows: Version, range: &VersionRange) -> Fit {
    let number = |version: iss::version::WindowsVersion| {
        (
            u32::from(version.major),
            u32::from(version.minor),
            u32::from(version.build),
        )
    };
    let (min, below) = (number(range.min.nt), number(range.only_below.nt));
    let current = (windows.major, windows.minor, windows.build);
    let none = (0, 0, 0);
    if min == none || current < min {
        return Fit::No;
    }
    let same = |other: (u32, u32, u32)| (current.0, current.1) == (other.0, other.1);
    if same(min) && windows.service_pack < range.min.nt_service_pack {
        return Fit::ServicePackTooLow;
    }
    if below != none {
        // Without a build, any build of the version matches.
        let current = match below.2 {
            0 => (current.0, current.1, 0),
            _ => current,
        };
        let service_pack = range.only_below.nt_service_pack;
        if current > below
            || current == below && service_pack == 0
            || same(below) && service_pack != 0 && windows.service_pack >= service_pack
        {
            return Fit::No;
        }
    }
    Fit::Yes
}

/// Turns the values of an expression into those of the script.
fn values(parameters: &[Value]) -> Vec<vm::Value> {
    parameters
        .iter()
        .map(|parameter| match parameter {
            Value::String(text) => text.as_str().into(),
            Value::Integer(number) => (*number).into(),
            Value::Boolean(value) => (*value).into(),
        })
        .collect()
}

/// Runs the functions of the script that an expression names.
struct Script<'a, 'b> {
    cx: &'a mut Cx<'b>,
    /// Whether the functions return something.
    is_check: bool,
}

impl Scope for Script<'_, '_> {
    fn eval(
        &mut self,
        name: &str,
        parameters: &[Value],
    ) -> std::result::Result<bool, ExpressionError> {
        let result = self
            .cx
            .run_function(name, &values(parameters))
            .map_err(|error| ExpressionError(error.text().to_owned()))?;
        Ok(!self.is_check
            || result
                .and_then(|result| result.as_bool())
                .unwrap_or_default())
    }

    fn expand_constant(&mut self, text: &str) -> std::result::Result<String, ExpressionError> {
        self.cx
            .expand(text)
            .map_err(|error| ExpressionError(error.text().to_owned()))
    }
}

impl App {
    fn expression_error(&self, error: &ExpressionError) -> Error {
        self.internal_error(format!(
            "Expression error: {}",
            crate::delphi::add_period(&error.to_string())
        ))
    }

    fn evaluate_names(
        &self,
        expression: &str,
        is_true: impl Fn(&str) -> Result<bool>,
    ) -> Result<bool> {
        let options = Options::default().lazy(true).silent_or(true);
        let mut scope = |name: &str, _: &[Value]| {
            is_true(name).map_err(|error| ExpressionError(error.text().to_owned()))
        };
        evaluate(expression, options, &mut scope).map_err(|error| self.expression_error(&error))
    }

    /// Evaluates an expression of the names of components or tasks.
    pub fn names_match(&self, expression: &str, selected: &[String]) -> Result<bool> {
        self.evaluate_names(expression, |name| {
            Ok(selected
                .iter()
                .any(|selected| selected.eq_ignore_ascii_case(name)))
        })
    }

    /// Evaluates an expression of the names of languages.
    pub fn language_matches(&self, expression: &str) -> Result<bool> {
        let language = self.language_name();
        self.evaluate_names(expression, |name| Ok(language.eq_ignore_ascii_case(name)))
    }

    /// The name of the active language.
    pub fn language_name(&self) -> &str {
        match self.is_uninstaller {
            true => &self.installed.language,
            false => self
                .setup
                .languages
                .get(self.language)
                .map_or("", |language| &language.name),
        }
    }

    /// Evaluates an expression of the names of processor architectures.
    pub fn architecture_matches(&self, expression: &str) -> Result<bool> {
        self.evaluate_names(expression, |name| self.is_architecture(name))
    }

    /// Whether the computer is of a kind that a script names.
    pub fn is_architecture(&self, name: &str) -> Result<bool> {
        let machine = &self.system.machine;
        Ok(match name {
            "win64" => self.system.is_64bit(),
            "arm32compatible" => machine.supports(Architecture::Arm32),
            "x64compatible" => machine.supports(Architecture::X64),
            "x86compatible" => machine.supports(Architecture::X86),
            "arm64" => machine.processor == Architecture::Arm64,
            "x64" | "x64os" => machine.processor == Architecture::X64,
            "x86" | "x86os" => machine.processor == Architecture::X86,
            _ => return Err(format!("Unknown architecture '{name}'").into()),
        })
    }

    /// Whether the selected components and tasks and the language allow an entry.
    pub fn is_selected(&self, components: &str, tasks: &str, languages: &str) -> Result<bool> {
        Ok(
            (components.is_empty() || self.names_match(components, &self.choice.components)?)
                && (tasks.is_empty() || self.names_match(tasks, &self.choice.tasks)?)
                && (languages.is_empty() || self.language_matches(languages)?),
        )
    }
}

impl Cx<'_> {
    /// Evaluates a `Check` parameter.
    pub fn evaluate_check(&mut self, expression: &str) -> Result<bool> {
        if self.vm.is_none() {
            return Err(self.internal_error("\"Check\" parameter with no CodeRunner"));
        }
        let options = Options::default().lazy(true).parameters(true);
        let mut scope = Script {
            cx: self,
            is_check: true,
        };
        evaluate(expression, options, &mut scope).map_err(|error| self.expression_error(&error))
    }

    /// Evaluates a setting that is `yes`, `no` or an expression.
    pub fn evaluate_directive(&mut self, expression: &str) -> Result<bool> {
        match iss::number::str_to_bool(expression) {
            Some(value) => Ok(value),
            None => self.evaluate_check(expression),
        }
    }

    /// Evaluates a `Check` parameter. An error is shown, and counts as no.
    pub fn check(&mut self, expression: &str) -> bool {
        expression.is_empty()
            || self.evaluate_check(expression).unwrap_or_else(|error| {
                self.show_error(&error);
                false
            })
    }

    /// Whether an entry counts.
    pub fn should_process(&mut self, conditions: &Conditions) -> Result<bool> {
        Ok(self.is_selected(
            &conditions.components,
            &conditions.tasks,
            &conditions.languages,
        )? && self.check(&conditions.check))
    }

    fn with_file<T>(&mut self, file: &File, run: impl FnOnce(&mut Self) -> T) -> T {
        self.current_file = (file.dest_name.clone(), file.source.clone());
        let result = run(self);
        self.current_file = Default::default();
        result
    }

    /// Whether a file is installed.
    pub fn should_process_file(&mut self, file: &File) -> Result<bool> {
        if file.options.contains(FileOptions::DONT_COPY) {
            return Ok(false);
        }
        self.with_file(file, |cx| cx.should_process(&file.conditions))
    }

    /// Whether a shortcut is created.
    pub fn should_process_icon(&mut self, icon: &Icon) -> Result<bool> {
        if self.choice.no_icons
            && icon.conditions.tasks.is_empty()
            && icon.name.starts_with("{group}\\")
        {
            return Ok(false);
        }
        self.should_process(&icon.conditions)
    }

    /// Whether a program is run.
    pub fn should_process_run(&mut self, run: &Run) -> Result<bool> {
        let skipped = match self.mode {
            Mode::Normal => RunOptions::SKIP_IF_NOT_SILENT,
            Mode::Silent | Mode::VerySilent => RunOptions::SKIP_IF_SILENT,
        };
        Ok(!run.options.contains(skipped) && self.should_process(&run.conditions)?)
    }

    fn notify(&mut self, expression: &str) {
        if expression.is_empty() {
            return;
        }
        let result = if self.vm.is_none() {
            Err(self.internal_error(
                "\"BeforeInstall\" or \"AfterInstall\" parameter with no CodeRunner",
            ))
        } else {
            let options = Options::default().parameters(true).single_identifier(true);
            let mut scope = Script {
                cx: self,
                is_check: false,
            };
            evaluate(expression, options, &mut scope).map_err(|error| self.expression_error(&error))
        };
        if let Err(error) = result {
            self.show_error(&error);
        }
    }

    /// Runs `BeforeInstall` of an entry.
    pub fn before(&mut self, conditions: &Conditions) {
        self.notify(&conditions.before_install);
    }

    /// Runs `AfterInstall` of an entry.
    pub fn after(&mut self, conditions: &Conditions) {
        self.notify(&conditions.after_install);
    }

    /// Runs `BeforeInstall` of a file.
    pub fn before_file(&mut self, file: &File) {
        self.with_file(file, |cx| cx.before(&file.conditions));
    }

    /// Runs `AfterInstall` of a file.
    pub fn after_file(&mut self, file: &File) {
        self.with_file(file, |cx| cx.after(&file.conditions));
    }
}
