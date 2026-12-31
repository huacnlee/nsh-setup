// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Checking the constants in a text, such as `{app}` and `{reg:HKLM\Software\X,Path|{autopf}}`.

use crate::{
    format::format,
    messages,
    text::{const_pos, const_split_once, decode_const_percent, skip_past_const},
};

/// The constants whose name is followed by a parameter.
pub const WITH_PARAMETER: &[&str] = &["cm", "code", "drive", "ini", "param", "reg"];

/// The registry root names that scripts use, without a `32` or `64` suffix.
pub const REGISTRY_ROOTS: &[&str] = &["HKA", "HKCR", "HKCU", "HKLM", "HKU", "HKCC"];

const GENERAL: &[&str] = &[
    "src",
    "srcexe",
    "tmp",
    "app",
    "win",
    "sys",
    "sd",
    "groupname",
    "commonfonts",
    "commonpf",
    "commonpf32",
    "commonpf64",
    "commoncf",
    "commoncf32",
    "commoncf64",
    "autopf",
    "autopf32",
    "autopf64",
    "autocf",
    "autocf32",
    "autocf64",
    "computername",
    "dao",
    "cmd",
    "wizardhwnd",
    "sysuserinfoname",
    "sysuserinfoorg",
    "userinfoname",
    "userinfoorg",
    "userinfoserial",
    "uninstallexe",
    "language",
    "syswow64",
    "sysnative",
    "log",
    "dotnet11",
    "dotnet20",
    "dotnet2032",
    "dotnet2064",
    "dotnet40",
    "dotnet4032",
    "dotnet4064",
    "group",
    "commondesktop",
    "commonstartmenu",
    "commonprograms",
    "commonstartup",
    "commonappdata",
    "commondocs",
    "commontemplates",
    "autodesktop",
    "autostartmenu",
    "autoprograms",
    "autostartup",
    "autoappdata",
    "autodocs",
    "autotemplates",
    "autofavorites",
    "autofonts",
];

/// Constants that refer to the area of the user who runs the installer.
const USER_AREA: &[&str] = &[
    "username",
    "userdesktop",
    "userstartmenu",
    "userprograms",
    "userstartup",
    "userappdata",
    "userdocs",
    "usertemplates",
    "userfavorites",
    "usersendto",
    "userfonts",
    "localappdata",
    "userpf",
    "usercf",
    "usersavedgames",
];

const RENAMED: &[(&str, &str)] = &[
    ("fonts", "commonfonts"),
    ("sendto", "usersendto"),
    ("pf", "commonpf"),
    ("pf32", "commonpf32"),
    ("pf64", "commonpf64"),
    ("cf", "commoncf"),
    ("cf32", "commoncf32"),
    ("cf64", "commoncf64"),
];

/// Returns the current name of a constant that has been renamed.
#[must_use]
pub fn renamed(name: &str) -> Option<&'static str> {
    RENAMED
        .iter()
        .find(|(old, _)| *old == name)
        .map(|&(_, new)| new)
}

/// The constants that only some parameters allow, for registry data.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct Allowed {
    /// Allows `{olddata}`.
    pub old_data: bool,
    /// Allows `{break}`.
    pub line_break: bool,
}

impl Allowed {
    /// Sets [`old_data`](Self::old_data).
    #[must_use]
    pub fn old_data(mut self, old_data: bool) -> Self {
        self.old_data = old_data;
        self
    }

    /// Sets [`line_break`](Self::line_break).
    #[must_use]
    pub fn line_break(mut self, line_break: bool) -> Self {
        self.line_break = line_break;
        self
    }
}

/// Receives what the checked constants refer to.
pub trait Visitor {
    /// A constant that has been renamed is used by its old name.
    fn renamed(&mut self, old: &str, new: &'static str);
    /// A constant of the user's area is used.
    fn user_area(&mut self, name: &str);
    /// `{code:...}` calls a function of the `[Code]` section, which takes and returns a string.
    ///
    /// # Errors
    ///
    /// Returns a message when the function cannot be called that way.
    fn code_function(&mut self, name: &str) -> Result<(), String>;
    /// `{cm:...}` uses a custom message.
    fn custom_message(&mut self, name: &str);
}

/// Checks the constants in a text, and returns whether it has any.
///
/// # Errors
///
/// Returns the compiler's message for a constant that is unknown, malformed or not allowed here.
pub fn check(text: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<bool, String> {
    let mut found = false;
    let mut at = 0;
    while let Some(open) = text[at..].find('{') {
        let start = at + open;
        if text[start + 1..].starts_with('{') {
            at = start + 2;
            continue;
        }
        found = true;
        at = skip_past_const(text, start)
            .ok_or_else(|| format(messages::UNTERMINATED_CONST, &[&&text[start + 1..]]))?;
        check_one(&text[start + 1..at - 1], allowed, visitor)?;
    }
    Ok(found)
}

fn check_one(constant: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<(), String> {
    if let Some(new) = renamed(constant) {
        visitor.renamed(constant, new);
        return check_one(new, allowed, visitor);
    }
    if constant == "\\" || GENERAL.contains(&constant) {
        return Ok(());
    }
    if USER_AREA.contains(&constant) {
        visitor.user_area(constant);
        return Ok(());
    }
    if let "olddata" | "break" = constant {
        let ok = if constant == "break" {
            allowed.line_break
        } else {
            allowed.old_data
        };
        return if ok {
            Ok(())
        } else {
            Err(format(messages::CONST_CANNOT_USE, &[&constant]))
        };
    }

    // `Ok(false)` stands for a malformed constant; an error comes from a constant inside of it.
    let (valid, message) = if let Some(env) = constant.strip_prefix('%') {
        let (name, default) = split_default(env);
        (
            check_parts(&[name, default], allowed, visitor)?,
            messages::BAD_ENV_CONST,
        )
    } else if let Some(reg) = constant.strip_prefix("reg:") {
        (check_reg(reg, allowed, visitor)?, messages::BAD_REG_CONST)
    } else if let Some(ini) = constant.strip_prefix("ini:") {
        (check_ini(ini, allowed, visitor)?, messages::BAD_INI_CONST)
    } else if let Some(param) = constant.strip_prefix("param:") {
        let (name, default) = split_default(param);
        (
            check_parts(&[name, default], allowed, visitor)?,
            messages::BAD_PARAM_CONST,
        )
    } else if let Some(code) = constant.strip_prefix("code:") {
        (
            check_code(code, allowed, visitor)?,
            messages::BAD_CODE_CONST,
        )
    } else if let Some(drive) = constant.strip_prefix("drive:") {
        (
            check_parts(&[drive], allowed, visitor)?,
            messages::BAD_DRIVE_CONST,
        )
    } else if let Some(message) = constant.strip_prefix("cm:") {
        (
            check_message(message, allowed, visitor)?,
            messages::BAD_CUSTOM_MESSAGE_CONST,
        )
    } else {
        (false, messages::UNKNOWN_CONST)
    };
    if valid {
        Ok(())
    } else {
        Err(format(message, &[&constant]))
    }
}

/// Splits off the text after `|`: a default value, or the parameter of a `{code:...}` constant.
#[must_use]
pub fn split_default(text: &str) -> (&str, &str) {
    const_split_once(text, '|').unwrap_or((text, ""))
}

fn check_parts(
    parts: &[&str],
    allowed: Allowed,
    visitor: &mut dyn Visitor,
) -> Result<bool, String> {
    let Some(decoded) = parts
        .iter()
        .map(|p| decode_const_percent(p))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(false);
    };
    for part in &decoded {
        check(part, allowed, visitor)?;
    }
    Ok(true)
}

fn check_reg(text: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<bool, String> {
    let Some((root, rest)) = const_split_once(text, '\\') else {
        return Ok(false);
    };
    let root = if root.len() >= 2 {
        root.strip_suffix("32")
            .or(root.strip_suffix("64"))
            .unwrap_or(root)
    } else {
        root
    };
    if !REGISTRY_ROOTS.iter().any(|r| r.eq_ignore_ascii_case(root)) {
        return Ok(false);
    }
    let (path, default) = split_default(rest);
    match const_split_once(path, ',') {
        Some((subkey, value)) => check_parts(&[subkey, value, default], allowed, visitor),
        None => Ok(false),
    }
}

fn check_ini(text: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<bool, String> {
    let Some((filename, rest)) = const_split_once(text, ',').filter(|(f, _)| !f.is_empty()) else {
        return Ok(false);
    };
    let (path, default) = split_default(rest);
    match const_split_once(path, ',') {
        Some((section, key)) => check_parts(&[filename, section, key, default], allowed, visitor),
        None => Ok(false),
    }
}

fn check_code(text: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<bool, String> {
    let (function, parameter) = split_default(text);
    if function.is_empty() {
        return Ok(false);
    }
    let (Some(function), Some(parameter)) = (
        decode_const_percent(function),
        decode_const_percent(parameter),
    ) else {
        return Ok(false);
    };
    check(&parameter, allowed, visitor)?;
    visitor.code_function(&function)?;
    Ok(true)
}

fn check_message(text: &str, allowed: Allowed, visitor: &mut dyn Visitor) -> Result<bool, String> {
    // A message has the arguments %1 to %9.
    const MAX_ARGUMENTS: usize = 9;

    let (name, mut rest) = match const_pos(',', text) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let mut count = 0;
    while let Some(arguments) = rest {
        if count == MAX_ARGUMENTS {
            return Ok(false);
        }
        let argument;
        (argument, rest) = match const_split_once(arguments, ',') {
            Some((argument, after)) => (argument, Some(after)),
            None => (arguments, None),
        };
        if !check_parts(&[argument], allowed, visitor)? {
            return Ok(false);
        }
        count += 1;
    }
    visitor.custom_message(name);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<String>);

    impl Visitor for Log {
        fn renamed(&mut self, old: &str, new: &'static str) {
            self.0.push(format!("renamed {old} {new}"));
        }

        fn user_area(&mut self, name: &str) {
            self.0.push(format!("user {name}"));
        }

        fn code_function(&mut self, name: &str) -> Result<(), String> {
            self.0.push(format!("code {name}"));
            Ok(())
        }

        fn custom_message(&mut self, name: &str) {
            self.0.push(format!("cm {name}"));
        }
    }

    fn run(text: &str) -> (Result<bool, String>, Vec<String>) {
        let mut log = Log::default();
        (check(text, Allowed::default(), &mut log), log.0)
    }

    #[test]
    fn accepts_constants() {
        assert_eq!(run("plain {{text}"), (Ok(false), vec![]));
        for text in [
            "{app}\\x",
            "{\\}",
            "{%PATH|C:\\}",
            "{reg:HKLM64\\Software\\X,Path|{app}}",
            "{ini:{win}\\a.ini,S,K|d}",
            "{param:x|y}",
            "{drive:{src}}",
        ] {
            assert_eq!(run(text), (Ok(true), vec![]), "{text}");
        }
    }

    #[test]
    fn reports_what_constants_refer_to() {
        assert_eq!(
            run("{pf}{userdocs}").1,
            ["renamed pf commonpf", "user userdocs"]
        );
        assert_eq!(
            run("{code:F%41|{localappdata}}").1,
            ["user localappdata", "code FA"]
        );
        assert_eq!(
            run("{cm:Hello,{username},b}").1,
            ["user username", "cm Hello"]
        );
        assert_eq!(
            run("{sendto}").1,
            ["renamed sendto usersendto", "user usersendto"]
        );
    }

    #[test]
    fn rejects_bad_constants() {
        for (text, message, arg) in [
            ("{app", messages::UNTERMINATED_CONST, "app"),
            ("{}", messages::UNKNOWN_CONST, ""),
            ("{App}", messages::UNKNOWN_CONST, "App"),
            ("{break}", messages::CONST_CANNOT_USE, "break"),
            ("{reg:HKXX\\a,b}", messages::BAD_REG_CONST, "reg:HKXX\\a,b"),
            ("{reg:HKLM\\a}", messages::BAD_REG_CONST, "reg:HKLM\\a"),
            ("{ini:,a,b}", messages::BAD_INI_CONST, "ini:,a,b"),
            ("{code:}", messages::BAD_CODE_CONST, "code:"),
            ("{%a%2}", messages::BAD_ENV_CONST, "%a%2"),
            (
                "{cm:a,1,2,3,4,5,6,7,8,9,10}",
                messages::BAD_CUSTOM_MESSAGE_CONST,
                "cm:a,1,2,3,4,5,6,7,8,9,10",
            ),
            ("{param:a|{x}}", messages::UNKNOWN_CONST, "x"),
        ] {
            assert_eq!(run(text).0, Err(format(message, &[&arg])), "{text}");
        }
        let allowed = Allowed::default().line_break(true);
        assert_eq!(check("{break}", allowed, &mut Log::default()), Ok(true));
    }
}
