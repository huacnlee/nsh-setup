//! A host which prints, for the tests.
#![allow(dead_code, unreachable_pub, missing_docs)]

use pascal_script::{
    bytecode::{Proc, Program},
    compiler::{CompileError, CompileErrorKind, Compiled, Exports, Registry, compile},
    vm::{Error, Host, Value, Variant, Vm},
};

type Result<T> = std::result::Result<T, Error>;

/// The functions which the scripts of the tests can call.
pub fn registry() -> Registry {
    let mut r = Registry::new(false);
    for f in [
        "procedure Print(const S: String);",
        "procedure PrintAnsi(const S: AnsiString);",
        "procedure PrintV(const V: Variant);",
        "procedure Dump(const Args: array of const);",
        "procedure Fail(const S: String);",
        "procedure Swap(var A, B: Integer);",
        "function Join(const S: array of String): String;",
        "function GetExceptionMessage: String;",
        "function Format(const S: String; const Args: array of const): String;",
    ] {
        r.add_function(f).unwrap_or_else(|e| panic!("{e}"));
    }
    r
}

/// Collects what a script prints.
#[derive(Default)]
pub struct Printer {
    pub lines: Vec<String>,
    /// The calls of classes, DLLs and the like.
    pub calls: Vec<String>,
}

pub fn show(v: &Value) -> String {
    match v {
        Value::Variant(v) => show_variant(v),
        Value::Any(a) => format!("{:?}:{}", a.base, show(&a.value)),
        Value::Int(v) => v.to_string(),
        Value::Real(v) => v.to_string(),
        Value::Ansi(_) | Value::Wide(_) => v.as_string().unwrap_or_default(),
        Value::Array(_) | Value::Record(_) | Value::StaticArray(_) => {
            let items: Vec<_> = v.items().unwrap_or_default().iter().map(show).collect();
            format!("[{}]", items.join(" "))
        }
        Value::Object(o) => format!("object{}", o.0),
        v => format!("{v:?}"),
    }
}

pub fn show_variant(v: &Variant) -> String {
    match v {
        Variant::OleStr(s) | Variant::UnicodeString(s) => String::from_utf16_lossy(s),
        Variant::AnsiString(s) => String::from_utf8_lossy(s).into_owned(),
        Variant::Array(a) => {
            let items: Vec<_> = a.items().iter().map(show_variant).collect();
            format!("[{}]", items.join(" "))
        }
        v => format!("{v:?}"),
    }
}

impl Host for Printer {
    fn call_function(
        &mut self,
        vm: &mut Vm,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        match proc.name.as_str() {
            "Print" | "PrintAnsi" | "PrintV" => self.lines.push(show(&args[0])),
            "Dump" => self.lines.push(show(&args[0])),
            "Fail" => return Err(Error::exception(show(&args[0]))),
            "Swap" => args.swap(0, 1),
            "Join" => {
                let items: Vec<_> = args[0].items().unwrap().iter().map(show).collect();
                return Ok(Some(Value::string(&items.join("+"))));
            }
            "GetExceptionMessage" => return Ok(Some(Value::string(&vm.exception_message()))),
            "Format" => {
                let mut s = show(&args[0]);
                for v in args[1].items().unwrap() {
                    let Value::Any(a) = v else {
                        panic!("not an element of array of const")
                    };
                    let at = s.find('%').expect("too many arguments");
                    s.replace_range(at..at + 2, &show(&a.value));
                }
                return Ok(Some(Value::string(&s)));
            }
            name => return Err(Error::cannot_import(name)),
        }
        Ok(None)
    }
}

pub fn build(source: &str) -> std::result::Result<Compiled, CompileError> {
    compile(&registry(), source, &Exports::new())
}

/// Compiles, writes and reads the program, and gives it.
#[track_caller]
pub fn program(source: &str) -> Program {
    let compiled = build(source).unwrap_or_else(|e| panic!("{e}\n{e:?}\n{source}"));
    let bytes = compiled.program.to_bytes();
    let read = Program::from_bytes(&bytes).expect("reads its own bytes");
    assert_eq!(read, compiled.program);
    read
}

/// Runs a script. Gives what it prints, and the error if there is one.
#[track_caller]
pub fn run_result(source: &str) -> (String, Option<Error>) {
    let mut host = Printer::default();
    let mut vm = Vm::new(program(source), &mut host).unwrap();
    let error = vm.run_main(&mut host).err();
    (host.lines.join("|"), error)
}

/// Runs a script which does not fail and gives what it prints.
#[track_caller]
pub fn run(source: &str) -> String {
    let (out, error) = run_result(source);
    if let Some(e) = error {
        panic!("{e} {:?} after {out}\n{source}", e.location);
    }
    out
}

/// Runs statements with some declarations before them.
#[track_caller]
pub fn stmts(decls: &str, body: &str) -> String {
    run(&format!("{decls}\nbegin\n{body}\nend."))
}

/// The error of a script: the line, the column and the text.
#[track_caller]
pub fn error(source: &str) -> (u32, u32, String) {
    match build(source) {
        Ok(_) => panic!("no error in: {source}"),
        Err(CompileError {
            kind: CompileErrorKind::Source(m),
            ..
        }) => (m.pos.row, m.pos.col, m.text),
        Err(e) => panic!("{e}"),
    }
}

/// The hints and warnings of a script without an error.
#[track_caller]
pub fn notes(source: &str) -> Vec<String> {
    let compiled = build(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
    compiled
        .messages
        .iter()
        .map(|m| format!("{}:{} {} {}", m.pos.row, m.pos.col, m.kind, m.text))
        .collect()
}
