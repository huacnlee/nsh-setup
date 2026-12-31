//! Support functions.

use crate::common::*;

fn check(cases: &[(&str, &str)]) {
    for (e, v) in cases {
        assert_eq!(eval(e), *v, "{e}");
    }
}

#[test]
fn conversions_and_strings() {
    check(&[
        ("Int('12') + Int('0x10') + Int(NULL)", "28"),
        ("Int('x', 7)", "7"),
        ("Str(5) + Str('a') + Str(NULL)", "5a"),
        (
            "Copy('hello', 2, 3) + Copy('hello', 4) + Copy('hello', 0, 2)",
            "elllohe",
        ),
        ("Pos('l', 'hello') * 10 + RPos('l', 'hello')", "34"),
        ("Pos('L', 'hello')", "0"),
        ("Len('a😀')", "3"),
        ("LowerCase('AÉ') + UpperCase('aé')", "aÉAé"),
        ("'[' + Trim('  a b ') + ']'", "[a b]"),
        ("StringChange('a ca c', ' ', 'b')", "abcabc"),
        ("StringChange('abc', '', 'x')", "abc"),
        (
            "AddQuotes('a b') + AddQuotes('ab') + AddQuotes('\"a b\"')",
            "\"a b\"ab\"a b\"",
        ),
        ("SameStr('a', 'A') + SameText('a', 'A') * 2", "2"),
        (
            "Format('%s-%s-setup', 'My Program', '1.0')",
            "My Program-1.0-setup",
        ),
        ("Format('%d files found', 10)", "10 files found"),
        (
            "Format('%5d|%-5d|%.3d|%x|%5.2s|%0:d|%%', 42, 42, 7, 255, 'abc')",
            "   42|42   |007|FF|   ab|42|%",
        ),
    ]);
    assert_eq!(fail("#emit Int('x')"), "Cannot convert \"x\" to integer.");
    assert_eq!(fail("#emit Len(5)"), "String expression expected.");
    assert_eq!(fail("#emit Copy('a', 'b')"), "Integer expression expected.");
    assert_eq!(fail("#emit Copy('a')"), "Insufficient parameters.");
    assert_eq!(fail("#emit Len('a', 'b')"), "Too many actual parameters.");
    assert!(fail("#emit Format('%d', 'x')").starts_with("Format '%d' invalid"));
    assert_eq!(
        fail("#emit Format('%d', NULL)"),
        "Format: argument 1 must be an integer or string."
    );
}

#[test]
fn hashes() {
    let t = Temp::new();
    t.file("f", "Test");
    let e = |x: &str| t.lines(&format!("#emit {x}")).pop().unwrap();
    assert_eq!(e("GetMD5OfFile('f')"), "0cbc6611f5540bd0809a388dc95a615b");
    assert_eq!(
        e("GetSHA1OfFile('f')"),
        "640ab2bae07bedc4c163f679a746f7ab7fb5d1fa"
    );
    assert_eq!(e("GetSHA256OfFile('f') == GetSHA256OfString('Test')"), "1");
    assert_eq!(e("GetMD5OfString('é')"), "3406877694691ddd1dfb0aca54681407");
    assert!(t.run("#emit GetMD5OfFile('nope')").is_err());
}

#[test]
fn files() {
    let t = Temp::new();
    t.file("a.txt", "12345");
    let e = |x: &str| t.lines(&format!("#emit {x}")).pop().unwrap();
    assert_eq!(
        e("FileExists('a.txt') + FileExists('nope') + DirExists('.') + DirExists('a.txt')"),
        "2"
    );
    assert_eq!(e("FileSize('a.txt')"), "5");
    assert_eq!(e("ForceDirectories('x\\y\\z')"), "1");
    assert!(t.0.join("x/y/z").is_dir());
    assert_eq!(e("ForceDirectories('a.txt\\b')"), "0");
    assert_eq!(e("CopyFile('a.txt', 'b.txt')"), "1");
    assert_eq!(t.read("b.txt"), b"12345");
    let time = |n: &str| t.0.join(n).metadata().unwrap().modified().unwrap();
    assert_eq!(time("a.txt"), time("b.txt"));
    assert_eq!(e("CopyFile('nope', 'c.txt')"), "0");
    assert_eq!(
        e("DeleteFileNow('b.txt') * 10 + DeleteFileNow('b.txt')"),
        "10"
    );
    let out = t.run("#expr DeleteFile('a.txt')").unwrap();
    assert!(t.0.join("a.txt").exists());
    out.delete_temp_files(&mut ispp::StdHost::new());
    assert!(!t.0.join("a.txt").exists());
    // On an error, the engine cleans up itself
    t.file("a.txt", "");
    t.run("#expr DeleteFile('a.txt')\n#error x").unwrap_err();
    assert!(!t.0.join("a.txt").exists());
}

#[test]
fn text_files() {
    let t = Temp::new();
    t.file("in.txt", "one\r\n\r\nthree\nlast")
        .file("ansi.txt", b"\xE9\x1Aignored");
    assert_eq!(
        t.lines(
            "#define H\n#define L\n#sub Line\n#define L = FileRead(H)\n[{#L}]\n#endsub\n\
             #for {H = FileOpen('in.txt'); H && !FileEof(H); \"\"} Line\n\
             #expr FileReset(H)\n#emit FileRead(H)\n#expr FileClose(H)\n\
             #emit FileOpen('nope')\n#emit FileRead(FileOpen('ansi.txt'))"
        ),
        ["[one]", "[]", "[three]", "[last]", "one", "0", "é"]
    );
    assert_eq!(fail("#emit FileRead(1)"), "Invalid file handle.");

    let e = |x: &str| t.lines(&format!("#emit {x}")).pop().unwrap();
    assert_eq!(e("SaveStringToFile('o.txt', 'é')"), "1");
    assert_eq!(e("SaveStringToFile('o.txt', 'x' + NewLine)"), "1");
    assert_eq!(t.read("o.txt"), "\u{FEFF}éx\n".as_bytes());
    assert_eq!(e("SaveStringToFile('o.txt', 'é', 0, 0)"), "1");
    assert_eq!(t.read("o.txt"), b"\xE9");
    assert_eq!(e("SaveStringToFile('no\\dir\\o.txt', 'x')"), "0");

    t.run("a\n#expr SaveToFile('pre.iss')\nb").unwrap();
    assert_eq!(t.read("pre.iss"), b"a\r\n");
}

#[test]
fn find_files() {
    let t = Temp::new();
    t.file("b.pas", "")
        .file("A.PAS", "")
        .file("c.txt", "")
        .file("d.pas/x", "");
    let loop_ = |mask: &str, attr: &str| {
        t.lines(&format!(
            "#define H\n#define R\n#sub F\n#emit FindGetFileName(H)\n#endsub\n\
             #for {{H = R = FindFirst('{mask}', {attr}); R; R = FindNext(H)}} F\n\
             #if H\n#call FindClose(H)\n#endif"
        ))
    };
    assert_eq!(loop_("*.pas", "0"), ["A.PAS", "b.pas"]);
    assert_eq!(loop_("*.pas", "faDirectory"), ["A.PAS", "b.pas", "d.pas"]);
    assert_eq!(
        loop_("*", "faDirectory"),
        [".", "..", "A.PAS", "b.pas", "c.txt", "d.pas"]
    );
    assert!(loop_("*.nope", "faAnyFile").is_empty());
    assert_eq!(fail("#emit FindNext(3)"), "Invalid find handle.");
}

#[test]
fn ini_files() {
    let t = Temp::new();
    t.file("a.ini", "[S]\r\nK=v\r\n");
    let e = |x: &str| t.lines(&format!("#emit {x}")).pop().unwrap();
    assert_eq!(
        e("ReadIni('a.ini', 's', 'k') + ReadIni('a.ini', 'S', 'x', 'd')"),
        "vd"
    );
    assert_eq!(e("ReadIni('nope.ini', 'S', 'K')"), "");
    t.run("#expr WriteIni('a.ini', 'S', 'N', 5)\n#expr WriteIni('new.ini', 'A', 'B', 'c')")
        .unwrap();
    assert_eq!(
        e("ReadIni('a.ini', 'S', 'N') + ReadIni('new.ini', 'A', 'B')"),
        "5c"
    );
    assert!(
        t.run("#expr WriteIni('no\\dir\\x.ini', 'A', 'B', 'c')")
            .is_err()
    );
}

#[test]
fn output_queries() {
    let src = "[Files]\na\n; c\n\nb\n[Setup]\nAppName = X y \nUninstallable=yes\n[Files]\nc\n";
    let q = |e: &str| lines(&format!("{src}#emit {e}")).pop().unwrap();
    for (e, v) in [
        ("EntryCount('files')", "3"),
        ("EntryCount('Nope')", "0"),
        ("SetupSetting('appname')", "X y"),
        ("SetupSetting('Nope')", ""),
        ("IsDirSet('Uninstallable')", "1"),
        ("Find(0, 'A')", "1"),
        ("Find(0, 'A', FIND_SENSITIVE)", "-2"),
        ("Find(2, 'c')", "9"),
        ("Find(0, 'App', FIND_BEGINS, 'y', FIND_ENDS)", "-2"),
        (
            "Find(0, 'App', FIND_BEGINS | FIND_TRIM, 'y', FIND_ENDS)",
            "6",
        ),
        ("Find(0, '[', FIND_CONTAINS | FIND_NOT)", "1"),
        ("Find(0, 'zz', 0, 'b', FIND_OR)", "4"),
        ("FindSection('Setup')", "6"),
        ("FindSection('Nope')", "-1"),
    ] {
        assert_eq!(q(e), v, "{e}");
    }
    let out = run("[Setup]\nA=1\n#expr SetSetupSetting('a', '2')\n#expr SetSetupSetting('B', '3')")
        .unwrap();
    assert_eq!(texts(&out), ["[Setup]", "B=3", "a=2"]);
    assert_eq!(
        out.lines.iter().map(|l| l.line).collect::<Vec<_>>(),
        [1, 0, 2]
    );
    assert_eq!(
        lines("x\n#expr SetSetupSetting('B', '3')"),
        ["x", "[Setup]", "B=3"]
    );
}

#[test]
fn versions() {
    check(&[
        ("GetVersionNumbersString('version32.exe')", "1.2.3.40000"),
        ("GetVersionNumbersString('version64.exe')", "6.0.1.7"),
        (
            "GetStringFileInfo('version32.exe', COMPANY_NAME)",
            "Test Company",
        ),
        (
            "GetStringFileInfo('version32.exe', 'FileVersion', 0x04B00409)",
            "1.2 beta",
        ),
        ("GetFileDescriptionString('version32.exe')", "Déjà vu"),
        ("GetFileProductVersionString('version32.exe')", "9"),
        (
            "Is64BitPEImage('version64.exe') * 10 + Is64BitPEImage('version32.exe')",
            "10",
        ),
        (
            "ComparePackedVersion(1, 2) + 10 * ComparePackedVersion(-1, 1)",
            "9",
        ),
        ("SamePackedVersion(5, 5)", "1"),
    ]);
    for e in [
        "GetVersionNumbersString('nope.exe')",
        "GetVersionNumbersString('ISPPExample1.iss')",
        "GetStringFileInfo('version32.exe', 'FileVersion', 0x04070000)",
    ] {
        assert_eq!(
            lines(&format!("#define V {e}\n#emit TypeOf(V)")),
            ["1"],
            "{e}"
        );
    }
    assert_eq!(
        lines(
            "#define A\n#define B\n#define C\n#define D\n#define V\n\
               {#GetVersionComponents('version32.exe', A, B, C, D)}|{#A}|{#B}|{#C}|{#D}\n\
               {#GetPackedVersion('version32.exe', V)}|{#VersionToStr(V)}\n\
               {#GetVersionNumbers('version32.exe', A, B)}|{#A}|{#B}\n\
               #expr UnpackVersionComponents(V, A, B, C, D)\n{#A}{#B}{#C}{#D}"
        ),
        [
            "1.2.3.40000|1|2|3|40000",
            "1.2.3.40000|1.2.3.40000",
            "1.2.3.40000|65538|236608",
            "12340000"
        ]
    );
    let m = messages("#emit GetFileVersion('version32.exe')");
    assert_eq!(
        m,
        [
            "Line 1: Warning: Function \"GetFileVersion\" has been renamed. Use \"GetVersionNumbersString\" instead."
        ]
    );
    assert!(!fail("#emit Is64BitPEImage('nope.exe')").is_empty());
}

#[test]
fn date_and_time() {
    let mut h = FakeWindows::default();
    for (e, v) in [
        (
            "GetDateTimeString('dd/mm/yyyy hh:nn:ss', '-', ':')",
            "09-03-2026 14:05:07",
        ),
        (
            "GetDateTimeString('ddd d mmm yy h:mm am/pm')",
            "Mon 9 Mar 26 2:05 pm",
        ),
        ("GetDateTimeString('\"day\" d', '', '')", "day 9"),
        ("DateTimeToDate(Now) > 700000", "1"),
        ("DateTimeToTime(Now)", "50707008"),
        ("FileGetDateTime('nope')", "-1"),
    ] {
        assert_eq!(h.eval(e).unwrap(), v, "{e}");
    }
    assert_eq!(
        eval("Len(GetFileDateTimeString('version32.exe', 'yyyy-mm-dd'))"),
        "10"
    );
    assert_eq!(
        fail("#emit GetFileDateTimeString('nope', 'd')"),
        "Invalid file name."
    );
    assert_eq!(fail("#emit DateTimeToDate(5)"), "Invalid datetime value.");
}
