//! The `[Code]` sections which come with Inno Setup 7.2.0, unchanged. See
//! `fixtures/LICENSE.TXT`.

#![cfg(all(feature = "compiler", feature = "vm"))]

mod mock;

use mock::Mock;
use pascal_script::{
    bytecode::Program,
    compiler::{CompileErrorKind, Exports, compile},
    inno_decls,
    vm::Vm,
};

/// The lines of the `[Code]` sections. The only directive in them is
/// `#if arch == "x64"`.
fn code(script: &str, is_64bit: bool) -> String {
    let mut inside = false;
    let mut on = true;
    let mut out = String::new();
    for line in script.lines() {
        let name = line
            .trim()
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'));
        match name {
            Some(n)
                if !n.is_empty()
                    && n.trim_start_matches('/').chars().all(char::is_alphanumeric) =>
            {
                inside = n.eq_ignore_ascii_case("code");
            }
            _ if inside => {
                match line.trim() {
                    r#"#if arch == "x64""# => on = is_64bit,
                    "#else" => on = !on,
                    "#endif" => on = true,
                    _ if on => out.push_str(line),
                    _ => {}
                }
                out.push_str("\r\n");
            }
            _ => {}
        }
    }
    out
}

fn fixture(name: &str, is_64bit: bool) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let text = String::from_utf8_lossy(&bytes);
    code(text.trim_start_matches('\u{feff}'), is_64bit)
}

#[test]
fn every_example_compiles() {
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let mut count = 0;
    let mut failed = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        // This one goes on in another file.
        if !name.ends_with(".iss") || name == "Script.Test.iss" {
            continue;
        }
        count += 1;
        for is_64bit in [false, true] {
            let source = fixture(&name, is_64bit);
            assert!(!source.is_empty(), "{name}");
            match compile(
                &inno_decls::registry(is_64bit),
                &source,
                &Exports::inno_setup(),
            ) {
                Ok(c) => {
                    let bytes = c.program.to_bytes();
                    assert_eq!(Program::from_bytes(&bytes).unwrap(), c.program, "{name}");
                }
                Err(e) => {
                    let line = match &e.kind {
                        CompileErrorKind::Source(m) => source
                            .lines()
                            .nth(m.pos.row as usize - 1)
                            .unwrap_or("")
                            .to_string(),
                        _ => String::new(),
                    };
                    failed.push(format!("{name} {is_64bit}: {e:?}\n    {line}"));
                }
            }
        }
    }
    assert!(count >= 20, "{count}");
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The test of Inno Setup for its script language. Its procedures raise an
/// exception if something is not as in the original.
fn run_rops_tests(is_64bit: bool) {
    /// These call functions with the conventions of Delphi and Windows, which
    /// are for the host. `tests/host.rs` tests what of it concerns the machine.
    const NATIVE: &[&str] = &[
        "Test_InnerfuseCallHelperTypeSizes",
        "Test_InnerfuseCallParamTypes",
        "Test_InnerfuseCallParamTypesStdCall",
        "Test_InnerfuseCallPointerSizeManagedByValueRecordArray",
        "Test_InnerfuseCallRecordArrayReturn",
        "Test_InnerfuseCallSafeCall",
        "Test_InnerfuseCallSafeCallException",
        "Test_InnerfuseCallException",
        "Test_CreateCallback",
        "Test_MyAllMethodsHandlerByValue",
        "Test_MyAllMethodsHandlerByValueRecordSetArray",
        "Test_MyAllMethodsHandlerRecordArrayReturn",
        "Test_CastStringToInteger",
        "Test_FindFirstNextClose",
    ];
    let source = fixture("Script.ROPS.Test.iss", is_64bit);
    let compiled = compile(
        &inno_decls::registry(is_64bit),
        &source,
        &Exports::inno_setup(),
    );
    let program = compiled.unwrap_or_else(|e| panic!("{e}")).program;

    // The tests, as `ROPS_RunAllTests` calls them.
    let all = source.split("procedure ROPS_RunAllTests;").nth(1).unwrap();
    let tests: Vec<_> = all
        .lines()
        .filter_map(|l| l.trim().strip_suffix(';'))
        .filter(|l| l.starts_with("Test_"))
        .collect();
    assert!(tests.len() > 80, "{}", tests.len());
    for n in NATIVE {
        assert!(tests.contains(n), "{n}");
    }

    let mut host = Mock::default();
    let mut vm = Vm::new(program, &mut host).unwrap();
    let mut failed = vec![];
    for test in tests.iter().filter(|t| !NATIVE.contains(t)) {
        if let Err(e) = vm.call_by_name(&mut host, test, &mut []) {
            let l = e.location.unwrap_or_default();
            let line = source.lines().nth(l.line as usize - 1).unwrap_or("");
            let name = &vm.program().procs[l.proc as usize].name;
            failed.push(format!(
                "{test}: {} in {name}:{} {line}",
                e.message(),
                l.line
            ));
        }
    }
    assert!(
        failed.is_empty(),
        "{} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn rops_tests_32bit() {
    run_rops_tests(false);
}

#[test]
fn rops_tests_64bit() {
    run_rops_tests(true);
}
