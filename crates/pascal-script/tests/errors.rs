//! The errors, hints and warnings of the compiler, and what the host declares.

#![cfg(all(feature = "compiler", feature = "vm"))]

mod common;

use common::{error, notes, registry};
use pascal_script::{
    bytecode::{CallConv, DllImport, DllScope, Import, ProcKind},
    compiler::{Access, CompileErrorKind, ConstValue, Exports, Place, Registry, compile},
};

/// Compiles for the event functions of Inno Setup.
fn build(source: &str, exports: &Exports) -> Result<pascal_script::compiler::Compiled, String> {
    let mut r = registry();
    r.add_event_attribute("event");
    compile(&r, source, exports).map_err(|e| match e.kind {
        CompileErrorKind::Source(m) => format!("{}:{} {}", m.pos.row, m.pos.col, m.text),
        CompileErrorKind::Unplaced(text) => text,
        CompileErrorKind::Export { text, place } => format!("{}:{} {text}", place.file, place.line),
    })
}

#[test]
fn errors_have_the_text_and_the_place_of_the_original() {
    for (source, row, col, text) in [
        ("begin X := 1; end.", 1, 7, "Unknown identifier 'X'"),
        (
            "var I: Integer;\nbegin\n  I := 'a';\nend.",
            3,
            11,
            "Type mismatch",
        ),
        ("begin\n  Print('a);\nend.", 2, 9, "String error"),
        (
            "begin Print('a', 'b'); end.",
            1,
            22,
            "Invalid number of parameters",
        ),
        ("begin Print; end.", 1, 12, "Invalid number of parameters"),
        ("begin { open", 1, 7, "Comment error"),
        ("begin if 1 then Print('a'); end.", 1, 12, "Type mismatch"),
        ("begin Print('a')", 1, 17, "Unexpected end of file"),
        (
            "var I: Integer; I: String; begin end.",
            1,
            17,
            "Duplicate identifier 'I'",
        ),
        ("var I: Foo; begin end.", 1, 8, "Unknown type 'Foo'"),
        (
            "procedure P; forward; begin end.",
            1,
            11,
            "Unsatisfied Forward P",
        ),
        ("begin Break; end.", 1, 7, "Not in a loop"),
        (
            "const C = 1; begin C := 2; end.",
            1,
            22,
            "Variable Expected",
        ),
        // Only `Chr` makes a character from a number.
        ("begin Print(Char(67)); end.", 1, 20, "Type mismatch"),
        ("label L; begin end.", 1, 20, "Label 'L' not set"),
        (
            "begin case 1 of 1: Print('a') 2: end; end.",
            1,
            31,
            "Semicolon (';') expected",
        ),
        (
            "procedure P(var I: Integer); begin end; begin P(1); end.",
            1,
            50,
            "Variable Expected",
        ),
        (
            "begin Print('a') end; begin end.",
            1,
            21,
            "period ('.') expected",
        ),
        (
            "begin try Print('a'); end; end.",
            1,
            23,
            "Identifier expected",
        ),
        (
            "procedure F; external 'x'; begin end.",
            1,
            28,
            "Invalid External",
        ),
        (
            "procedure F; external 'x@y.dll foo'; begin end.",
            1,
            38,
            "Invalid Calling Convention",
        ),
        (
            "procedure F; external 'x@y.dll stdcall setlasterror'; begin end.",
            1,
            55,
            "Invalid External",
        ),
    ] {
        assert_eq!(error(source), (row, col, text.to_string()), "{source}");
    }
}

#[test]
fn deep_nesting_is_an_error() {
    let n = 100_000;
    for source in [
        format!(
            "var I: Integer; begin I := {}1{}; end.",
            "(".repeat(n),
            ")".repeat(n)
        ),
        format!("var I: Integer; begin I := {}1; end.", "-".repeat(n)),
        format!("begin {} end.", "begin ".repeat(n)),
        format!("begin {} end.", "if True then ".repeat(n)),
        format!("type T = {}Integer; begin end.", "array of ".repeat(n)),
        format!("type T = {}", "record a: ".repeat(n)),
        format!("var I: Integer; begin I := 1{}; end.", " + 1".repeat(n)),
    ] {
        // An error or not, but no overflow of the stack.
        let _ = common::build(&source);
    }
}

#[test]
fn any_text_gives_a_result() {
    let source = include_str!("fixtures/Script.Test.iss");
    let code = source.split("[Code]").nth(1).unwrap();
    let code: String = code.chars().filter(char::is_ascii).take(6000).collect();
    let mut seed = 1u32;
    for _ in 0..400 {
        let mut text = code.clone().into_bytes();
        for _ in 0..3 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let at = (seed >> 8) as usize % text.len();
            let len = (seed as usize % 20).min(text.len() - at);
            if seed & 0x4000 == 0 {
                text.drain(at..at + len);
            } else {
                let piece = text[at..at + len].to_vec();
                let to = (seed >> 3) as usize % text.len();
                text.splice(to..to, piece);
            }
        }
        let _ = common::build(&String::from_utf8(text).unwrap());
    }
}

#[test]
fn hints_and_warnings() {
    assert_eq!(
        notes("procedure P; var I: Integer; begin end; begin P; end."),
        ["1:18 Hint Variable 'I' never used"]
    );
    assert!(
        notes("function F: Integer; begin end; begin F; end.")
            .iter()
            .any(|n| n.contains("Result"))
    );
    let mut r = Registry::new(false);
    r.add_deprecated_function("procedure Old;", "Use New instead.")
        .unwrap();
    let c = compile(&r, "begin\n  Old;\nend.", &Exports::new()).unwrap();
    let texts: Vec<_> = c.messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Use New instead."]);
    assert_eq!(c.messages[0].pos.row, 2);
}

#[test]
fn externals() {
    let import = |spec: &str| {
        let source = format!("procedure F; external '{spec}'; begin F; end.");
        let program = common::program(&source);
        let found = program.procs.iter().find_map(|p| match &p.kind {
            ProcKind::Import(Import::Dll(d)) => Some(d.clone()),
            _ => None,
        });
        found.unwrap_or_else(|| panic!("{spec}"))
    };
    let base = DllImport {
        dll: "y.dll".into(),
        files: vec![],
        function: "x".into(),
        conv: CallConv::Stdcall,
        delay_load: false,
        altered_search_path: false,
        scope: DllScope::Both,
    };
    assert_eq!(import("x@y.dll"), base);
    for (word, conv) in [
        ("stdcall", CallConv::Stdcall),
        ("cdecl", CallConv::Cdecl),
        ("register", CallConv::Register),
        ("pascal", CallConv::Pascal),
    ] {
        assert_eq!(
            import(&format!("x@y.dll {word}")),
            DllImport {
                conv,
                ..base.clone()
            }
        );
    }
    assert_eq!(
        import("x@y.dll cdecl delayload loadwithalteredsearchpath"),
        DllImport {
            conv: CallConv::Cdecl,
            delay_load: true,
            altered_search_path: true,
            ..base.clone()
        }
    );
    assert_eq!(
        import("x@files:y.dll,z.dll stdcall setuponly"),
        DllImport {
            files: vec!["y.dll".into(), "z.dll".into()],
            scope: DllScope::SetupOnly,
            ..base.clone()
        }
    );
    assert_eq!(
        import("x@y.dll stdcall uninstallonly"),
        DllImport {
            scope: DllScope::UninstallOnly,
            ..base.clone()
        }
    );
    assert_eq!(
        import("x@\"a b.dll\" stdcall"),
        DllImport {
            dll: "a b.dll".into(),
            ..base
        }
    );
    assert_eq!(
        error("procedure F; external 'x@files:y.dll stdcall uninstallonly'; begin end.").2,
        "\"uninstallonly\" cannot be used with \"files:\""
    );
}

#[test]
fn event_functions() {
    let e = Exports::inno_setup();
    let c = build(
        "<event('InitializeWizard')>\nprocedure A; begin end;\n\
         <event('InitializeWizard')>\nprocedure B; begin end;\n\
         procedure InitializeWizard; begin end;\n\
         function NextButtonClick(PageID: Integer): Boolean; begin Result := True; end;",
        &e,
    )
    .unwrap();
    let names: Vec<_> = c
        .program
        .event_procs("InitializeWizard")
        .into_iter()
        .map(|p| c.program.procs[p as usize].name.clone())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(c.program.find_proc("nextbuttonclick").is_some());

    for (source, text) in [
        (
            "procedure InitializeSetup; begin end;",
            "1:11 Invalid prototype for 'InitializeSetup'",
        ),
        (
            "<event('InitializeSetup')> procedure A; begin end;",
            "Invalid function or procedure prototype for attribute value \"InitializeSetup\"",
        ),
        (
            "<event('Foo')> procedure A; begin end;",
            "\"event\" attribute value \"Foo\" invalid",
        ),
        (
            "<event('')> procedure A; begin end;",
            "Empty \"event\" attribute value not allowed",
        ),
        (
            "<event('InitializeWizard')> procedure InitializeWizard; begin end;",
            "\"event\" attribute not allowed for function or procedure",
        ),
    ] {
        let got = build(source, &e)
            .err()
            .unwrap_or_else(|| panic!("no error: {source}"));
        assert!(got.contains(text), "{source}: {got}");
    }
}

#[test]
fn functions_which_the_host_needs() {
    let place = || {
        Some(Place {
            file: "a.iss".into(),
            line: 7,
        })
    };
    let mut e = Exports::inno_setup();
    e.add("MyCheck", "Boolean @String", false, place());
    build(
        "function MyCheck(S: String): Boolean; begin Result := True; end;",
        &e,
    )
    .unwrap();
    assert_eq!(
        build("procedure Other; begin end;", &e).err().unwrap(),
        "a.iss:7 Required function or procedure 'MyCheck' not found"
    );
    assert_eq!(
        build(
            "<event('MyCheck')> function A(S: String): Boolean; begin Result := True; end;",
            &e
        )
        .err()
        .unwrap(),
        "1:7 \"event\" attribute value \"MyCheck\" not allowed"
    );
    // One of several prototypes is enough for a name.
    let mut e = Exports::new();
    e.add("C", "Boolean", false, None);
    e.add("C", "Boolean @String", false, None);
    build("function C: Boolean; begin Result := True; end;", &e).unwrap();
    build(
        "function C(S: String): Boolean; begin Result := True; end;",
        &e,
    )
    .unwrap();
    assert!(
        build(
            "function C(I: Integer): Boolean; begin Result := True; end;",
            &e
        )
        .is_err()
    );

    // A function of the host does as well.
    let mut e = Exports::new();
    e.add("Print", "0 @String", false, place());
    let c = build("procedure A; begin end;", &e).unwrap();
    assert!(c.program.find_proc("Print").is_some());
}

#[test]
fn registering() {
    let mut r = Registry::new(false);
    r.add_type("TKind", "(kOne, kTwo)").unwrap();
    r.add_type("TRec", "record A: Integer; B: TKind; end")
        .unwrap();
    r.add_constant("Answer", "Integer", ConstValue::Int(42))
        .unwrap();
    r.add_function("function Get(const R: TRec; var K: TKind): Boolean;")
        .unwrap();
    assert!(r.contains("tkind") && r.contains("KTWO") && r.contains("answer") && r.contains("Get"));
    assert!(!r.contains("Nothing"));

    for (what, result) in [
        ("type twice", r.add_type("TKind", "Integer")),
        ("unknown type", r.add_type("TOther", "Missing")),
        ("rest after type", r.add_type("TMore", "Integer Integer")),
        (
            "constant twice",
            r.add_constant("Answer", "Integer", ConstValue::Int(1)),
        ),
        (
            "text for a number",
            r.add_constant("C", "Integer", ConstValue::Text("x".into())),
        ),
        ("function twice", r.add_function("function Get: Integer;")),
        (
            "unknown parameter type",
            r.add_function("procedure P(A: Missing);"),
        ),
        ("no declaration", r.add_function("hello")),
        ("unknown variable type", r.add_variable("V", "Missing")),
    ] {
        assert!(result.is_err(), "{what}");
    }
    assert!(r.add_class("TA", Some("TMissing")).is_err());
    let mut c = r.add_class("TA", None).unwrap();
    c.method("procedure P;").unwrap();
    c.property("Size", "Integer", Access::Read).unwrap();
    assert!(c.method("procedure Q(A: Missing);").is_err());
    assert!(c.property("Bad", "Missing", Access::Read).is_err());
    assert!(c.default_property("Size").is_err());
    assert!(c.default_property("Missing").is_err());
}
