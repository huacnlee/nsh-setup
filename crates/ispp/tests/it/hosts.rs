//! Features that depend on the system: processes, the registry, and what happens outside Windows.

use ispp::{ErrorKind, Event, StdHost, preprocess};

use crate::common::*;

#[test]
fn registry() {
    let mut h = FakeWindows::default();
    for (e, v) in [
        ("ReadReg(HKLM, 'Software\\X')", "Default"),
        ("ReadReg(HKLM64, 'Software\\X')", "Bits64"),
        ("ReadReg(HKLM32, 'Software\\X', '')", "Bits32"),
        ("ReadReg(HKCU, 'Software\\X', 'N')", "-1"),
        ("ReadReg(HKCU, 'Nope', 'N', 'def')", "def"),
        ("Int(ReadReg(HKCU, 'Nope'))", "0"),
        ("SysPath", r"C:\Windows\System32"),
        ("IsWin64", "1"),
    ] {
        assert_eq!(h.eval(e).unwrap(), v, "{e}");
    }
    for key in ["5", "0x84000002", "0x180000002"] {
        let e = h.eval(&format!("ReadReg({key}, 'x')")).unwrap_err();
        assert_eq!(e.message, "Invalid root key value.");
    }
}

#[test]
fn exec() {
    let mut h = FakeWindows {
        exec: Some(Ok((vec!["", "one", "two"], 3))),
        ..Default::default()
    };
    assert_eq!(h.eval("Exec('a.exe', '-x', 'sub')").unwrap(), "3");
    assert_eq!(
        h.eval("Exec('a.exe', NULL, NULL, 0, SW_HIDE)").unwrap(),
        "1"
    );
    assert_eq!(h.eval("ExecAndGetFirstLine('a.exe')").unwrap(), "one");
    let r = &h.requests;
    assert_eq!(
        (r[0].filename.as_str(), r[0].params.as_str()),
        ("a.exe", "-x")
    );
    assert!(r[0].working_dir.ends_with(r"\fixtures\sub") && r[0].wait && r[0].show_cmd == 1);
    assert!(!r[1].wait && r[1].show_cmd == 0);
    assert_eq!(h.idles, 3);
    assert!(
        h.std
            .messages
            .iter()
            .any(|m| m.text == "Line 1: Exec output: two")
    );

    h.exec = Some(Err(2));
    assert_eq!(h.eval("Exec('a.exe')").unwrap(), "2");
    assert_eq!(h.eval("Exec('a.exe', '', '', 0)").unwrap(), "0");
    assert_eq!(h.eval("Int(ExecAndGetFirstLine('a.exe'))").unwrap(), "0");
    assert_eq!(
        h.std.messages.last().unwrap().text,
        "Line 1: Warning: CreateProcess failed (2)."
    );
}

#[cfg(unix)]
#[test]
fn unavailable_features_are_errors() {
    for (e, part) in [
        ("SysPath", "only available on Windows"),
        ("ReadReg(HKLM, 'Software')", "Windows"),
        ("Exec('version32.exe')", ""),
        ("Exec('no-such-program-xyz')", ""),
    ] {
        let m = fail(&format!("#emit {e}"));
        assert!(m.contains(part), "{e}: {m}");
    }
    assert_eq!(eval("IsWin64"), "0");
    assert_eq!(eval("Defined(SysPath)"), "0");
}

#[cfg(unix)]
#[test]
fn real_processes() {
    let t = Temp::new();
    assert_eq!(t.lines("#emit Exec('/bin/sh', '-c \"exit 7\"')"), ["7"]);
    assert_eq!(
        t.lines("#emit ExecAndGetFirstLine('/bin/sh', '-c \"echo; echo hi; echo err >&2\"')"),
        ["hi"]
    );
    t.file("d/x", "");
    let out = t.lines("#emit ExecAndGetFirstLine('/bin/sh', '-c pwd', 'd')");
    assert!(out[0].ends_with("/d"), "{out:?}");
}

#[cfg(unix)]
#[test]
fn backslash_paths_and_case() {
    let t = Temp::new();
    t.file("Dir/File.Txt", "x").file("Dir/Inc.iss", "ok");
    assert_eq!(
        t.lines("#emit FileExists('dir\\file.txt')\n#include \"DIR\\inc.ISS\""),
        ["1", "ok"]
    );
    assert_eq!(t.lines("#emit FileExists('C:\\file.txt')"), ["0"]);
}

#[test]
fn borrowing_handler() {
    let t = Temp::new();
    t.file("a.iss", "x");
    let src = "#include \"a.iss\"\n#pragma warning 'w'";
    let mut log = Vec::new();
    let mut host = StdHost::with_handler(|e| {
        log.push(match e {
            Event::Message(m) => m.text.clone(),
            Event::ReadingFile(f) => format!("reading {}", f.rsplit('\\').next().unwrap()),
            _ => "other".into(),
        });
        true
    });
    preprocess(src, &t.options(), &mut host).unwrap();
    drop(host);
    assert!(log[0].starts_with("Line 1: Including file: "));
    assert_eq!(log[1..], ["reading a.iss", "Line 2: Warning: w"]);

    let mut host = StdHost::with_handler(|e| !matches!(e, Event::ReadingFile(_)));
    let e = preprocess(src, &t.options(), &mut host).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Aborted);
}

#[cfg(unix)]
#[test]
fn idle_does_not_abort() {
    let t = Temp::new();
    let mut idles = 0;
    let mut host = StdHost::with_handler(|e| {
        let idle = matches!(e, Event::Idle);
        idles += u32::from(idle);
        !idle
    });
    let src = "#emit Exec('/bin/sh', '-c \"sleep 0.3; exit 4\"')";
    let out = preprocess(src, &t.options(), &mut host).unwrap();
    drop(host);
    assert_eq!(texts(&out), ["4"]);
    assert!(idles > 0);
}
