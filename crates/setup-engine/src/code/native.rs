// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Values of the script as other programs see them in memory, and calls with them.

use std::rc::Rc;

use pascal_script::{
    bytecode::{Mode, Param, Type, TypeId},
    vm::{self, Elements, InterfaceRef, ObjectRef, ProcRef, Value, Variant},
};
use setup_win::{
    Code,
    library::{self, Function, Returned},
    ole::{self, Object},
};

/// What a class of numbers a type is passed in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    /// The register for whole numbers, or a place on the stack.
    Integer,
    Single,
    Double,
    /// The address of the value.
    Address,
}

/// The types of a program, with their sizes for a 64-bit process.
#[derive(Clone, Copy)]
pub(super) struct Types<'p>(pub &'p [Type]);

impl Types<'_> {
    pub(super) fn get(&self, id: TypeId) -> &Type {
        &self.0[id as usize]
    }

    /// How many bytes a value takes. Records have no gaps.
    pub(super) fn size(&self, id: TypeId) -> usize {
        match self.get(id) {
            Type::U8 | Type::S8 | Type::Boolean | Type::AnsiChar => 1,
            Type::U16 | Type::S16 | Type::WideChar => 2,
            Type::U32 | Type::S32 | Type::Single => 4,
            Type::Variant => ole::VALUE_SIZE,
            Type::Record(fields) => fields.iter().map(|&field| self.size(field)).sum(),
            Type::StaticArray { elem, len, .. } => self.size(*elem) * *len as usize,
            Type::Set { bits } => (*bits as usize).div_ceil(8),
            Type::ProcPtr => 24,
            _ => 8,
        }
    }

    /// Whether a value owns memory outside of it.
    fn is_managed(&self, id: TypeId) -> bool {
        match self.get(id) {
            Type::AnsiString
            | Type::WideString
            | Type::UnicodeString
            | Type::Variant
            | Type::Array(_)
            | Type::Interface { .. } => true,
            Type::Record(fields) => fields.iter().any(|&field| self.is_managed(field)),
            Type::StaticArray { elem, .. } => self.is_managed(*elem),
            _ => false,
        }
    }

    /// How a parameter by value is passed. `is_c` is for the conventions that C has.
    pub(super) fn kind(&self, id: TypeId, is_c: bool) -> Kind {
        match self.get(id) {
            Type::Single => Kind::Single,
            Type::Double | Type::Extended => Kind::Double,
            Type::Variant => Kind::Address,
            Type::Set { .. } if matches!(self.size(id), 1..=4) => Kind::Integer,
            Type::Record(_) | Type::StaticArray { .. } => match self.size(id) {
                1 | 2 | 4 => Kind::Integer,
                8 if is_c => Kind::Integer,
                _ => Kind::Address,
            },
            Type::Set { .. } => Kind::Address,
            _ => Kind::Integer,
        }
    }

    /// Whether the caller passes an address for the result, before the parameters.
    pub(super) fn returns_by_address(&self, id: TypeId) -> bool {
        match self.get(id) {
            Type::Record(_) | Type::StaticArray { .. } => match self.size(id) {
                1 | 2 | 4 => false,
                8 => self.is_managed(id),
                _ => true,
            },
            Type::Set { .. } => self.size(id) > 8,
            _ => self.is_managed(id),
        }
    }
}

fn unsupported(what: &str) -> vm::Error {
    vm::Error::exception(format!(
        "Passing {what} between scripts and DLLs is not implemented"
    ))
}

/// The address of the units of a text, which other programs may change. A zero follows them.
///
/// All variables with the same text see the change, as in the original.
pub(super) fn wide_address(text: &Rc<Vec<u16>>) -> *mut u16 {
    if text.is_empty() {
        return std::ptr::null_mut();
    }
    // SAFETY: nothing holds a reference to the units while the host runs, and the pointer comes from the `Rc` itself.
    let text = unsafe { &mut *Rc::as_ptr(text).cast_mut() };
    text.reserve(1);
    text.spare_capacity_mut()[0].write(0);
    text.as_mut_ptr()
}

/// Like [`wide_address`] for bytes.
fn ansi_address(text: &Rc<Vec<u8>>) -> *mut u8 {
    if text.is_empty() {
        return std::ptr::null_mut();
    }
    // SAFETY: as above.
    let text = unsafe { &mut *Rc::as_ptr(text).cast_mut() };
    text.reserve(1);
    text.spare_capacity_mut()[0].write(0);
    text.as_mut_ptr()
}

/// The length of a text or an array of Delphi, which is right before it.
unsafe fn length_before(address: *const u8) -> usize {
    // SAFETY: as the caller says.
    let length = unsafe { address.sub(4).cast::<i32>().read_unaligned() };
    usize::try_from(length).unwrap_or_default()
}

/// Turns an interface of the script into one of COM.
pub(super) fn object_of(interface: &InterfaceRef) -> Result<&Object, vm::Error> {
    interface
        .downcast_ref()
        .ok_or_else(|| unsupported("this interface"))
}

pub(super) fn interface(object: Option<Object>) -> Value {
    Value::Interface(object.map(InterfaceRef::new))
}

/// Turns a `Variant` into one of COM.
pub(super) fn to_ole(variant: &Variant) -> Result<ole::Value, vm::Error> {
    let object = |object: &Option<InterfaceRef>| {
        object
            .as_ref()
            .map(|object| object_of(object).cloned())
            .transpose()
    };
    Ok(match variant {
        Variant::Empty => ole::Value::Empty,
        Variant::Null => ole::Value::Null,
        Variant::SmallInt(value) => ole::Value::SmallInt(*value),
        Variant::Integer(value) => ole::Value::Integer(*value),
        Variant::Single(value) => ole::Value::Single(*value),
        Variant::Double(value) => ole::Value::Double(*value),
        Variant::Currency(value) => ole::Value::Currency(*value),
        Variant::Date(value) => ole::Value::Date(*value),
        Variant::OleStr(text) | Variant::UnicodeString(text) => ole::Value::Text(text.to_vec()),
        Variant::AnsiString(text) => ole::Value::Text(setup_win::system::ansi_to_wide(text)),
        Variant::Dispatch(value) => ole::Value::Dispatch(object(value)?),
        Variant::Error(value) => ole::Value::Error(*value),
        Variant::Boolean(value) => ole::Value::Boolean(*value),
        Variant::Unknown(value) => ole::Value::Unknown(object(value)?),
        Variant::ShortInt(value) => ole::Value::ShortInt(*value),
        Variant::Byte(value) => ole::Value::Byte(*value),
        Variant::Word(value) => ole::Value::Word(*value),
        Variant::LongWord(value) => ole::Value::LongWord(*value),
        Variant::Int64(value) => ole::Value::Int64(*value),
        Variant::UInt64(value) => ole::Value::UInt64(*value),
        Variant::Array(array) => {
            let items: Result<_, _> = array.items().iter().map(to_ole).collect();
            ole::Value::Array(array.low(), items?)
        }
    })
}

/// Turns a value of COM into a `Variant`.
pub(super) fn from_ole(value: ole::Value) -> Variant {
    let interface = |object: Option<Object>| object.map(InterfaceRef::new);
    match value {
        ole::Value::Empty => Variant::Empty,
        ole::Value::Null => Variant::Null,
        ole::Value::SmallInt(value) => Variant::SmallInt(value),
        ole::Value::Integer(value) => Variant::Integer(value),
        ole::Value::Single(value) => Variant::Single(value),
        ole::Value::Double(value) => Variant::Double(value),
        ole::Value::Currency(value) => Variant::Currency(value),
        ole::Value::Date(value) => Variant::Date(value),
        ole::Value::Text(text) => Variant::OleStr(Rc::new(text)),
        ole::Value::Dispatch(object) => Variant::Dispatch(interface(object)),
        ole::Value::Error(value) => Variant::Error(value),
        ole::Value::Boolean(value) => Variant::Boolean(value),
        ole::Value::Unknown(object) => Variant::Unknown(interface(object)),
        ole::Value::ShortInt(value) => Variant::ShortInt(value),
        ole::Value::Byte(value) => Variant::Byte(value),
        ole::Value::Word(value) => Variant::Word(value),
        ole::Value::LongWord(value) => Variant::LongWord(value),
        ole::Value::Int64(value) => Variant::Int64(value),
        ole::Value::UInt64(value) => Variant::UInt64(value),
        ole::Value::Array(low, items) => {
            let items = items.into_iter().map(from_ole).collect();
            vm::VariantArray::new(low, items).map_or(Variant::Empty, Variant::Array)
        }
    }
}

/// Something at an address that has to be let go of.
enum Held {
    Text(*mut u8),
    Variant(*mut u8),
    Interface(*mut u8),
}

/// An array of the script, and its copy.
struct Shared {
    elements: Elements,
    ty: TypeId,
    address: *mut u8,
}

/// The memory for a call.
pub(super) struct Memory<'p> {
    pub(super) types: Types<'p>,
    buffers: Vec<Box<[u64]>>,
    held: Vec<Held>,
    shared: Vec<Shared>,
    /// Whether what is written belongs to someone else, who lets go of it.
    gives_away: bool,
}

impl Drop for Memory<'_> {
    fn drop(&mut self) {
        for held in &self.held {
            // SAFETY: the places are in the buffers, and have what was put there or what a function put there instead.
            unsafe {
                match held {
                    Held::Text(place) => ole::free_text(place.cast::<*mut u16>().read_unaligned()),
                    Held::Variant(place) => ole::clear(*place),
                    Held::Interface(place) => {
                        drop(Object::from_raw(
                            place.cast::<*mut std::ffi::c_void>().read_unaligned(),
                        ));
                    }
                }
            }
        }
    }
}

impl<'p> Memory<'p> {
    pub(super) fn new(types: Types<'p>) -> Self {
        Self {
            types,
            buffers: Vec::new(),
            held: Vec::new(),
            shared: Vec::new(),
            gives_away: false,
        }
    }

    /// For values that go to the program that called the script.
    pub(super) fn giving_away(types: Types<'p>) -> Self {
        let mut memory = Self::new(types);
        memory.gives_away = true;
        memory
    }

    /// Room for so many bytes, which are 0. It lives as long as this.
    pub(super) fn room(&mut self, size: usize) -> *mut u8 {
        let mut buffer = vec![0_u64; size.div_ceil(8).max(1)].into_boxed_slice();
        let address = buffer.as_mut_ptr().cast();
        self.buffers.push(buffer);
        address
    }

    fn hold(&mut self, held: Held) {
        if !self.gives_away {
            self.held.push(held);
        }
    }

    /// Copies an array of the script. Its length is before it, as Delphi has it.
    fn share(&mut self, elements: &Elements, ty: TypeId) -> Result<*mut u8, vm::Error> {
        const HEADER: usize = 16;
        let size = self.types.size(ty);
        let items = elements.borrow().clone();
        let start = self.room(HEADER + items.len() * size);
        if self.gives_away {
            // Whoever gets the array uses it after this.
            std::mem::forget(self.buffers.pop());
        }
        // SAFETY: there is room for the header and the elements.
        unsafe {
            // A reference count below 0 is for arrays that nobody frees.
            start.add(4).cast::<i32>().write(-1);
            start.add(8).cast::<i64>().write(items.len() as i64);
            let address = start.add(HEADER);
            self.shared.push(Shared {
                elements: elements.clone(),
                ty,
                address,
            });
            for (index, item) in items.iter().enumerate() {
                self.write(ty, item, address.add(index * size))?;
            }
            Ok(address)
        }
    }

    /// Writes a value.
    ///
    /// # Safety
    /// There must be room for it at the address, where nothing is that someone has to let go of.
    pub(super) unsafe fn write(
        &mut self,
        ty: TypeId,
        value: &Value,
        to: *mut u8,
    ) -> Result<(), vm::Error> {
        let types = self.types;
        let integer = value.as_int().unwrap_or_default();
        let real = value.as_real().unwrap_or_default();
        // SAFETY: as the caller says.
        unsafe {
            let write = |address: *const u8| to.cast::<*const u8>().write_unaligned(address);
            match types.0[ty as usize] {
                Type::Single => to.cast::<f32>().write_unaligned(real as f32),
                Type::Double | Type::Extended => to.cast::<f64>().write_unaligned(real),
                Type::Currency => {
                    if let Value::Currency(value) = value {
                        to.cast::<i64>().write_unaligned(*value);
                    }
                }
                Type::AnsiString | Type::PChar => {
                    if let Value::Ansi(text) = value {
                        if self.gives_away {
                            std::mem::forget(text.clone());
                        }
                        write(ansi_address(text));
                    }
                }
                Type::UnicodeString => {
                    if let Value::Wide(text) = value {
                        if self.gives_away {
                            std::mem::forget(text.clone());
                        }
                        write(wide_address(text).cast());
                    }
                }
                Type::WideString => {
                    if let Value::Wide(text) = value {
                        write(ole::new_text(text).cast());
                        self.hold(Held::Text(to));
                    }
                }
                Type::Variant => {
                    if let Value::Variant(variant) = value {
                        to_ole(variant)?.store(to);
                        self.hold(Held::Variant(to));
                    }
                }
                Type::Interface { .. } => {
                    if let Value::Interface(interface) = value {
                        if let Some(interface) = interface {
                            write(object_of(interface)?.clone().into_raw().cast());
                        }
                        self.hold(Held::Interface(to));
                    }
                }
                Type::Array(elem) => {
                    if let Value::Array(Some(elements)) = value {
                        write(self.share(elements, elem)?);
                    }
                }
                Type::Class(_) => {
                    let object = value.as_object().unwrap_or_default();
                    to.cast::<u64>().write_unaligned(object.0);
                }
                Type::Record(ref fields) => {
                    let items = value.items().unwrap_or_default();
                    let mut offset = 0;
                    for (&field, item) in fields.iter().zip(&items) {
                        self.write(field, item, to.add(offset))?;
                        offset += types.size(field);
                    }
                }
                Type::StaticArray { elem, .. } => {
                    let items = value.items().unwrap_or_default();
                    let size = types.size(elem);
                    for (index, item) in items.iter().enumerate() {
                        self.write(elem, item, to.add(index * size))?;
                    }
                }
                Type::Set { .. } => {
                    if let Value::Set(bytes) = value {
                        let length = bytes.len().min(types.size(ty));
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, length);
                    }
                }
                // Only scripts know what the number means. It comes back unread.
                Type::ProcPtr => match value {
                    Value::Proc(ProcRef::Script(number)) => {
                        to.cast::<u32>().write_unaligned(*number);
                    }
                    Value::Proc(ProcRef::Nil) | Value::None => {}
                    _ => return Err(unsupported("a procedure of Setup within another value")),
                },
                Type::Any => return Err(unsupported("\"array of const\"")),
                _ => {
                    let bytes = integer.to_le_bytes();
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, types.size(ty));
                }
            }
        }
        Ok(())
    }

    /// Reads a value. `old` is what was written there, whose texts stay the same when their address does.
    ///
    /// # Safety
    /// There must be a valid value of the type at the address.
    pub(super) unsafe fn read(
        &self,
        ty: TypeId,
        old: &Value,
        from: *const u8,
    ) -> Result<Value, vm::Error> {
        let types = self.types;
        // SAFETY: as the caller says.
        unsafe {
            let address = || from.cast::<*mut u8>().read_unaligned();
            Ok(match types.get(ty) {
                Type::U8 | Type::Boolean | Type::AnsiChar => from.read().into(),
                Type::S8 => from.cast::<i8>().read().into(),
                Type::U16 | Type::WideChar => from.cast::<u16>().read_unaligned().into(),
                Type::S16 => from.cast::<i16>().read_unaligned().into(),
                Type::U32 => from.cast::<u32>().read_unaligned().into(),
                Type::S32 => from.cast::<i32>().read_unaligned().into(),
                Type::S64 | Type::U64 => from.cast::<i64>().read_unaligned().into(),
                Type::Single => Value::Real(from.cast::<f32>().read_unaligned().into()),
                Type::Double | Type::Extended => Value::Real(from.cast::<f64>().read_unaligned()),
                Type::Currency => Value::Currency(from.cast::<i64>().read_unaligned()),
                Type::AnsiString => match (address(), old) {
                    (address, _) if address.is_null() => Value::ansi(Vec::new()),
                    (address, Value::Ansi(text)) if address == ansi_address(text) => old.clone(),
                    (address, _) => Value::ansi(
                        std::slice::from_raw_parts(address, length_before(address)).to_vec(),
                    ),
                },
                Type::PChar => match address() {
                    address if address.is_null() => Value::ansi(Vec::new()),
                    address => {
                        Value::ansi(std::ffi::CStr::from_ptr(address.cast()).to_bytes().to_vec())
                    }
                },
                Type::UnicodeString => match (address().cast::<u16>(), old) {
                    (address, _) if address.is_null() => Value::string(""),
                    (address, Value::Wide(text)) if address == wide_address(text) => old.clone(),
                    (address, _) => {
                        let length = length_before(address.cast());
                        Value::Wide(Rc::new(
                            (0..length)
                                .map(|at| address.add(at).read_unaligned())
                                .collect(),
                        ))
                    }
                },
                Type::WideString => Value::Wide(Rc::new(ole::text(address().cast()))),
                Type::Variant => Value::Variant(from_ole(ole::Value::load(from))),
                Type::Interface { .. } => interface(Object::from_borrowed(address().cast())),
                Type::Array(elem) => self.read_array(*elem, address())?,
                Type::Class(_) => Value::Object(ObjectRef(from.cast::<u64>().read_unaligned())),
                Type::Record(fields) => {
                    let old = old.items().unwrap_or_default();
                    let mut offset = 0;
                    let mut items = Vec::new();
                    for (index, &field) in fields.iter().enumerate() {
                        let old = old.get(index).unwrap_or(&Value::None);
                        items.push(self.read(field, old, from.add(offset))?);
                        offset += types.size(field);
                    }
                    Value::record(items)
                }
                Type::StaticArray { elem, len, .. } => {
                    let old = old.items().unwrap_or_default();
                    let size = types.size(*elem);
                    let items: Result<_, _> = (0..*len as usize)
                        .map(|index| {
                            let old = old.get(index).unwrap_or(&Value::None);
                            self.read(*elem, old, from.add(index * size))
                        })
                        .collect();
                    Value::StaticArray(Rc::new(items?))
                }
                Type::Set { .. } => {
                    let bytes = std::slice::from_raw_parts(from, types.size(ty));
                    Value::Set(Rc::new(bytes.to_vec()))
                }
                Type::ProcPtr => old.clone(),
                Type::Any => return Err(unsupported("\"array of const\"")),
            })
        }
    }

    /// Reads a dynamic array.
    unsafe fn read_array(&self, elem: TypeId, address: *mut u8) -> Result<Value, vm::Error> {
        if address.is_null() {
            return Ok(Value::array(Vec::new()));
        }
        if let Some(shared) = self.shared.iter().find(|shared| shared.address == address) {
            return Ok(Value::Array(Some(shared.elements.clone())));
        }
        let size = self.types.size(elem);
        // SAFETY: the address is that of an array of Delphi, which has its length before it.
        unsafe {
            let length = address.sub(8).cast::<i64>().read_unaligned();
            let items: Result<_, _> = (0..usize::try_from(length).unwrap_or_default())
                .map(|index| self.read(elem, &Value::None, address.add(index * size)))
                .collect();
            Ok(Value::array(items?))
        }
    }

    /// Puts what a function changed in arrays into those of the script.
    fn update_arrays(&self) -> Result<(), vm::Error> {
        for shared in &self.shared {
            let size = self.types.size(shared.ty);
            let old = shared.elements.borrow().clone();
            for (index, old) in old.iter().enumerate() {
                // SAFETY: the copy has as many elements.
                let new = unsafe { self.read(shared.ty, old, shared.address.add(index * size))? };
                if let Some(element) = shared.elements.borrow_mut().get_mut(index) {
                    *element = new;
                }
            }
        }
        Ok(())
    }
}

/// What to call, and how.
pub(super) struct Target<'a> {
    pub(super) function: Function,
    /// The object, for methods.
    pub(super) object: Option<u64>,
    pub(super) params: &'a [Param],
    pub(super) result: Option<TypeId>,
    /// Whether the convention is one of C.
    pub(super) is_c: bool,
    /// Whether the function returns whether it succeeded, and the result goes to an address after the parameters.
    pub(super) safecall: bool,
}

/// Makes the function for a procedure pointer.
pub(super) type Bind<'a> = &'a mut dyn FnMut(ProcRef) -> Result<[u64; 2], vm::Error>;

/// Calls a function of another program. Returns its result, and the last error of Windows after it.
///
/// # Safety
/// The function must have these parameters.
pub(super) unsafe fn call(
    types: Types<'_>,
    target: &Target<'_>,
    args: &mut [Value],
    bind: Bind<'_>,
) -> Result<(Option<Value>, Code), vm::Error> {
    let mut memory = Memory::new(types);
    let mut places: Vec<u64> = target.object.into_iter().collect();
    // Results of managed types start empty, and are let go of after the call.
    let result_place = match target.result {
        Some(ty) if target.safecall || types.returns_by_address(ty) => {
            let room = memory.room(types.size(ty));
            hold_all(&mut memory, ty, room);
            Some(room)
        }
        _ => None,
    };
    if let Some(place) = result_place.filter(|_| !target.safecall) {
        places.push(place as u64);
    }
    let mut references = Vec::new();
    for (index, (param, value)) in target.params.iter().zip(args.iter()).enumerate() {
        let ty = param.ty;
        if let (Value::Proc(proc), Mode::In) = (value, param.mode) {
            let method = bind(*proc)?;
            let room = memory.room(16);
            // SAFETY: there is room for two addresses.
            unsafe { room.cast::<[u64; 2]>().write(method) };
            places.push(room as u64);
            continue;
        }
        let room = memory.room(types.size(ty));
        // SAFETY: there is room for the value.
        unsafe { memory.write(ty, value, room)? };
        if param.mode != Mode::In {
            references.push((index, ty, room));
            places.push(room as u64);
            continue;
        }
        places.push(match types.kind(ty, target.is_c) {
            Kind::Address => room as u64,
            // SAFETY: the room has at least 8 bytes, and those after the value are 0.
            _ => unsafe { room.cast::<u64>().read() },
        });
    }
    if let Some(place) = result_place.filter(|_| target.safecall) {
        places.push(place as u64);
    }
    // As in the original, registers without an argument are 0.
    places.resize(places.len().max(4), 0);
    // SAFETY: the function takes these arguments, as the caller says.
    let returned = unsafe { library::call(target.function, &places) };
    let error = Code::last();
    if target.safecall {
        super::ole::check(returned.integer as i32)?;
    }
    memory.update_arrays()?;
    for (index, ty, room) in references {
        // SAFETY: the function leaves valid values.
        args[index] = unsafe { memory.read(ty, &args[index], room)? };
    }
    let result = match (target.result, result_place) {
        (None, _) => None,
        // SAFETY: the function has set the result.
        (Some(ty), Some(place)) => Some(unsafe { memory.read(ty, &Value::None, place)? }),
        (Some(ty), None) => Some(from_registers(&memory, ty, returned)?),
    };
    Ok((result, error))
}

/// Remembers which parts of an empty value have to be let go of after a function has set them.
fn hold_all(memory: &mut Memory<'_>, ty: TypeId, place: *mut u8) {
    let types = memory.types;
    match types.0[ty as usize] {
        Type::WideString => memory.hold(Held::Text(place)),
        Type::Variant => memory.hold(Held::Variant(place)),
        Type::Interface { .. } => memory.hold(Held::Interface(place)),
        Type::Record(ref fields) => {
            let mut offset = 0;
            for &field in fields {
                hold_all(memory, field, place.wrapping_add(offset));
                offset += types.size(field);
            }
        }
        Type::StaticArray { elem, len, .. } => {
            for index in 0..len as usize {
                hold_all(memory, elem, place.wrapping_add(index * types.size(elem)));
            }
        }
        _ => {}
    }
}

fn from_registers(memory: &Memory<'_>, ty: TypeId, returned: Returned) -> Result<Value, vm::Error> {
    let place = match memory.types.get(ty) {
        Type::Single | Type::Double | Type::Extended => returned.real,
        Type::ProcPtr | Type::Any => return Err(unsupported("a result of this type")),
        _ => returned.integer,
    };
    // SAFETY: types that are larger than a register are returned at an address.
    unsafe { memory.read(ty, &Value::None, (&raw const place).cast()) }
}
