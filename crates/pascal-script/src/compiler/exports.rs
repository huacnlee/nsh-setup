// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The functions of a script which the host calls, after `Compiler.ScriptCompiler.pas` (Inno
//! Setup).

use super::{
    Compiler,
    expr::{Arg, Callee},
    messages::Error,
    parse::Attribute,
    types::Decl,
};
use crate::bytecode::Mode;

/// A place outside of the source, such as a line of `[Files]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The name of the file, empty for the main one.
    pub file: String,
    /// The line, counted from 1.
    pub line: u32,
}

#[derive(Clone, Debug)]
struct Export {
    name: String,
    decl: String,
    allow_attribute: bool,
    required: Option<Place>,
    found: bool,
}

/// The functions which the host may call.
///
/// The prototype of one is the type of the result, or `0` for a procedure, and
/// then ` @Type` for each parameter by value and ` !Type` for each one by
/// reference: `Boolean @LongInt` for `function (PageID: Integer): Boolean`. A
/// type has the name which it was declared with, so that `Integer` is `LongInt`.
#[derive(Clone, Debug, Default)]
pub struct Exports {
    list: Vec<Export>,
    /// The procedures of the script.
    functions: Vec<String>,
}

type Failure = (String, Place);

impl Exports {
    /// No functions.
    pub fn new() -> Self {
        Self::default()
    }

    /// The event functions which Inno Setup itself calls.
    pub fn inno_setup() -> Self {
        let mut e = Self::new();
        for (name, decl) in [
            ("InitializeSetup", "Boolean"),
            ("DeinitializeSetup", "0"),
            ("CurStepChanged", "0 @TSetupStep"),
            ("NextButtonClick", "Boolean @LongInt"),
            ("BackButtonClick", "Boolean @LongInt"),
            ("CancelButtonClick", "0 @LongInt !Boolean !Boolean"),
            ("ShouldSkipPage", "Boolean @LongInt"),
            ("CurPageChanged", "0 @LongInt"),
            ("CheckPassword", "Boolean @String"),
            ("NeedRestart", "Boolean"),
            ("RegisterPreviousData", "0 @LongInt"),
            ("CheckSerial", "Boolean @String"),
            ("InitializeWizard", "0"),
            ("RegisterExtraCloseApplicationsResources", "0"),
            ("CurInstallProgressChanged", "0 @LongInt @LongInt"),
            (
                "UpdateReadyMemo",
                "String @String @String @String @String @String @String @String @String",
            ),
            ("GetCustomSetupExitCode", "LongInt"),
            ("PrepareToInstall", "String !Boolean"),
            ("InitializeUninstall", "Boolean"),
            ("DeinitializeUninstall", "0"),
            ("CurUninstallStepChanged", "0 @TUninstallStep"),
            ("UninstallNeedRestart", "Boolean"),
            ("InitializeUninstallProgressForm", "0"),
        ] {
            e.add(name, decl, true, None);
        }
        e
    }

    /// Adds a function (`AddExport`). With `allow_attribute` a procedure with
    /// another name can stand in for it with `<event('Name')>`. With `required`
    /// it is an error if the function is missing, and the place says what needs
    /// it. A function can have several prototypes.
    pub fn add(&mut self, name: &str, decl: &str, allow_attribute: bool, required: Option<Place>) {
        if let Some(i) = self.find(name, Some(decl)) {
            let e = &mut self.list[i];
            if e.required.is_none() {
                e.required = required;
            }
            e.allow_attribute &= allow_attribute;
            return;
        }
        self.list.push(Export {
            name: name.to_string(),
            decl: decl.to_string(),
            allow_attribute,
            required,
            found: false,
        });
    }

    fn find(&self, name: &str, decl: Option<&str>) -> Option<usize> {
        self.list.iter().position(|e| {
            e.name.eq_ignore_ascii_case(name) && decl.is_none_or(|d| e.decl.eq_ignore_ascii_case(d))
        })
    }

    /// `CheckExports` of the script compiler: whether all is there.
    pub(crate) fn check(&self) -> Result<(), Failure> {
        for e in &self.list {
            if let (Some(place), false) = (&e.required, e.found) {
                let name = &e.name;
                let known = self.functions.iter().any(|f| f.eq_ignore_ascii_case(name));
                let problem = if known {
                    "found but not with a compatible prototype"
                } else {
                    "not found"
                };
                return Err((
                    format!("Required function or procedure '{name}' {problem}"),
                    place.clone(),
                ));
            }
        }
        Ok(())
    }
}

impl Compiler {
    /// `MakeDecl`.
    fn make_decl(&self, decl: &Decl) -> String {
        let name = |t| self.env.get(self.env.resolve(t)).name.as_str();
        let mut s = decl.result.map_or("0", name).to_string();
        for p in &decl.params {
            s.push_str(if p.mode == Mode::In { " @" } else { " !" });
            s.push_str(p.ty.map_or("", name));
        }
        s
    }

    /// Notes the event which an attribute names for a procedure of the script.
    pub(crate) fn apply_event(&mut self, proc: usize, attr: Option<Attribute>) -> Option<()> {
        let Some(a) = attr else { return Some(()) };
        let attribute = &a.name;
        let p = self.script(proc);
        let decl_pos = p.pos;
        let fail = |c: &mut Self, text: String| c.fail_at(a.pos, Error::Custom(text));
        if self.exports.find(&p.name, None).is_some() {
            let text = format!(
                "\"{attribute}\" attribute not allowed for function or procedure \"{}\"",
                p.name
            );
            return fail(self, text);
        }
        let base = self.env.base(a.value.ty);
        let value = String::from_utf16_lossy(&a.value.as_wide(base).unwrap_or_default());
        if value.is_empty() {
            return fail(
                self,
                format!("Empty \"{attribute}\" attribute value not allowed"),
            );
        }
        let decl = self.make_decl(&p.decl);
        if let Some(i) = self.exports.find(&value, Some(&decl)) {
            let e = &mut self.exports.list[i];
            if !e.allow_attribute {
                let text = format!("\"{attribute}\" attribute value \"{value}\" not allowed");
                return fail(self, text);
            }
            e.found = true;
            self.script_mut(proc).events.push(value);
            return Some(());
        }
        if self.exports.find(&value, None).is_some() {
            let text =
                format!("Invalid function or procedure prototype for attribute value \"{value}\"");
            return self.fail_at(decl_pos, Error::Custom(text));
        }
        fail(
            self,
            format!("\"{attribute}\" attribute value \"{value}\" invalid"),
        )
    }

    /// Checks the procedures of the script against the exports of their name.
    pub(crate) fn check_exports(&mut self) -> Option<()> {
        let mut functions = vec![];
        let mut found = vec![];
        let mut wrong = None;
        for p in self.scripts() {
            functions.push(p.name.clone());
            if let Some(i) = self.exports.find(&p.name, Some(&self.make_decl(&p.decl))) {
                found.push(i);
            } else if self.exports.find(&p.name, None).is_some() {
                wrong = Some((p.pos, format!("Invalid prototype for '{}'", p.original)));
                break;
            }
        }
        for i in found {
            self.exports.list[i].found = true;
        }
        self.exports.functions = functions;
        match wrong {
            Some((pos, text)) => self.fail_at(pos, Error::Custom(text)),
            None => Some(()),
        }
    }

    /// Imports a registered procedure as it is declared. False if a parameter has no type.
    pub(crate) fn import_registered(&mut self, reg: usize) -> bool {
        let decl = self.env.procs[reg].decl.clone();
        let types: Option<Vec<_>> = decl.params.iter().map(|p| p.ty).collect();
        let Some(types) = types else {
            return false;
        };
        let args: Vec<_> = decl
            .params
            .iter()
            .map(|p| Arg {
                value: None,
                expected: p.ty,
                mode: p.mode,
            })
            .collect();
        self.import_proc(&Callee::Reg(reg), &args, types, decl.result);
        true
    }

    /// `OnBeforeOutput`: functions of the host can stand in for required ones
    /// which the script does not have.
    pub(crate) fn exports_from_host(&mut self) -> Result<(), Failure> {
        for i in 0..self.exports.list.len() {
            let e = self.exports.list[i].clone();
            let (Some(place), false) = (e.required, e.found) else {
                continue;
            };
            let Some(Callee::Reg(reg)) = self.find_proc(&e.name.to_ascii_uppercase()) else {
                continue;
            };
            let decl = self.env.procs[reg].decl.clone();
            let same = self.make_decl(&decl).eq_ignore_ascii_case(&e.decl);
            if !same || !self.import_registered(reg) {
                let text = format!(
                    "Function or procedure '{}' prototype is incompatible",
                    e.name
                );
                return Err((text, place));
            };
            self.exports.list[i].found = true;
        }
        Ok(())
    }
}
