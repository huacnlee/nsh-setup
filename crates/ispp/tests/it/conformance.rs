//! Inno Setup's own ISPP test script, its example script and `ISPPBuiltins.iss`.

use ispp::{Builtins, Options, StdHost, preprocess};

use crate::common::*;

/// `Projects/Bin/Script.ISPP.Test.iss`: each check that fails raises an error.
#[test]
fn official_test_script() {
    let t = Temp::new();
    let f = |n: &str| std::fs::read(format!("{}/{n}", fixtures())).unwrap();
    t.file("Script.ISPP.Test.iss", f("Script.ISPP.Test.iss"))
        .file(
            "Script.ISPP.Include.Test.iss",
            f("Script.ISPP.Include.Test.iss"),
        )
        .file("ISCC.exe", "MZ");
    let mut host = FakeWindows::default();
    let main = "[Setup]\nAppName=Script.Test\nUninstallable=yes\n[Code]\n#include \"Script.ISPP.Test.iss\"\n; end";
    let mut options = t.options();
    options.define("ISCC_INVOKED", None);
    options.define("ISTESTTOOLPROJ", None);
    let out = preprocess(main, &options, &mut host).unwrap_or_else(|e| panic!("{e}"));
    let last = out.lines.last().unwrap();
    assert_eq!(
        (last.text.as_str(), out.file_name(last), last.line),
        ("; end", "", 6)
    );
    let part = out
        .lines
        .iter()
        .find(|l| l.text.contains("SPAN_EOF"))
        .unwrap();
    assert!(
        out.file_name(part)
            .ends_with(r"\Script.ISPP.Include.Test.iss")
    );
}

#[test]
fn example_script() {
    let t = Temp::new();
    let f = |n: &str| std::fs::read(format!("{}/{n}", fixtures())).unwrap();
    t.file("MyProg.exe", f("version32.exe"))
        .file("ISPPExample1License.txt", f("ISPPExample1License.txt"));
    let source = String::from_utf8(f("ISPPExample1.iss")).unwrap();

    let mut host = StdHost::new();
    let out = preprocess(&source, &t.options(), &mut host).unwrap();
    let text = texts(&out);
    for l in [
        "AppName=My Program",
        "AppVersion=1.2.3.40000",
        "OutputBaseFilename=My Program-1.2.3.40000-setup",
        r#"Name: "{group}\My Program"; Filename: "{app}\MyProg.exe""#,
        r#"Source: "Readme.txt"; DestDir: "{app}"; Flags: isreadme"#,
    ] {
        assert!(text.iter().any(|t| t == l), "{l}\n{text:#?}");
    }
    assert!(
        !text
            .iter()
            .any(|l| l.contains("MyProg.chm") || l.contains('#'))
    );
    let license = text
        .iter()
        .find_map(|l| l.strip_prefix("LicenseFile="))
        .unwrap();
    assert_eq!(out.temp_files, [license]);
    assert!(exists(license));
    out.delete_temp_files(&mut host);
    assert!(!exists(license));

    let mut options = t.options();
    options.define_arg("AppEnterprise");
    let out = preprocess(&source, &options, &mut host).unwrap();
    out.delete_temp_files(&mut host);
    assert!(
        out.text()
            .contains("AppName=My Program Enterprise Edition\r\n")
    );
    assert!(out.text().contains("MyProg.chm"));
}

#[test]
fn builtins_sources() {
    // The embedded version gives no output
    assert_eq!(lines("x"), ["x"]);
    let t = Temp::new();
    t.file("ISPPBuiltins.iss", "#define FromFile 5\n")
        .file("other.iss", "#define FromFile 6\n");
    let run = |b: Builtins, source: &str| {
        let mut o = t.options();
        o.builtins = b;
        let mut host = StdHost::new();
        let r = preprocess(source, &o, &mut host).map(|o| texts(&o).pop().unwrap());
        (r, host.messages)
    };
    assert_eq!(run(Builtins::Auto, "#emit FromFile").0.unwrap(), "5");
    assert_eq!(
        run(Builtins::Embedded, "#emit MaxInt").0.unwrap(),
        "9223372036854775807"
    );
    let other = format!("{}/other.iss", t.path());
    assert_eq!(run(Builtins::File(other), "#emit FromFile").0.unwrap(), "6");
    assert!(run(Builtins::None, "#emit True").0.is_err());
    let (r, messages) = run(Builtins::File("missing.iss".into()), "x");
    assert_eq!(r.unwrap(), "x");
    assert_eq!(messages[0].text, "Warning: File not found: missing.iss");
    assert!(messages[0].warning);
}

#[test]
fn builtin_macros() {
    for (e, v) in [
        ("ExtractFilePath('C:\\a\\b.txt')", "C:\\a\\"),
        ("ExtractFileDir('C:\\a\\b.txt')", "C:\\a"),
        ("ExtractFileDir('C:\\b.txt')", "C:\\"),
        ("ExtractFileName('C:\\a\\b.txt')", "b.txt"),
        ("ExtractFileName('b.txt')", "b.txt"),
        ("ExtractFileExt('b.txt')", "txt"),
        ("ChangeFileExt('b.txt', 'md')", "b.md"),
        ("ChangeFileExt('b', 'md')", "b.md"),
        ("RemoveFileExt('b.txt')", "b"),
        ("AddBackslash('a') + AddBackslash('b\\')", "a\\b\\"),
        ("RemoveBackslashUnlessRoot('C:\\')", "C:\\"),
        ("RemoveBackslashUnlessRoot('C:\\a\\')", "C:\\a"),
        (
            "YesNo('Yes') + YesNo('true') + YesNo('1') + YesNo('no')",
            "3",
        ),
        ("Power(3) + Power(2, 10)", "1033"),
        ("Min(3, 2) + 10 * Min(5, 4, 3)", "32"),
        ("Max(3, 2) + 10 * Max(5, 4, 9)", "93"),
        ("EncodeVer(5, 4, 2)", "84148736"),
        ("DecodeVer(EncodeVer(5, 4, 2))", "5.4.2"),
        ("DecodeVer(EncodeVer(5, 4, 2, 1), 4)", "5.4.2.1"),
        ("DecodeVer(EncodeVer(5, 4, 2, 0), 4)", "5.4.2"),
        ("VersionToStr(StrToVersion('1.2.3.40000'))", "1.2.3.40000"),
        (
            "VersionToStr(PackVersionNumbers(0x10002, 0x30004))",
            "1.2.3.4",
        ),
        ("TypeOf2('x') + 10 * TypeOf2(1)", "23"),
        ("Tab + '.'", "\t."),
        ("SW_SHOWNORMAL + TYPE_ARRAY + faDirectory", "23"),
        ("HKLM64", "2181038082"),
    ] {
        assert_eq!(eval(e), v, "{e}");
    }
    assert_eq!(
        lines(
            "#define S 'hello'\n#expr Delete(S, 2, 3)\n#emit S\n#expr Insert(S, 2, 'ELL')\n#emit S"
        ),
        ["ho", "hELLo"]
    );
    assert_eq!(
        lines("#define V '1.2'\n{#DeleteToFirstPeriod(V)}|{#V}"),
        ["1|2"]
    );
}

#[test]
fn emit_languages_section() {
    let t = Temp::new();
    t.file("Languages/German.isl", "")
        .file("Languages/BrazilianPortuguese.isl", "")
        .file("Languages/readme.txt", "");
    assert_eq!(
        t.lines("#call EmitLanguagesSection"),
        [
            "[Languages]",
            "Name: english; MessagesFile: compiler:Default.isl",
            r"Name: brazilianportuguese; MessagesFile: compiler:Languages\BrazilianPortuguese.isl",
            r"Name: german; MessagesFile: compiler:Languages\German.isl",
        ]
    );
}

#[test]
fn default_options_match_iscc() {
    let o = Options::new("a", "b");
    assert!(o.parser_options.has('b') && o.parser_options.has('P') && !o.parser_options.has('u'));
    assert!(o.options.has('c') && o.options.has('e') && !o.options.has('v'));
    assert_eq!(eval("Ver == PREPROCVER && Ver == 0x07020001"), "1");
}
