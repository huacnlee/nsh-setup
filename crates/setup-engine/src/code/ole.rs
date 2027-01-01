// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Objects of COM.

use std::rc::Rc;

use pascal_script::{
    bytecode::{CallConv, Proc},
    vm::{self, InterfaceRef, Value, Variant, Vm},
};
use setup_win::{
    library::Function as Address,
    ole::{self, Failure, InvokeError, Object},
};

use super::{
    call::{Call, DONE, Function, answer},
    dll,
    native::{self, Target, Types},
};
use crate::app::App;

fn failure(failure: Failure) -> vm::Error {
    vm::Error::exception(failure.describe())
}

/// `OleCheck`
pub(super) fn check(result: i32) -> Result<(), vm::Error> {
    Failure::check(result).map_err(failure)
}

impl App {
    pub(super) fn invoke_member(
        object: &InterfaceRef,
        name: &str,
        put: bool,
        args: &[Variant],
    ) -> Result<Variant, vm::Error> {
        let args: Result<Vec<_>, _> = args.iter().map(native::to_ole).collect();
        native::object_of(object)?
            .invoke(name, put, &args?)
            .map(native::from_ole)
            .map_err(|error| match error {
                InvokeError::UnknownMethod => vm::Error::exception("Unknown method"),
                InvokeError::Exception(text) => vm::Error::exception(text),
                // The payload keeps an empty message as it is.
                InvokeError::Failed(Failure(code)) => {
                    vm::Error::exception(setup_win::Code(code as u32).describe())
                        .with_payload(Rc::new(()))
                }
            })
    }

    pub(super) fn call_method_at(
        &mut self,
        vm: &mut Vm,
        object: &InterfaceRef,
        index: u32,
        safecall: bool,
        proc: &Proc,
        args: &mut [Value],
    ) -> Result<Option<Value>, vm::Error> {
        let object = native::object_of(object)?.clone();
        let program = vm.shared_program();
        dll::set_running(self, vm);
        // The object is the first argument, and not one of the parameters.
        let params = match proc.params.len() > args.len() {
            true => &proc.params[proc.params.len() - args.len()..],
            false => &proc.params[..],
        };
        // SAFETY: the script says which methods the interface has, and what they take.
        let (result, _) = unsafe {
            let target = Target {
                function: Address::method(object.as_raw(), index as usize),
                object: Some(object.as_raw() as u64),
                params,
                result: proc.result,
                convention: CallConv::Stdcall,
                safecall,
            };
            native::call(Types(&program.types), &target, args, &mut |_| {
                Err(vm::Error::exception(
                    "Passing a procedure to a method of an interface is not implemented",
                ))
            })?
        };
        self.finish_callbacks()?;
        Ok(result)
    }
}

/// The bytes of a `TGUID`.
fn guid(call: &Call<'_>, index: usize) -> [u8; 16] {
    let fields = call.items(index);
    let number = |index: usize| {
        fields
            .get(index)
            .and_then(Value::as_int)
            .unwrap_or_default()
    };
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&(number(0) as u32).to_le_bytes());
    bytes[4..6].copy_from_slice(&(number(1) as u16).to_le_bytes());
    bytes[6..8].copy_from_slice(&(number(2) as u16).to_le_bytes());
    let rest = fields.get(3).and_then(Value::items).unwrap_or_default();
    for (byte, value) in bytes[8..].iter_mut().zip(&rest) {
        *byte = value.as_int().unwrap_or_default() as u8;
    }
    bytes
}

fn guid_text(bytes: &[u8; 16]) -> String {
    let hex = |range: &[u8]| -> String { range.iter().map(|byte| format!("{byte:02X}")).collect() };
    let reversed = |range: &[u8]| hex(&range.iter().rev().copied().collect::<Vec<_>>());
    format!(
        "{{{}-{}-{}-{}-{}}}",
        reversed(&bytes[..4]),
        reversed(&bytes[4..6]),
        reversed(&bytes[6..8]),
        hex(&bytes[8..10]),
        hex(&bytes[10..])
    )
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("olecheck", |c| {
        check(c.int(0))?;
        DONE
    }),
    ("stringtoguid", |c| {
        let bytes = ole::guid_bytes(&c.text(0)).map_err(failure)?;
        let rest = bytes[8..].iter().map(|&byte| byte.into()).collect();
        answer(Value::record(vec![
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).into(),
            u16::from_le_bytes([bytes[4], bytes[5]]).into(),
            u16::from_le_bytes([bytes[6], bytes[7]]).into(),
            Value::StaticArray(Rc::new(rest)),
        ]))
    }),
    ("createcomobject", |c| {
        let class = guid(c, 0);
        let object = Object::create(&class).map_err(|failure| {
            vm::Error::exception(format!(
                "{}, ClassID: {}",
                failure.describe(),
                guid_text(&class)
            ))
        })?;
        answer(native::interface(Some(object)))
    }),
    ("createoleobject", |c| {
        let class = c.text(0);
        let object = Object::create_by_name(&class).map_err(|failure| {
            vm::Error::exception(format!("{}, ProgID: \"{class}\"", failure.describe()))
        })?;
        answer(native::interface(Some(object)))
    }),
    ("getactiveoleobject", |c| {
        let object = Object::active(&c.text(0)).map_err(failure)?;
        answer(native::interface(Some(object)))
    }),
];
