//! What goes between a script and its host.

#![cfg(all(feature = "compiler", feature = "vm"))]

use std::{collections::HashMap, rc::Rc};

use pascal_script::{
    bytecode::{DllImport, Import, Proc, Program},
    compiler::{Access, Exports, Registry, compile},
    vm::{
        CodePage, Error, ErrorCode, Host, InterfaceRef, ObjectRef, ProcRef, StartError, Value,
        Variant, Vm,
    },
};

type Result<T> = std::result::Result<T, Error>;

fn registry() -> Registry {
    let mut r = Registry::new(false);
    let mut c = r.add_class("TBase", None).unwrap();
    c.method("constructor Create(const Name: String);").unwrap();
    c.method("procedure Free;").unwrap();
    c.method("function Add(var N: Integer; const By: Integer): Boolean;")
        .unwrap();
    c.property("Name", "String", Access::Read).unwrap();
    c.property("Size", "Integer", Access::ReadWrite).unwrap();
    c.property("Secret", "Integer", Access::Write).unwrap();
    c.property("Items", "String Integer", Access::ReadWrite)
        .unwrap();
    c.default_property("Items").unwrap();
    r.add_type("TNotify", "procedure(Sender: TBase; var Go: Boolean)")
        .unwrap();
    let mut c = r.add_class("TChild", Some("TBase")).unwrap();
    c.property("OnEvent", "TNotify", Access::ReadWrite).unwrap();
    c.property("Next", "TBase", Access::ReadWrite).unwrap();
    r.add_class("TOther", Some("TBase")).unwrap();
    r.add_type("HRESULT", "LongInt").unwrap();
    r.add_interface(
        "IThing",
        "IUnknown",
        "{00000001-0002-0003-0405-060708090A0B}",
        &[
            "function Half(const N: Integer; out R: Integer): HRESULT; stdcall;",
            "function Twice(const N: Integer): Integer; safecall;",
        ],
    )
    .unwrap();
    r.add_type(
        "TCallback",
        "function(const N: Integer; var Total: Integer): Boolean",
    )
    .unwrap();
    r.add_variable("Main", "TChild").unwrap();
    for f in [
        "procedure Print(const S: String);",
        "function Each(const C: TCallback; const Count: Integer): Integer;",
        "function HostProc: TCallback;",
        "procedure Fire(const O: TChild);",
        "function Get(const Name: String): Variant;",
        "function Thing: IUnknown;",
        "procedure Stop;",
        "function GetExceptionMessage: String;",
    ] {
        r.add_function(f).unwrap_or_else(|e| panic!("{e}"));
    }
    r
}

#[derive(Default)]
struct Object {
    class: String,
    name: String,
    size: i64,
    items: HashMap<i64, String>,
    event: ProcRef,
    next: Option<Value>,
}

#[derive(Default)]
struct Test {
    objects: Vec<Object>,
    out: Vec<String>,
}

fn text(v: &Value) -> String {
    v.as_string().unwrap()
}

fn number(v: Option<Value>) -> Option<i64> {
    v?.as_int()
}

impl Test {
    fn get(&mut self, o: ObjectRef) -> &mut Object {
        &mut self.objects[o.0 as usize - 1]
    }

    fn create(&mut self, class: &str, name: &str) -> ObjectRef {
        self.objects.push(Object {
            class: class.into(),
            name: name.into(),
            ..Object::default()
        });
        ObjectRef(self.objects.len() as u64)
    }
}

impl Host for Test {
    fn call_function(
        &mut self,
        vm: &mut Vm,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        Ok(Some(match proc.name.as_str() {
            "Print" => {
                self.out.push(text(&args[0]));
                return Ok(None);
            }
            "Each" => {
                let Value::Proc(p) = args[0] else {
                    panic!("{args:?}")
                };
                let mut a = [Value::Int(0), Value::Int(100)];
                for i in 0..args[1].as_int().unwrap() {
                    a[0] = Value::Int(i);
                    if vm.call(self, p, &mut a)?.unwrap().as_bool() == Some(false) {
                        break;
                    }
                }
                a[1].clone()
            }
            "HostProc" => Value::Proc(ProcRef::Host(77)),
            "Fire" => {
                let o = args[0].as_object().unwrap();
                let mut a = [args[0].clone(), true.into()];
                let event = self.get(o).event;
                vm.call(self, event, &mut a)?;
                self.out.push(format!("go={:?}", a[1].as_bool().unwrap()));
                return Ok(None);
            }
            "Get" => Value::Variant(Variant::Dispatch(Some(InterfaceRef::new(text(&args[0]))))),
            "Thing" => Value::Interface(Some(InterfaceRef::new(5i32))),
            "Stop" => {
                let mut e = Error::exception("stop");
                e.payload = Some(Rc::new(42u8));
                return Err(e);
            }
            "GetExceptionMessage" => Value::string(&vm.exception_message()),
            n => return Err(Error::cannot_import(n)),
        }))
    }

    fn call_dll(
        &mut self,
        _: &mut Vm,
        import: &DllImport,
        _: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        args[1] = Value::string(&format!("{}:{}", import.dll, import.function));
        Ok(Some(Value::Int(args[0].as_int().unwrap() * 2)))
    }

    fn dll_last_error(&mut self) -> i32 {
        5
    }

    fn unload_dll(&mut self, name: &str) -> Result<()> {
        self.out.push(format!("unload {name}"));
        Ok(())
    }

    fn construct(
        &mut self,
        _: &mut Vm,
        class: &str,
        _: &Proc,
        args: &mut [Value],
    ) -> Result<ObjectRef> {
        Ok(self.create(class, &text(&args[0])))
    }

    fn call_method(
        &mut self,
        _: &mut Vm,
        o: ObjectRef,
        _: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        match proc.name.as_str() {
            "Free" => {
                let name = self.get(o).name.clone();
                self.out.push(format!("free {name}"));
                Ok(None)
            }
            "Add" => {
                let n = args[0].as_int().unwrap() + args[1].as_int().unwrap();
                args[0] = Value::Int(n);
                Ok(Some((n > 10).into()))
            }
            n => panic!("{n}"),
        }
    }

    fn get_property(
        &mut self,
        _: &mut Vm,
        o: ObjectRef,
        _: &str,
        name: &str,
        index: &[Value],
    ) -> Result<Value> {
        let object = self.get(o);
        Ok(match name {
            "Name" => Value::string(&object.name),
            "Size" => Value::Int(object.size),
            "OnEvent" => Value::Proc(object.event),
            "Next" => object.next.clone().unwrap(),
            "Items" => {
                let i = index[0].as_int().unwrap();
                Value::string(object.items.get(&i).map_or("", |s| s))
            }
            n => panic!("{n}"),
        })
    }

    fn set_property(
        &mut self,
        _: &mut Vm,
        o: ObjectRef,
        _: &str,
        name: &str,
        index: &[Value],
        value: Value,
    ) -> Result<()> {
        let object = self.get(o);
        match name {
            "Size" | "Secret" => object.size = value.as_int().unwrap(),
            "Next" => object.next = Some(value),
            "OnEvent" => {
                let Value::Proc(p) = value else {
                    panic!("{value:?}")
                };
                object.event = p;
            }
            "Items" => {
                object
                    .items
                    .insert(index[0].as_int().unwrap(), text(&value));
            }
            n => panic!("{n}"),
        }
        Ok(())
    }

    fn is_instance(&mut self, o: ObjectRef, class: &str) -> bool {
        let own = self.get(o).class.clone();
        class.eq_ignore_ascii_case("TBase") || own.eq_ignore_ascii_case(class)
    }

    fn call_interface(
        &mut self,
        _: &mut Vm,
        object: &InterfaceRef,
        interface: &str,
        index: u32,
        safecall: bool,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        assert_eq!(object.downcast_ref(), Some(&5i32));
        self.out
            .push(format!("{interface}.{} {index} {safecall}", proc.name));
        let n = args[0].as_int().unwrap();
        if proc.name.eq_ignore_ascii_case("Half") {
            args[1] = Value::Int(n / 2);
            Ok(Some(Value::Int(0)))
        } else {
            Ok(Some(Value::Int(n * 2)))
        }
    }

    fn query_interface(
        &mut self,
        object: &InterfaceRef,
        interface: &str,
        _: &[u8; 16],
    ) -> Option<InterfaceRef> {
        interface
            .eq_ignore_ascii_case("IThing")
            .then(|| object.clone())
    }

    fn invoke(
        &mut self,
        _: &mut Vm,
        object: &InterfaceRef,
        name: &str,
        put: bool,
        args: Vec<Variant>,
    ) -> Result<Variant> {
        let on = object.downcast_ref::<String>().unwrap();
        self.out
            .push(format!("{on}.{name} put={put} {}", args.len()));
        match name {
            "Child" => Ok(Variant::Dispatch(Some(InterfaceRef::new(format!(
                "{on}.{name}"
            ))))),
            "Bad" => Err(Error::exception("bad call")),
            _ => Ok(args.first().cloned().unwrap_or(Variant::Integer(9))),
        }
    }

    fn call_proc(&mut self, _: &mut Vm, id: u64, args: &mut [Value]) -> Result<Option<Value>> {
        assert_eq!(id, 77);
        args[1] = Value::Int(args[0].as_int().unwrap() + 1000);
        Ok(Some(true.into()))
    }
}

fn program(source: &str) -> Program {
    let c = compile(&registry(), source, &Exports::new());
    let p = c.unwrap_or_else(|e| panic!("{e}\n{source}")).program;
    Program::from_bytes(&p.to_bytes()).unwrap()
}

#[track_caller]
fn run(source: &str) -> String {
    let mut host = Test::default();
    let mut vm = Vm::new(program(source), &mut host).unwrap();
    vm.run_main(&mut host)
        .unwrap_or_else(|e| panic!("{e} {:?}: {:?}", e.location, host.out));
    host.out.join("|")
}

#[test]
fn classes() {
    assert_eq!(
        run("var O: TBase; C: TChild; N: Integer; begin
            C := TChild.Create('c'); O := C;
            C.Size := 5; C.Secret := C.Size + 1; Print(IntToStr(O.Size));
            C[3] := 'three'; Print(C[3] + C.Items[3]);
            N := 5; if not C.Add(N, 3) then Print(IntToStr(N)); if O.Add(N, 9) then Print(IntToStr(N));
            if O is TChild then Print('is'); if not (O is TOther) then Print('is not');
            Print(TChild(O).Name); Print((O as TChild).Name);
            C.Next := O; if C.Next = O then Print('same'); with C do Print(Name);
            C.Free;
            O := nil; if O = nil then Print('nil'); end."),
        "6|threethree|8|17|is|is not|c|c|same|c|free c|nil"
    );
}

#[test]
fn class_errors() {
    let error = |s: &str| {
        let e = compile(&registry(), s, &Exports::new())
            .err()
            .unwrap_or_else(|| panic!("{s}"));
        e.to_string()
    };
    assert!(error("var O: TBase; begin O.Name := 'x'; end.").contains("Read"));
    assert!(error("var O: TBase; begin Print(IntToStr(O.Secret)); end.").contains("Write"));
    assert!(error("var O: TBase; begin O.Foo; end.").contains("Unknown identifier 'FOO'"));
    assert!(error("var O: TChild; begin O := TBase.Create('a'); end.").contains("Type mismatch"));

    let mut host = Test::default();
    let source = "var O: TBase; begin O := TOther.Create('x'); Print((O as TChild).Name); end.";
    let mut vm = Vm::new(program(source), &mut host).unwrap();
    assert!(vm.run_main(&mut host).is_err(), "a wrong cast");
    let mut vm = Vm::new(program("var O: TBase; begin O.Size := 1; end."), &mut host).unwrap();
    assert_eq!(
        vm.run_main(&mut host).unwrap_err().code,
        ErrorCode::CouldNotCallProc
    );
    let mut vm = Vm::new(program("var O: TChild; begin O.Next.Free; end."), &mut host).unwrap();
    assert_eq!(
        vm.run_main(&mut host).unwrap_err().code,
        ErrorCode::CouldNotCallProc
    );
}

#[test]
fn events_and_callbacks() {
    assert_eq!(
        run("var C: TChild; Last: String;
            procedure Handler(Sender: TBase; var Go: Boolean);
            begin Last := Sender.Name; Go := False; end;
            function Sum(const N: Integer; var Total: Integer): Boolean;
            begin Total := Total + N; Result := N < 3; end;
            function Nested(const N: Integer; var Total: Integer): Boolean;
            begin Total := Total + Each(@Sum, 2); Result := True; end;
            function Raises(const N: Integer; var Total: Integer): Boolean;
            begin Stop; Result := True; end;
            begin
              C := TChild.Create('me'); C.OnEvent := @Handler; Fire(C); Print(Last);
              if C.OnEvent <> nil then Print('set');
              C.OnEvent := nil; if C.OnEvent = nil then Print('unset');
              Print(IntToStr(Each(@Sum, 10)));
              Print(IntToStr(Each(@Nested, 2)));
              Print(IntToStr(Each(HostProc, 3)));
              try Each(@Raises, 2); except Print(GetExceptionMessage); end;
              Print('end');
            end."),
        "go=false|me|set|unset|106|302|1002|stop|end"
    );
}

#[test]
fn late_binding() {
    assert_eq!(
        run("var V, W: Variant; begin
            V := Get('app'); V.Run; W := V.Value; Print(IntToStr(W)); Print(V.Echo('hi', 2));
            V.Title := 'x'; V.Child.Name := 'y'; W := V.Child.Count;
            try V.Bad; except Print(GetExceptionMessage); end; end."),
        "app.Run put=false 0|app.Value put=false 0|9|app.Echo put=false 2|hi|\
         app.Title put=true 1|app.Child put=false 0|app.Child.Name put=true 1|\
         app.Child put=false 0|app.Child.Count put=false 0|app.Bad put=false 0|bad call"
    );
}

#[test]
fn interfaces() {
    let out = run("var U: IUnknown; T: IThing; R: Integer; begin
        U := Thing; T := IThing(U); if T.Half(8, R) = 0 then Print(IntToStr(R));
        Print(IntToStr(T.Twice(4))); T := nil; if T = nil then Print('nil'); end.");
    assert_eq!(out, "IThing.Half 3 false|4|IThing.Twice 4 true|8|nil");
}

#[test]
fn dlls() {
    assert_eq!(
        run(
            "function F(A: Integer; var S: String): Integer; external 'f@d.dll stdcall';
            var S: String; begin Print(IntToStr(F(4, S)) + S + IntToStr(DLLGetLastError));
            UnloadDLL('d.dll'); end."
        ),
        "8d.dll:f5|unload d.dll"
    );
}

#[test]
fn linking_can_fail() {
    struct Strict;
    impl Host for Strict {
        fn link(&mut self, _: &Proc, import: &Import) -> Result<()> {
            match import {
                Import::Function(name) => Err(Error::cannot_import(name)),
                _ => Ok(()),
            }
        }
    }
    let result = Vm::new(program("begin Print('a'); end."), &mut Strict);
    assert!(matches!(result, Err(StartError::Link(e)) if e.code == ErrorCode::CannotImport));
}

#[test]
fn the_host_calls() {
    let source = "var Count: Integer; Name: String; Small: Byte;
        function Twice(N: Integer): Integer; begin Result := N * 2; Count := Count + 1; end;
        procedure Change(var S: String; const T: String); begin S := S + T; end;
        procedure Fails; begin Count := 0; Stop; end;
        begin Count := 1; Main.Size := 3; end.";
    let mut host = Test::default();
    let main = host.create("TChild", "main");
    let mut vm = Vm::new(program(source), &mut host).unwrap();
    assert!(vm.set_global("MAIN", Value::Object(main)).unwrap());
    assert!(!vm.set_global("Missing", Value::Int(1)).unwrap());
    vm.run_main(&mut host).unwrap();
    assert_eq!(host.objects[0].size, 3);

    let r = vm
        .call_by_name(&mut host, "tWICE", &mut [Value::Int(21)])
        .unwrap();
    assert_eq!(number(r), Some(42));
    assert_eq!(number(vm.global("count")), Some(2));
    let mut args = [Value::string("a"), Value::string("b")];
    assert!(
        vm.call_by_name(&mut host, "Change", &mut args)
            .unwrap()
            .is_none()
    );
    assert_eq!(text(&args[0]), "ab");
    assert!(vm.set_global("Small", Value::Int(300)).unwrap());
    assert_eq!(number(vm.global("Small")), Some(44));

    let e = vm.call_by_name(&mut host, "Fails", &mut []).unwrap_err();
    assert_eq!(e.message(), "stop");
    assert_eq!(e.payload.unwrap().downcast_ref(), Some(&42u8));
    assert_eq!(e.location.unwrap().line, 4);
    // It can go on after an error.
    let r = vm
        .call_by_name(&mut host, "Twice", &mut [Value::Int(1)])
        .unwrap();
    assert_eq!(number(r), Some(2));

    for (name, args) in [
        ("Missing", vec![]),
        ("Twice", vec![]),
        ("Twice", vec![Value::Int(1), Value::Int(2)]),
        ("Twice", vec![Value::string("x")]),
    ] {
        assert!(
            vm.call_by_name(&mut host, name, &mut args.clone()).is_err(),
            "{name} {args:?}"
        );
    }
    let names: Vec<_> = vm
        .procs()
        .map(|(_, p)| p.name.to_ascii_lowercase())
        .collect();
    assert_eq!(names, ["!main", "twice", "change", "fails"]);
}

/// Such as `Check: Has('x')` where `Has` is a function of the host.
#[test]
fn functions_of_the_host_by_name() {
    let mut e = Exports::new();
    e.add("Get", "Variant @String", false, Some(Default::default()));
    e.add("Length", "LongInt @AnyString", false, None);
    let p = compile(&registry(), "procedure A; begin end;", &e)
        .unwrap()
        .program;
    let p = Program::from_bytes(&p.to_bytes()).unwrap();
    let mut host = Test::default();
    let mut vm = Vm::new(p, &mut host).unwrap();
    let r = vm
        .call_by_name(&mut host, "get", &mut [Value::string("x")])
        .unwrap();
    let Some(Value::Variant(Variant::Dispatch(Some(o)))) = r else {
        panic!("{r:?}")
    };
    assert_eq!(o.downcast_ref::<String>().unwrap(), "x");
    assert!(vm.find_proc("Length").is_none());
}

#[test]
fn events_by_attribute() {
    let mut r = registry();
    r.add_event_attribute("event");
    let mut e = Exports::new();
    e.add("Next", "Boolean @LongInt", true, None);
    let source = "function Next(I: Integer): Boolean; begin Print('a'); Result := I > 1; end;
        <event('Next')> function B(I: Integer): Boolean; begin Print('b'); Result := I > 2; end;
        <event('Next')> function C(I: Integer): Boolean; begin Print('c'); Result := True; end;";
    let p = compile(&r, source, &e)
        .unwrap_or_else(|e| panic!("{e}"))
        .program;
    let mut host = Test::default();
    let mut vm = Vm::new(p, &mut host).unwrap();
    let mut call = |n: i64| {
        let mut results = vec![];
        vm.call_event(&mut host, "Next", &mut [Value::Int(n)], |r| {
            results.push(r.unwrap().as_bool().unwrap());
            *results.last().unwrap()
        })
        .unwrap();
        results
    };
    assert_eq!(call(1).last(), Some(&false));
    assert_eq!(call(3), [true, true, true]);
}

#[test]
fn code_pages() {
    let mut host = Test::default();
    let source = "var A: AnsiString; S: String; begin A := #$1234; S := A; Print(S); end.";
    let mut vm = Vm::new(program(source), &mut host).unwrap();
    vm.run_main(&mut host).unwrap();
    vm.set_code_page(CodePage {
        to_wide: |b| String::from_utf8_lossy(b).encode_utf16().collect(),
        to_ansi: |w| String::from_utf16_lossy(w).into_bytes(),
    });
    vm.run_main(&mut host).unwrap();
    assert_eq!(host.out, ["?", "\u{1234}"]);
}

#[test]
fn endless_calls_through_the_host_are_an_error() {
    let run = || {
        let source = "function F(const N: Integer; var T: Integer): Boolean;
            begin Each(@F, 1); Result := True; end; begin Each(@F, 1); end.";
        let mut host = Test::default();
        let mut vm = Vm::new(program(source), &mut host).unwrap();
        vm.run_main(&mut host).unwrap_err().code
    };
    // A level takes 35 KB without optimizations, and 3 KB with them.
    let thread = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(run)
        .unwrap();
    assert_eq!(thread.join().unwrap(), ErrorCode::OutOfMemory);
}
