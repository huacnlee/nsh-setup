//! Directives, inline directives, line spanning and comments.

use ispp::{ErrorKind, OptionSet, StdHost, preprocess};

use crate::common::*;

#[test]
fn conditionals() {
    let src = "#if A == 1\none\n#elif A == 2\ntwo\n#else\nother\n#endif";
    for (a, r) in [(1, "one"), (2, "two"), (3, "other")] {
        assert_eq!(lines(&format!("#define A {a}\n{src}")), [r]);
    }
    // A false branch is not evaluated, but nesting is still tracked
    assert_eq!(
        lines("#if 0\n#if Undefined\n#elif Bad(\n#else\n#endif\n#bad\nx\n#endif\ny"),
        ["y"]
    );
    // After a true branch, elif is not evaluated
    assert_eq!(lines("#if 1\nx\n#elif Undefined\ny\n#endif"), ["x"]);
    assert_eq!(
        lines("#ifdef Nope\na\n#else\nb\n#endif\n#ifndef Nope\nc\n#endif"),
        ["b", "c"]
    );
    assert_eq!(
        lines("#ifexist \"version32.exe\"\na\n#endif\n#ifnexist \"nope.exe\"\nb\n#endif"),
        ["a", "b"]
    );
    assert_eq!(messages("#define V\n#if V\n#endif").len(), 1);
    assert_eq!(messages("#ifdef Copy\n#endif").len(), 1);
    assert_eq!(messages("#ifdef Defined\n#error no\n#endif").len(), 1);
}

#[test]
fn conditional_errors() {
    for (src, msg) in [
        ("#else", "'else' without 'if'."),
        ("#endif", "'endif' without 'if'."),
        (
            "#if 1\n#else\n#else\n#endif",
            "'else' was already specified.",
        ),
        ("#if 1\n#else\n#elif 1\n#endif", "'elif' after 'else'."),
        ("#if 1", "'endif' expected."),
        ("{#if 1}x", "'endif' expected."),
        ("#endsub", "'endsub' without 'sub'."),
    ] {
        let m = fail(src);
        assert!(
            m.eq_ignore_ascii_case(msg) || m.replace('"', "'") == msg,
            "{src}: {m}"
        );
    }
}

#[test]
fn short_forms_and_aliases() {
    assert_eq!(
        lines(
            "#: A 5\n#? A == 5\n#= A\n#^\n#= 0\n#.\n#! A = 6\n#echo A\n#call A = 7\n#emit A\n# EMIT 8\n  #\temit 9"
        ),
        ["5", "6", "7", "8", "9"]
    );
    assert_eq!(fail("#emitx 1"), "Unknown preprocessor directive.");
    assert_eq!(fail("#"), "Unknown preprocessor directive.");
}

#[test]
fn inline_directives() {
    assert_eq!(
        lines(
            "#define A 'x'\n{#A}-{#emit A}-{#=A}-{#if A == 'x'}yes{#else}no{#endif}-{#define B 2}{#B}"
        ),
        ["x-x-x-yes-2"]
    );
    assert_eq!(lines("a{#if 0}b{#Undefined}{#endif}c"), ["ac"]);
    assert_eq!(fail("{#5 /* } */"), "Unterminated comment.");
    assert_eq!(fail("a {#5"), "Unterminated preprocessor directive.");
    for d in [
        "include 'x'",
        "insert 1",
        "append",
        "dim A[1]",
        "sub X",
        "endsub",
        "redim A[1]",
    ] {
        let name = d.split(' ').next().unwrap();
        assert_eq!(
            fail(&format!("{{#{d}}}")),
            format!("Directive '{name}' cannot be inline.")
        );
    }
    // Comment lines are not processed
    assert_eq!(lines("; {#Undefined}"), ["; {#Undefined}"]);
    // Line breaks in a result split it into lines with the same number
    let out = run("{#'a' + NewLine + NewLine + 'b'}").unwrap();
    assert_eq!(texts(&out), ["a", "b"]);
    assert!(out.lines.iter().all(|l| l.line == 1));
}

#[test]
fn comments_and_empty_lines() {
    assert_eq!(
        lines("// c\n  // d\n; kept\n\n  \nx // y"),
        ["; kept", "", "  ", "x // y"]
    );
    assert_eq!(lines("#pragma option -e-\n\n  \nx"), ["x"]);
    assert_eq!(
        lines("#define A 1\n#define B 2\n#emit A /* c */ + B /* d */ ; e"),
        ["3"]
    );
    assert_eq!(lines("#emit 1 ; c \\\n  still\nx"), ["1", "x"]);
}

#[test]
fn line_spanning() {
    let out = run("#define A \\\n  5\nx \\\n  y \\\n  z\nw\\\nv").unwrap();
    let got: Vec<_> = out
        .lines
        .iter()
        .map(|l| (l.text.as_str(), l.line))
        .collect();
    assert_eq!(got, [("x y z", 3), ("w\\", 6), ("v", 7)]);
    assert_eq!(
        lines("#pragma spansymbol \"_\"\na _\nb\nc \\\nd"),
        ["a b", "c \\", "d"]
    );
    // Spanning that is unfinished at the end of the file
    assert_eq!(lines("a \\"), ["a "]);
}

#[test]
fn define_and_undef() {
    assert_eq!(
        lines("#define A = 5\n#define B 6\n#define C\n{#A}{#B}{#C}."),
        ["56."]
    );
    assert_eq!(
        lines("#define A 1\n#undef A\n#ifdef A\nx\n#endif"),
        Vec::<String>::new()
    );
    assert_eq!(lines("#define Sq(X) X * X\n#emit Sq(3)"), ["9"]);
    // With a space between the name and the parenthesis, it is a variable
    assert_eq!(lines("#define V (1 + 2)\n#emit V"), ["3"]);
    assert_eq!(lines("#dim A[2]\n#define A[1] 7\n#emit A[1]"), ["7"]);
    assert_eq!(fail("#define F()"), "Macro expression expected.");
    assert_eq!(fail("#define F(bad X) X"), "Invalid type identifier: BAD.");
    assert_eq!(
        fail("#define F(*X = 1) X"),
        "By-reference parameter cannot have a default value."
    );
    let e = run("x\n#define Local 5").unwrap_err();
    assert_eq!(
        (e.message.as_str(), e.line),
        ("Identifier expected but 'LOCAL' found.", 2)
    );
    let many: Vec<String> = (0..252).map(|i| format!("P{i}")).collect();
    assert_eq!(
        fail(&format!("#define F({}) 1", many.join(","))),
        "Too many formal parameters."
    );
    assert_eq!(
        lines(&format!("#define F({}) 1", many[..251].join(","))),
        Vec::<String>::new()
    );
}

#[test]
fn visibility() {
    let t = Temp::new();
    t.file("inc.iss", "#emit V\n#define private V 20\n#emit V\n");
    // The documented example: the three visibilities do not affect each other
    assert_eq!(
        t.lines(
            "#define public V 12\n#define protected V 13\n#define private V 14\n#emit V\n\
             #include \"inc.iss\"\n#emit V\n#undef private V\n#emit V\n#undef protected V\n#emit V"
        ),
        ["14", "13", "20", "14", "13", "12"]
    );
    t.file(
        "def.iss",
        "#define private\n#define X 1\n#define public Y 2\n",
    );
    assert_eq!(
        t.lines("#include \"def.iss\"\n{#Defined(X)}{#Defined(Y)}"),
        ["01"]
    );
}

#[test]
fn arrays() {
    assert_eq!(
        lines(
            "#dim A[3] {10, 'b'}\n{#A[0]}{#A[1]}{#A[2]}{#DimOf(A)}\n#redim A[5]\n{#A[0]}{#DimOf(A)}"
        ),
        ["10b3", "105"]
    );
    assert_eq!(fail("#dim A[1] {1, 2}"), "Index 1 is out of array A size.");
    assert_eq!(
        fail("#dim A[2]\n#emit A[2]"),
        "Index 2 is out of array A size."
    );
    assert_eq!(
        fail("#dim A[2]\n#emit A"),
        "Index not specified for array A."
    );
    assert_eq!(
        fail("#dim A[2]\n#redim A[3] {1}"),
        "Initializers not allowed on #redim of existing array."
    );
    assert_eq!(lines("#redim B[2] {1, 2}\n#emit B[1]"), ["2"]);
}

#[test]
fn sub_and_for() {
    let src = "#define FileName\n#sub AddFile\n  #if Copy(FileName, 1, 1) == \"A\"\n\
               Source: {#FileName}; DestDir: {app}\\A\n  #else\nSource: {#FileName}; DestDir: {app}\n\
               #endif\n#endsub\n#expr FileName = 'Ax', AddFile\n#expr FileName = 'Bx', AddFile";
    assert_eq!(
        lines(src),
        [
            r"Source: Ax; DestDir: {app}\A",
            "Source: Bx; DestDir: {app}"
        ]
    );
    // Output lines come from their place in the procedure
    let out = run("#sub S\n  #emit __LINE__\n#endsub\n\n#call S").unwrap();
    assert_eq!((out.lines[1].text.as_str(), out.lines[1].line), ("2", 2));
    assert_eq!(
        lines("#define I\n#sub Row\n#emit I\n#endsub\n#for {I = 0; I < 3; I++} Row"),
        ["0", "1", "2"]
    );
    assert_eq!(
        lines(
            "#sub P\n{#A}{#B}{#Local[0]}{#Local[1]}\n#endsub\n#call P(A = 1, B = 2)\n{#Defined(A)}"
        ),
        ["1212", "0"]
    );
    assert_eq!(
        fail("#sub A\n#sub B\n#endsub"),
        "Nested procedure declaration not allowed."
    );
    assert_eq!(
        fail("#sub A\n#bad\n#endsub"),
        "Unknown preprocessor directive."
    );
    // Errors in a procedure only appear when it is called
    assert_eq!(lines("#sub A\n#emit Nope\n#endsub\nx"), ["x"]);
    let e = run("#sub A\n\n#emit Nope\n#endsub\nx\n#call A").unwrap_err();
    assert_eq!(
        (e.message.as_str(), e.line),
        ("Undeclared identifier: Nope.", 3)
    );
}

#[test]
fn insert_and_append() {
    assert_eq!(
        lines("[Files]\na\n[Icons]\nb\n#insert FindSectionEnd('Files')\nc\nd\n#append\ne"),
        ["[Files]", "a", "c", "d", "[Icons]", "b", "e"]
    );
    assert_eq!(
        lines("[Files]\na\n#insert FindSection\nc"),
        ["[Files]", "c", "a"]
    );
    assert_eq!(
        lines("[Code]\nprogram X;\nx\n#insert FindCode\ny"),
        ["[Code]", "program X;", "y", "x"]
    );
    assert_eq!(
        fail("a\n#insert 5"),
        "Line number 5 is out of current translation."
    );
}

#[test]
fn error_directive() {
    let e = run("x\n#error  Bad thing").unwrap_err();
    assert_eq!((e.message.as_str(), e.line, e.column), ("Bad thing.", 2, 0));
    assert_eq!(e.kind, ErrorKind::Preprocess);
    assert_eq!(e.to_string(), "Line 2: Bad thing.");
    assert_eq!(fail("#error"), "Error.");
    assert_eq!(fail("#pragma error 'a' + 'b'"), "ab.");
    assert_eq!(fail("#expr Error('x')"), "x.");
}

#[test]
fn pragma() {
    assert_eq!(
        lines("#pragma inlinestart '$('\n#pragma inlineend ')'\n$(5)x{#6}"),
        ["5x{#6}"]
    );
    assert_eq!(
        lines(
            "#pragma include 'a;b'\n#emit __INCLUDE__\n#pragma include __INCLUDE__ + ';c'\n#emit __INCLUDE__"
        ),
        ["a;b", "a;b;c"]
    );
    assert_eq!(
        lines("#pragma parseroption -p-\n#emit \"a\\tb\\x41\"\n"),
        ["a\tbA"]
    );
    assert_eq!(lines("#pragma parseroption -u+\n#emit Nope + 'x'"), ["x"]);
    assert_eq!(
        lines("#pragma parseroption -b- -m+\n{#Defined(__POPT_B__)}{#Defined(__POPT_M__)}"),
        ["01"]
    );
    let failed = "Failed to parse \"pragma\" directive";
    for p in [
        "#pragma once",
        "#pragma option x",
        "#pragma message Nope",
        "#pragma inlinestart ''",
    ] {
        let m = messages(p);
        assert_eq!(m.len(), 1, "{p}");
        assert!(m[0].replace('\'', "\"").contains(failed), "{m:?}");
    }
    assert_eq!(messages("x\n#pragma message 'a' + 'b'"), ["Line 2: ab"]);
    assert_eq!(messages("#pragma warning 'a'"), ["Line 1: Warning: a"]);
    let out = run("#pragma option -c-\nx").unwrap();
    assert!(!out.pass_to_compiler);
    assert_eq!(out.options, OptionSet::parse("e").unwrap());
}

#[test]
fn verbose_messages() {
    let m = messages(
        "#pragma verboselevel 9\n#define A 1\n#emit A\n#if 1\n#endif\n#insert 0\n#append\n\
         #dim B[2]\n#undef A\n#expr Len('')",
    );
    let has = |s: &str| assert!(m.iter().any(|m| m.contains(s)), "{s}: {m:#?}");
    has("Line 1: Changed level of verbosity: 9");
    has("Emitted line: 1");
    has("Len");
    assert!(m.len() >= 9, "{m:#?}");
    assert!(messages("#pragma verboselevel 9\n#pragma option -v-\n#define A 1").len() == 1);
}

#[test]
fn environment() {
    let mut h = FakeWindows::default();
    let t = Temp::new();
    let src = "#env ISPP_FAKE\n#% ISPP_FAKE\n{#env ISPP_FAKE}{#GetEnv('ISPP_FAKE')}{#ReadEnv('x')}";
    let out = preprocess(src, &t.options(), &mut h).unwrap();
    assert_eq!(
        texts(&out),
        ["fake value", "fake value", "fake valuefake value"]
    );
}

#[test]
fn origins_and_error_columns() {
    let e = run("\n  #emit 1 + * 2").unwrap_err();
    assert_eq!((e.line, e.column), (2, 14));
    let e = run("abc {#1 + * 2}").unwrap_err();
    assert_eq!((e.line, e.column), (1, 12));
    // An error in a macro names the place of its definition, but belongs to the line of the call
    let e = run("#define F(X) X + Nope\n\n#emit F(1)").unwrap_err();
    let msg = "Error in main script at 1:22 in macro F:\r\n\r\nUndeclared identifier: Nope.";
    assert_eq!((e.message.as_str(), e.line, e.column), (msg, 3, 0));
}

#[test]
fn options_struct() {
    let t = Temp::new();
    t.file("pre.iss", "#define Pre 3\n");
    let mut o = t.options();
    o.define_arg("A=1=2");
    o.define_arg(" B ");
    o.define_arg("C=");
    o.include_files.push("pre.iss".into());
    o.parser_options.set('u', true);
    let src = "{#A}{#TypeOf(A)}{#TypeOf(B)}{#TypeOf(C)}{#Pre}{#Nope}";
    let out = preprocess(src, &o, &mut StdHost::new()).unwrap();
    assert_eq!(texts(&out), ["1=23113"]);
    assert_eq!(out.included_files.len(), 1);
    o.inline_end.clear();
    assert_eq!(
        preprocess("", &o, &mut StdHost::new()).unwrap_err().kind,
        ErrorKind::InvalidOptions
    );
}

#[test]
fn compiler_options_by_name() {
    let t = Temp::new();
    t.file("pre.iss", "#define Pre 3\n")
        .file("inc/x.iss", "found");
    let mut o = t.options();
    for (name, value) in [
        ("ISPP:ParserOptions", "bpu"),
        ("ISPP:Options", "c"),
        ("ISPP:VerboseLevel", " 9"),
        ("ISPP:InlineStart", "<<"),
        ("ISPP:InlineEnd", ">>"),
        (
            "ISPP:Definitions",
            "ISCC_INVOKED\u{1}\u{1} B \u{1}A=1=2\u{1}C=\u{1}",
        ),
        ("ISPP:IncludePath", &format!("nope;{}/inc", t.path())),
        ("ISPP:IncludeFiles", "pre.iss\u{1}"),
    ] {
        assert!(o.set(name, value), "{name}");
    }
    assert_eq!(o.verbose_level, 9);
    let src = "<<A>><<Defined(ISCC_INVOKED)>><<TypeOf(B)>><<TypeOf(C)>><<Pre>><<Nope>>\n\n\
               #include <x.iss>";
    let out = preprocess(src, &o, &mut StdHost::new()).unwrap();
    assert_eq!(texts(&out), ["1=21113", "found"]);

    for (name, value) in [
        ("ISPP:Options", "cE"),
        ("ISPP:ParserOptions", "b1"),
        ("ISPP:Definitions", "A\u{1}B"),
        ("ispp:Options", "c"),
        ("ISPP:Nope", ""),
    ] {
        assert!(!o.set(name, value), "{name}");
    }
    assert!(o.set("ISPP:Definitions", "") && o.definitions.is_empty());
    // A list of files without its end is only an error after the built-in definitions.
    assert!(o.set("ISPP:IncludeFiles", "a.iss"));
    let error = preprocess("", &o, &mut StdHost::new()).unwrap_err();
    assert_eq!(error.message, "Preprocess function failed with code 1");
    assert!(o.set("ISPP:VerboseLevel", "x") && o.verbose_level == 0);
}
