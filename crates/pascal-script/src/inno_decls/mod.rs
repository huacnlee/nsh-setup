//! What Inno Setup gives to `[Code]`: every function, constant, type, class and
//! variable which version 7.2.0 registers.
//!
//! The table comes from the sources which `table.rs` names. It also has the
//! functions which Inno Setup keeps for its own tests, all named `Test…`.

mod table;

use crate::compiler::{Access, ConstValue, Exports, Registry, RegistryError};

/// The name of the attribute which ties a procedure to an event, as in
/// `<event('InitializeWizard')>`.
pub const EVENT_ATTRIBUTE: &str = "Event";

/// A registration.
enum Decl {
    Type(&'static str, &'static str),
    Const(&'static str, &'static str, i64),
    Function(&'static str),
    /// The declaration and the hint for a script which uses it.
    Deprecated(&'static str, &'static str),
    /// A class and its parent, `-` if it has none. With an empty parent the
    /// class is there and gets more members.
    Class(&'static str, &'static str),
    /// These belong to the class before them.
    Method(&'static str),
    Property(&'static str, &'static str, Access),
    Default(&'static str),
    Abstract,
    Variable(&'static str, &'static str),
}

/// Declares everything for `[Code]` in a 32-bit or a 64-bit Setup.
///
/// The host has to supply the functions and classes by their names at run time,
/// and to set the variables `WizardForm` and `UninstallProgressForm`.
pub fn registry(is_64bit: bool) -> Registry {
    let mut r = Registry::new(is_64bit);
    match register(&mut r) {
        Ok(()) => r,
        // The table never changes, and a test reads it.
        Err(e) => unreachable!("{e}"),
    }
}

fn register(r: &mut Registry) -> Result<(), RegistryError> {
    let mut class = "";
    for decl in table::DECLS {
        match *decl {
            Decl::Type(name, text) => r.add_type(name, text)?,
            Decl::Const(name, ty, v) => r.add_constant(name, ty, ConstValue::Int(v))?,
            Decl::Function(text) => r.add_function(text)?,
            Decl::Deprecated(text, hint) => r.add_deprecated_function(text, hint)?,
            Decl::Class(name, parent) => {
                class = name;
                match parent {
                    "" => None,
                    "-" => Some(r.add_class(name, None)?),
                    _ => Some(r.add_class(name, Some(parent))?),
                };
            }
            Decl::Method(text) => {
                r.add_class(class, None)?.method(text)?;
            }
            Decl::Property(name, types, access) => {
                r.add_class(class, None)?.property(name, types, access)?;
            }
            Decl::Default(name) => {
                r.add_class(class, None)?.default_property(name)?;
            }
            Decl::Abstract => {
                r.add_class(class, None)?.set_abstract();
            }
            Decl::Variable(name, ty) => r.add_variable(name, ty)?,
        }
    }
    r.add_event_attribute(EVENT_ATTRIBUTE);
    Ok(())
}

/// The event functions of Inno Setup 7.2.0 with their prototypes.
pub fn exports() -> Exports {
    Exports::inno_setup()
}

/// The classes with their parents, the parents first.
pub fn classes() -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
    table::DECLS.iter().filter_map(|decl| match *decl {
        Decl::Class(_, "") => None,
        Decl::Class(name, "-") => Some((name, None)),
        Decl::Class(name, parent) => Some((name, Some(parent))),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_are_valid() {
        for is_64bit in [false, true] {
            let mut r = Registry::new(is_64bit);
            register(&mut r).unwrap_or_else(|e| panic!("{e}"));
            for name in [
                "RegQueryStringValue",
                "WizardForm",
                "HKLM64",
                "msgButtonNext",
            ] {
                assert!(r.contains(name), "{name}");
            }
            assert!(classes().any(|class| class == ("TWizardForm", Some("TSetupForm"))));
        }
    }
}
