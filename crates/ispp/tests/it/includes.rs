//! `#include`, `#file`, encodings and the built-in preprocessor.

use ispp::{ErrorKind, StdHost, preprocess, preprocess_builtin};

use crate::common::*;

#[test]
fn origins() {
    let t = Temp::new();
    t.file("a.iss", "a1\n#include \"b.iss\"\na3\n")
        .file("b.iss", "b1\n");
    let out = t.run("m1\n#include \"a.iss\"\nm3").unwrap();
    let got: Vec<_> = out
        .lines
        .iter()
        .map(|l| {
            (
                l.text.as_str(),
                out.file_name(l).rsplit('\\').next().unwrap(),
                l.line,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("m1", "", 1),
            ("a1", "a.iss", 1),
            ("b1", "b.iss", 1),
            ("a3", "a.iss", 3),
            ("m3", "", 3)
        ]
    );
    assert_eq!(out.included_files.len(), 2);
}

#[test]
fn search_order() {
    let t = Temp::new();
    t.file("inc/x.iss", "inc")
        .file("sub/x.iss", "sub")
        .file("sub/a.iss", "#include \"x.iss\"\n");
    t.file("only.iss", "root")
        .file("sub/deep/up.iss", "#include \"..\\x.iss\"");
    // The directory of the file being included comes first
    assert_eq!(t.lines("#include \"sub\\a.iss\""), ["sub"]);
    assert_eq!(t.lines("#include \"sub/a.iss\""), ["sub"]);
    assert_eq!(t.lines("#include \".\\SUB\\Deep\\up.iss\""), ["sub"]);
    assert_eq!(t.lines("#include \"compiler:only.iss\""), ["root"]);
    // <> only searches the include path
    let src = format!("#pragma include '{}\\inc'\n#include <x.iss>", t.path());
    assert_eq!(t.lines(&src), ["inc"]);
    assert_eq!(t.lines(&src.replace("<x.iss>", "\"x.iss\"")), ["inc"]);
    let e = t
        .run("#pragma include 'nope'\n#include <only.iss>")
        .unwrap_err();
    assert_eq!(
        (e.message.as_str(), e.line),
        ("File not found: only.iss.", 2)
    );
    // The name may be an expression, and a comment may follow
    assert_eq!(t.lines("#include SourcePath + 'only.iss' ; c"), ["root"]);
}

#[test]
fn failures() {
    let t = Temp::new();
    t.file("loop.iss", "#include \"loop.iss\"")
        .file("nul.iss", "ok\na\0b");
    t.file("bad.iss", "\n#emit Nope")
        .file("cond.iss", "#if 1\nx");
    let e = t.run("#include \"loop.iss\"").unwrap_err();
    assert!(e.message.ends_with("is already being included."), "{e}");
    assert!(e.file.ends_with("loop.iss"));
    let e = t.run("\n#include \"nul.iss\"").unwrap_err();
    assert!(
        e.message.contains("Illegal null character on line 2"),
        "{e}"
    );
    assert_eq!((e.file.as_str(), e.line), ("", 2));
    let e = t.run("#include \"bad.iss\"").unwrap_err();
    assert!(e.file.ends_with("bad.iss"));
    assert_eq!(e.line, 2);
    // All files share the stack of conditionals
    assert_eq!(t.lines("#include \"cond.iss\"\ny\n#endif"), ["x", "y"]);
    let e = t.run("#include \"foo:x.iss\"").unwrap_err();
    assert_eq!(e.message, "Unknown filename prefix \"foo\"");

    let mut host = FakeWindows {
        refuse: Some("bad.iss"),
        ..Default::default()
    };
    let e = preprocess("#include \"bad.iss\"", &t.options(), &mut host).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Aborted);
    let mut host = StdHost::with_handler(|_| false);
    let e = preprocess("#pragma message 'x'", &t.options(), &mut host).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Aborted);
}

#[test]
fn encodings() {
    let t = Temp::new();
    t.file("bom.iss", "\u{FEFF}é1")
        .file("utf8.iss", "é2")
        .file("ansi.iss", b"\xE93");
    t.file("mac.iss", "a\rb\r\nc\n");
    assert_eq!(
        t.lines("#include \"bom.iss\"\n#include \"utf8.iss\"\n#include \"ansi.iss\"\n#include \"mac.iss\""),
        ["é1", "é2", "é3", "a", "b", "c"]
    );
}

#[test]
fn file_directive() {
    let t = Temp::new();
    t.file(
        "in.txt",
        "V={#V}\n#define V 9\n#define protected P\n#if 1\nü\n#sub S\n#endsub",
    );
    let mut host = StdHost::new();
    let src = "#define V 1\nF={#file \"in.txt\"}\n{#V}{#Defined(P)}\n#ifdef S\nbad\n#endif";
    let out = preprocess(src, &t.options(), &mut host).unwrap();
    let text = texts(&out);
    let path = text[0].strip_prefix("F=").unwrap();
    assert_eq!(
        std::fs::read(path.replace('\\', "/")).unwrap(),
        "V=1\r\nü\r\n".as_bytes()
    );
    assert_eq!(text[1..], ["90"]);
    assert!(
        host.messages
            .iter()
            .any(|m| m.text.contains("Processing file: "))
    );
    out.delete_temp_files(&mut host);
    assert!(!exists(path));

    assert!(t.run("#file \"in.txt\"").is_err());
    assert!(
        t.run("{#file \"nope.txt\"}")
            .unwrap_err()
            .message
            .starts_with("File not found: ")
    );
    // An error in the processed file belongs to that file
    t.file("bad.txt", "x\n#emit Nope");
    let e = t.run("{#file \"bad.txt\"}").unwrap_err();
    assert!(e.file.ends_with("bad.txt") && e.line == 2);
    // A file that processes itself
    t.file("rec.txt", "{#file SourcePath + \"rec.txt\"}");
    let e = t.run("{#file \"rec.txt\"}").unwrap_err();
    assert!(e.message.contains("Stack overflow"), "{e}");
}

#[test]
fn builtin_preprocessor() {
    let t = Temp::new();
    t.file("a.iss", "x\n{#raw}\n")
        .file("loop.iss", "#include \"loop.iss\"");
    let src = "#preproc builtin\n#include \"a.iss\"\n; c\n// d";
    assert_eq!(t.lines(src), ["", "x", "{#raw}", "; c", "// d"]);
    assert_eq!(t.lines("#preproc ispp\n{#1}"), ["", "1"]);
    let run = |s: &str| preprocess_builtin(s, &t.options(), &mut StdHost::new());
    assert_eq!(run("\n#define x").unwrap_err().line, 2);
    assert!(run("#Include \"a.iss\"").is_err());
    assert!(run("#include a.iss").is_err());
    assert!(
        run("#include \"loop.iss\"")
            .unwrap_err()
            .message
            .starts_with("Recursive include of")
    );
    assert!(
        run("#include \"nope.iss\"")
            .unwrap_err()
            .message
            .starts_with("Couldn't open include file")
    );

    let mut o = t.options();
    o.file_name = r"C:\x\Default.isl".into();
    let out = preprocess("a\nb", &o, &mut StdHost::new()).unwrap();
    assert_eq!(out.file_name(&out.lines[1]), r"C:\x\Default.isl");
    let e = preprocess("a\n#include \"a.iss\"", &o, &mut StdHost::new()).unwrap_err();
    assert_eq!((e.file.as_str(), e.line), (r"C:\x\Default.isl", 2));
}
