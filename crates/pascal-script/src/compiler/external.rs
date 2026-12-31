// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
//
// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The text after `external`, after `DllExternalProc` in `uPSC_dll.pas` and
//! `Compiler.ScriptCompiler.pas` (Inno Setup).

use crate::bytecode::{CallConv, DllImport, DllScope};

const INVALID: &str = "Invalid External";

/// Reads `function@dll flags`. A flag in the middle counts only between spaces
/// and in small letters, as in the original.
pub(crate) fn parse(spec: &str) -> Result<DllImport, &'static str> {
    let mut s = format!("{spec} ");
    for (flag, prefix) in [("setuponly ", "setup:"), ("uninstallonly ", "uninstall:")] {
        if let Some(p) = s.find(&format!(" {flag}")) {
            s.replace_range(p + 1..p + 1 + flag.len(), "");
            let at = s.rfind('@').map_or(0, |i| i + 1);
            s.insert_str(at, prefix);
            break;
        }
    }
    if s.contains("@uninstall:files:") {
        return Err("\"uninstallonly\" cannot be used with \"files:\"");
    }
    let s = s.trim_end_matches(|c: char| c <= ' ');
    let Some((function, rest)) = s.rsplit_once('@') else {
        return Err(INVALID);
    };

    // The name of the DLL ends at a space, but may have quotes.
    let (dll, flags) = match rest.strip_prefix('"') {
        Some(quoted) => match quoted.split_once('"') {
            Some((dll, flags)) => (dll, flags.strip_prefix(' ').unwrap_or(flags)),
            // Without the second quote, the original takes no name, and all of this for flags.
            None if quoted.contains(' ') => ("", quoted),
            None => (quoted, ""),
        },
        None => rest.split_once(' ').unwrap_or((rest, "")),
    };
    let (conv, flags) = flags.split_once(' ').unwrap_or((flags, ""));
    let (mut delay_load, mut altered_search_path) = (false, false);
    let mut rest = flags;
    while !rest.is_empty() {
        let (flag, next) = rest.split_once(' ').unwrap_or((rest, ""));
        match flag.to_ascii_uppercase().as_str() {
            "DELAYLOAD" => delay_load = true,
            "LOADWITHALTEREDSEARCHPATH" => altered_search_path = true,
            _ => return Err(INVALID),
        }
        rest = next;
    }
    let conv = match conv.to_ascii_uppercase().as_str() {
        "STDCALL" | "" => CallConv::Stdcall,
        "CDECL" => CallConv::Cdecl,
        "REGISTER" => CallConv::Register,
        "PASCAL" => CallConv::Pascal,
        _ => return Err("Invalid Calling Convention"),
    };

    let (scope, dll) = if let Some(dll) = dll.strip_prefix("setup:") {
        (DllScope::SetupOnly, dll)
    } else if let Some(dll) = dll.strip_prefix("uninstall:") {
        (DllScope::UninstallOnly, dll)
    } else {
        (DllScope::Both, dll)
    };
    let files: Vec<_> = match dll.strip_prefix("files:") {
        Some(list) => list.split(',').map(str::to_string).collect(),
        None => vec![],
    };
    let dll = files.first().cloned().unwrap_or_else(|| dll.to_string());
    Ok(DllImport {
        dll,
        files,
        function: function.to_string(),
        conv,
        delay_load,
        altered_search_path,
        scope,
    })
}
