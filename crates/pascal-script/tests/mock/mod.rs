//! A host with the few classes and functions of Inno Setup which its own test
//! of the script language needs.
#![allow(dead_code, unreachable_pub, missing_docs)]

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use pascal_script::{
    bytecode::{DllImport, Import, Proc},
    vm::{
        AnyValue, Error, Host, InterfaceRef, ObjectRef, ProcRef, Value, Variant, VariantArray, Vm,
    },
};

type Result<T> = std::result::Result<T, Error>;

#[derive(Default)]
struct Object {
    class: String,
    lines: Vec<String>,
    sorted: bool,
    data: Vec<u8>,
    position: usize,
    on_change: Option<ProcRef>,
    properties: HashMap<String, Value>,
}

type Dictionary = RefCell<Vec<(String, Variant)>>;

#[derive(Default)]
pub struct Mock {
    next: u64,
    objects: HashMap<u64, Object>,
    pub last_error: i32,
    pub log: Vec<String>,
}

fn text(v: &Value) -> String {
    v.as_string()
        .unwrap_or_else(|| panic!("not a string: {v:?}"))
}

fn int(v: &Value) -> i64 {
    v.as_int()
        .unwrap_or_else(|| panic!("not an integer: {v:?}"))
}

/// `Format` with `%d`, `%u`, `%g`, `%.nf` and `%s`.
pub fn format(template: &str, args: &[Value]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut kind = chars.next().unwrap();
        let mut decimals = String::new();
        while kind == '.' || kind.is_ascii_digit() {
            decimals.extend(kind.is_ascii_digit().then_some(kind));
            kind = chars.next().unwrap();
        }
        let Some(Value::Any(arg)) = args.next() else {
            panic!("no argument for %{kind}")
        };
        let AnyValue { value, .. } = &**arg;
        out += &match (kind, value) {
            ('u', v) => (int(v) as u64).to_string(),
            ('d', v) => int(v).to_string(),
            ('f', v) => {
                let n = decimals.parse().unwrap_or(2);
                format!("{:.n$}", v.as_real().unwrap())
            }
            ('g', v) => v.as_real().unwrap().to_string(),
            ('s', Value::Int(c)) => String::from_utf16_lossy(&[*c as u16]),
            ('s', v) => text(v),
            _ => panic!("%{kind}"),
        };
    }
    out
}

impl Mock {
    pub fn object(&mut self, class: &str) -> ObjectRef {
        self.next += 1;
        self.objects.insert(
            self.next,
            Object {
                class: class.into(),
                ..Object::default()
            },
        );
        ObjectRef(self.next)
    }

    fn get(&mut self, o: ObjectRef) -> Result<&mut Object> {
        self.objects
            .get_mut(&o.0)
            .ok_or_else(|| Error::exception("Access violation"))
    }

    /// Calls the event handler as the original class would do it.
    fn changed(&mut self, vm: &mut Vm, o: ObjectRef) -> Result<()> {
        let object = self.get(o)?;
        if object.sorted {
            object.lines.sort();
        }
        if let Some(p) = object.on_change {
            vm.call(self, p, &mut [Value::Object(o)])?;
        }
        Ok(())
    }
}

fn parent(class: &str) -> Option<&'static str> {
    Some(match class {
        "TStringList" => "TStrings",
        "TStringStream" => "TStream",
        "TStrings" | "TComponent" => "TPersistent",
        "TNewEdit" => "TEdit",
        "TEdit" => "TCustomEdit",
        "TCustomEdit" => "TWinControl",
        "TWinControl" => "TControl",
        "TControl" => "TComponent",
        "TStream" | "TPersistent" => "TObject",
        _ => return None,
    })
}

impl Host for Mock {
    fn link(&mut self, _: &Proc, _: &Import) -> Result<()> {
        Ok(())
    }

    fn call_function(
        &mut self,
        vm: &mut Vm,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        let name = proc.name.as_str();
        let v = match name {
            "Format" => Value::string(&format(&text(&args[0]), &args[1].items().unwrap())),
            "RaiseException" => return Err(Error::exception(text(&args[0]))),
            "GetExceptionMessage" => Value::string(&vm.exception_message()),
            "Log" => {
                self.log.push(text(&args[0]));
                return Ok(None);
            }
            "Round" => Value::Int(args[0].as_real().unwrap().round_ties_even() as i64),
            "Trunc" => Value::Int(args[0].as_real().unwrap().trunc() as i64),
            "CompareText" => {
                let (a, b) = (text(&args[0]).to_uppercase(), text(&args[1]).to_uppercase());
                Value::Int(a.cmp(&b) as i64)
            }
            "StringJoin" => {
                let items: Vec<_> = args[1].items().unwrap().iter().map(text).collect();
                Value::string(&items.join(&text(&args[0])))
            }
            "StringSplit" => {
                let by = text(&args[1].items().unwrap()[0]);
                let s = text(&args[0]);
                Value::array(s.split(&by).map(Value::string).collect())
            }
            "TestPSStackHelper_InvokeCallback" => match args[0] {
                Value::Proc(ProcRef::Nil) => Value::Int(-1),
                Value::Proc(p) => vm
                    .call(self, p, &mut args[1..])?
                    .expect("a function gives a result"),
                _ => panic!("{args:?}"),
            },
            "CreateOleObject" => {
                assert_eq!(text(&args[0]), "Scripting.Dictionary");
                Value::Interface(Some(InterfaceRef::new(Dictionary::default())))
            }
            n if n.starts_with("TestInnerfuse_Echo") => args[0].clone(),
            n if n.starts_with("TestInnerfuse_SumRec")
                || n.starts_with("TestInnerfuse_SumArray") =>
            {
                Value::Int(args[0].items().unwrap().iter().map(int).sum())
            }
            "TestInnerfuse_OpenArray" => Value::Int(args[0].items().unwrap().iter().map(int).sum()),
            _ => return Err(Error::cannot_import(name)),
        };
        Ok(Some(v))
    }

    fn call_dll(
        &mut self,
        _: &mut Vm,
        import: &DllImport,
        _: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        match import.function.as_str() {
            "GetCurrentProcessId" => Ok(Some(Value::Int(4711))),
            "SetLastError" => {
                self.last_error = int(&args[0]) as i32;
                Ok(None)
            }
            f => Err(Error::cannot_import(f)),
        }
    }

    fn dll_last_error(&mut self) -> i32 {
        self.last_error
    }

    fn construct(
        &mut self,
        _: &mut Vm,
        class: &str,
        _: &Proc,
        args: &mut [Value],
    ) -> Result<ObjectRef> {
        let o = self.object(class);
        if class == "TStringStream" {
            self.get(o)?.data = text(&args[0]).into_bytes();
        }
        Ok(o)
    }

    fn call_method(
        &mut self,
        vm: &mut Vm,
        o: ObjectRef,
        _: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        Ok(match proc.name.as_str() {
            "Free" => {
                self.objects.remove(&o.0);
                None
            }
            "Add" => {
                let object = self.get(o)?;
                object.lines.push(text(&args[0]));
                let index = object.lines.len() as i64 - 1;
                self.changed(vm, o)?;
                Some(Value::Int(index))
            }
            "Delete" => {
                let object = self.get(o)?;
                let i = int(&args[0]) as usize;
                if i >= object.lines.len() {
                    return Err(Error::exception(format!("List index out of bounds ({i})")));
                }
                object.lines.remove(i);
                self.changed(vm, o)?;
                None
            }
            "Clear" => {
                self.get(o)?.lines.clear();
                self.changed(vm, o)?;
                None
            }
            "Assign" => {
                let lines = self.get(args[0].as_object().unwrap())?.lines.clone();
                self.get(o)?.lines = lines;
                None
            }
            "IndexOf" | "Find" => {
                let s = text(&args[0]);
                let found = self.get(o)?.lines.iter().position(|l| *l == s);
                if proc.name == "Find" {
                    args[1] = Value::Int(found.unwrap_or(0) as i64);
                    Some(found.is_some().into())
                } else {
                    Some(Value::Int(found.map_or(-1, |i| i as i64)))
                }
            }
            "Read" => {
                let object = self.get(o)?;
                let count = (int(&args[1]) as usize).min(object.data.len() - object.position);
                object.position += count;
                Some(Value::Int(count as i64))
            }
            "Seek" => {
                self.get(o)?.position = int(&args[0]) as usize;
                Some(args[0].clone())
            }
            n => return Err(Error::cannot_import(n)),
        })
    }

    fn get_property(
        &mut self,
        _: &mut Vm,
        o: ObjectRef,
        _: &str,
        name: &str,
        index: &[Value],
    ) -> Result<Value> {
        let object = self.get(o)?;
        Ok(match name {
            "Count" => Value::Int(object.lines.len() as i64),
            "Strings" => {
                let i = int(&index[0]) as usize;
                let error = || Error::exception(format!("List index out of bounds ({i})"));
                Value::string(object.lines.get(i).ok_or_else(error)?)
            }
            "Sorted" => object.sorted.into(),
            "CommaText" => Value::string(&object.lines.join(",")),
            "Size" => Value::Int(object.data.len() as i64),
            "Position" => Value::Int(object.position as i64),
            n => match object.properties.get(n) {
                Some(v) => v.clone(),
                None => return Err(Error::cannot_import(n)),
            },
        })
    }

    fn set_property(
        &mut self,
        vm: &mut Vm,
        o: ObjectRef,
        _: &str,
        name: &str,
        index: &[Value],
        value: Value,
    ) -> Result<()> {
        let object = self.get(o)?;
        match name {
            "Strings" => object.lines[int(&index[0]) as usize] = text(&value),
            "Sorted" => object.sorted = value.as_bool().unwrap(),
            "CommaText" => object.lines = text(&value).split(',').map(Into::into).collect(),
            "OnChange" => {
                let Value::Proc(p) = value else {
                    panic!("{value:?}")
                };
                object.on_change = (p != ProcRef::Nil).then_some(p);
                return Ok(());
            }
            "Size" => object.data.resize(int(&value) as usize, 0),
            "Position" => object.position = int(&value) as usize,
            n => {
                object.properties.insert(n.into(), value);
                return Ok(());
            }
        }
        self.changed(vm, o)
    }

    fn is_instance(&mut self, object: ObjectRef, class: &str) -> bool {
        let Some(object) = self.objects.get(&object.0) else {
            return false;
        };
        let mut at = Some(object.class.as_str());
        while let Some(c) = at {
            if c.eq_ignore_ascii_case(class) {
                return true;
            }
            at = parent(c);
        }
        false
    }

    fn invoke(
        &mut self,
        _: &mut Vm,
        object: &InterfaceRef,
        name: &str,
        put: bool,
        args: Vec<Variant>,
    ) -> Result<Variant> {
        assert!(!put);
        let items = object.downcast_ref::<Dictionary>().expect("a dictionary");
        let key = |v: &Variant| text(&Value::Variant(v.clone()));
        Ok(match name.to_ascii_uppercase().as_str() {
            "ADD" => {
                items.borrow_mut().push((key(&args[0]), args[1].clone()));
                Variant::Empty
            }
            "COUNT" => Variant::Integer(items.borrow().len() as i32),
            "ITEM" => {
                let k = key(&args[0]);
                let items = items.borrow();
                let found = items.iter().find(|i| i.0 == k);
                found.map_or(Variant::Empty, |i| i.1.clone())
            }
            "KEYS" => {
                let keys = items
                    .borrow()
                    .iter()
                    .map(|i| Variant::OleStr(Rc::new(i.0.encode_utf16().collect())))
                    .collect();
                Variant::Array(VariantArray::new(0, keys).unwrap())
            }
            n => return Err(Error::exception(format!("Method '{n}' not supported"))),
        })
    }
}
