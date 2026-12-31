//! What the host supplies to a running script.

use super::{
    Vm,
    error::Error,
    value::{InterfaceRef, ObjectRef, Value, Variant},
};
use crate::{
    bytecode::{DllImport, Import, Proc},
    text,
};

/// Converts between bytes and UTF-16 for `AnsiString`.
#[derive(Clone, Copy, Debug)]
pub struct CodePage {
    /// Bytes to units of UTF-16.
    pub to_wide: fn(&[u8]) -> Vec<u16>,
    /// Units of UTF-16 to bytes.
    pub to_ansi: fn(&[u16]) -> Vec<u8>,
}

impl Default for CodePage {
    /// Code page 1252.
    fn default() -> Self {
        CodePage {
            to_wide: text::ansi_to_wide,
            to_ansi: text::wide_to_ansi,
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn missing<T>(name: &str) -> Result<T> {
    Err(Error::cannot_import(name))
}

/// The functions and classes which a script uses.
///
/// Each method gets the virtual machine, so that it can call procedures of the
/// script with [`Vm::call`]. `proc` has the name of the function, and the types
/// and modes of the parameters. Parameters by reference are in `args` with their
/// value, and what the method leaves there goes back into the variable. A result
/// is fitted to the declared type.
///
/// Whatever a host does not implement fails with `Cannot Import`.
#[allow(unused_variables)]
pub trait Host {
    /// Looks at everything which the program imports, before it runs. An error
    /// here stops the program from loading, as for a DLL which is not there and is
    /// not declared with `delayload`.
    fn link(&mut self, proc: &Proc, import: &Import) -> Result<()> {
        Ok(())
    }

    /// Calls a function which was declared with `Registry::add_function`.
    fn call_function(
        &mut self,
        vm: &mut Vm,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        missing(&proc.name)
    }

    /// Calls a function of a DLL.
    fn call_dll(
        &mut self,
        vm: &mut Vm,
        import: &DllImport,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        missing(&proc.name)
    }

    /// `UnloadDll`.
    fn unload_dll(&mut self, name: &str) -> Result<()> {
        missing("UnloadDll")
    }

    /// `DllGetLastError`: the error code after the last call of a DLL.
    fn dll_last_error(&mut self) -> i32 {
        0
    }

    /// Makes an object of a class. The class is the one which the script names.
    fn construct(
        &mut self,
        vm: &mut Vm,
        class: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<ObjectRef> {
        missing(&format!("{class}.{}", proc.name))
    }

    /// Calls a method. The class is the one which declares it. `args` do not have
    /// the object.
    fn call_method(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        missing(&format!("{class}.{}", proc.name))
    }

    /// Reads a property. `index` has the values between the brackets.
    fn get_property(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        name: &str,
        index: &[Value],
    ) -> Result<Value> {
        missing(&format!("{class}.{name}"))
    }

    /// Writes a property. An event handler is a [`Value::Proc`].
    fn set_property(
        &mut self,
        vm: &mut Vm,
        object: ObjectRef,
        class: &str,
        name: &str,
        index: &[Value],
        value: Value,
    ) -> Result<()> {
        missing(&format!("{class}.{name}"))
    }

    /// Whether an object, which is not nil, is of a class or of one below it.
    fn is_instance(&mut self, object: ObjectRef, class: &str) -> bool {
        false
    }

    /// Calls a method of an interface. `index` is its place in the table of
    /// methods, with those of the parents.
    #[allow(clippy::too_many_arguments)]
    fn call_interface(
        &mut self,
        vm: &mut Vm,
        object: &InterfaceRef,
        interface: &str,
        index: u32,
        safecall: bool,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>> {
        missing(&format!("{interface}.{}", proc.name))
    }

    /// `QueryInterface`.
    fn query_interface(
        &mut self,
        object: &InterfaceRef,
        interface: &str,
        guid: &[u8; 16],
    ) -> Option<InterfaceRef> {
        None
    }

    /// The interface of an object, which is not nil.
    fn object_interface(
        &mut self,
        object: ObjectRef,
        interface: &str,
        guid: &[u8; 16],
    ) -> Option<InterfaceRef> {
        None
    }

    /// Calls a method or property by name, as in `ExcelApp.Visible := True`. With
    /// `put` it sets a property to the last argument. No name means the default
    /// member.
    fn invoke(
        &mut self,
        vm: &mut Vm,
        object: &InterfaceRef,
        name: &str,
        put: bool,
        args: Vec<Variant>,
    ) -> Result<Variant> {
        Err(Error::exception("Unknown method"))
    }

    /// Calls the procedure behind a `ProcRef::Host`.
    fn call_proc(&mut self, vm: &mut Vm, proc: u64, args: &mut [Value]) -> Result<Option<Value>> {
        missing("procedure pointer")
    }
}

/// A host without anything.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoHost;

impl Host for NoHost {}
