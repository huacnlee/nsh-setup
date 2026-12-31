// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Objects of COM, and the values that they take.

use std::{ffi::c_void, ptr::null_mut};

use windows_sys::{
    Win32::{
        Foundation::{SysAllocStringLen, SysFreeString, SysStringLen},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CLSIDFromProgID, CLSIDFromString,
                CoCreateInstance, DISPPARAMS, EXCEPINFO, SAFEARRAY, SAFEARRAYBOUND,
            },
            Ole::{
                GetActiveObject, SafeArrayCreate, SafeArrayGetDim, SafeArrayGetElement,
                SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayGetVartype, SafeArrayPutElement,
            },
            Variant::{
                VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_BYREF, VT_CY, VT_DATE, VT_DECIMAL,
                VT_DISPATCH, VT_EMPTY, VT_ERROR, VT_I1, VT_I2, VT_I4, VT_I8, VT_INT, VT_NULL,
                VT_R4, VT_R8, VT_UI1, VT_UI2, VT_UI4, VT_UI8, VT_UINT, VT_UNKNOWN, VT_VARIANT,
                VariantChangeType, VariantClear, VariantCopyInd,
            },
        },
    },
    core::GUID,
};

use crate::{
    error::Code,
    library::{self, Function},
    text::{from_pointer, wide_zero},
};

const IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IDISPATCH: GUID = GUID::from_u128(0x00020400_0000_0000_c000_000000000046);
static NULL: GUID = GUID::from_u128(0);
/// `LOCALE_SYSTEM_DEFAULT`
const LOCALE: u32 = 0x800;

/// The result of a function of COM that failed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Failure(pub i32);

impl Failure {
    /// Turns the result of a function of COM into a `Result`.
    pub fn check(result: i32) -> Result<(), Self> {
        match result {
            0.. => Ok(()),
            result => Err(Self(result)),
        }
    }

    /// What Windows says about it, or its number.
    pub fn describe(self) -> String {
        let text = Code(self.0 as u32).describe();
        match text.is_empty() {
            true => format!("OLE error {:08X}", self.0),
            false => text,
        }
    }
}

fn guid(bytes: &[u8; 16]) -> GUID {
    let mut parts = [0; 8];
    parts.copy_from_slice(&bytes[8..]);
    GUID {
        data1: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        data2: u16::from_le_bytes([bytes[4], bytes[5]]),
        data3: u16::from_le_bytes([bytes[6], bytes[7]]),
        data4: parts,
    }
}

/// The bytes of an identifier, as they lie in memory.
pub fn guid_bytes(text: &str) -> Result<[u8; 16], Failure> {
    let mut found = NULL;
    // SAFETY: the text ends with a zero.
    Failure::check(unsafe { CLSIDFromString(wide_zero(text).as_ptr(), &raw mut found) })?;
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&found.data1.to_le_bytes());
    bytes[4..6].copy_from_slice(&found.data2.to_le_bytes());
    bytes[6..8].copy_from_slice(&found.data3.to_le_bytes());
    bytes[8..].copy_from_slice(&found.data4);
    Ok(bytes)
}

/// Any interface of an object, with a reference that is released at the end.
#[derive(Debug)]
pub struct Object(*mut c_void);

impl Clone for Object {
    fn clone(&self) -> Self {
        // SAFETY: the object is alive. The second method adds a reference.
        unsafe { library::call(Function::method(self.0, 1), &[self.0 as u64]) };
        Self(self.0)
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: the object is alive until here. The third method releases it.
        unsafe { library::call(Function::method(self.0, 2), &[self.0 as u64]) };
    }
}

impl Object {
    /// Takes over a reference. Returns `None` for no address.
    ///
    /// # Safety
    /// The address must be that of an interface.
    pub unsafe fn from_raw(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }

    /// Adds a reference to an interface that belongs to someone else.
    ///
    /// # Safety
    /// The address must be that of an interface.
    pub unsafe fn from_borrowed(raw: *mut c_void) -> Option<Self> {
        let object = (!raw.is_null()).then(|| std::mem::ManuallyDrop::new(Self(raw)))?;
        Some(Self::clone(&object))
    }

    /// The address of the interface.
    pub fn as_raw(&self) -> *mut c_void {
        self.0
    }

    /// Gives the reference away.
    pub fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).0
    }

    /// Asks for another interface of the object.
    pub fn query(&self, interface: &[u8; 16]) -> Option<Self> {
        self.query_guid(&guid(interface)).ok()
    }

    fn query_guid(&self, interface: &GUID) -> Result<Self, Failure> {
        let mut found = null_mut::<c_void>();
        // SAFETY: the first method is `QueryInterface`, and the pointers live until it returns.
        let result = unsafe {
            library::call(
                Function::method(self.0, 0),
                &[
                    self.0 as u64,
                    &raw const *interface as u64,
                    &raw mut found as u64,
                ],
            )
        };
        Failure::check(result.integer as i32)?;
        // SAFETY: the function has succeeded.
        unsafe { Self::from_raw(found) }.ok_or(Failure(E_POINTER))
    }

    /// Creates an object of a class.
    pub fn create(class: &[u8; 16]) -> Result<Self, Failure> {
        Self::create_as(&guid(class), &IUNKNOWN)
    }

    fn create_as(class: &GUID, interface: &GUID) -> Result<Self, Failure> {
        let mut object = null_mut();
        // SAFETY: the pointers live until the function returns.
        unsafe {
            Failure::check(CoCreateInstance(
                class,
                null_mut(),
                CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
                interface,
                &raw mut object,
            ))?;
            Self::from_raw(object).ok_or(Failure(E_POINTER))
        }
    }

    /// Creates an object by the name of its class, for calls by name.
    pub fn create_by_name(class: &str) -> Result<Self, Failure> {
        Self::create_as(&class_by_name(class)?, &IDISPATCH)
    }

    /// Finds an object that a running program offers.
    pub fn active(class: &str) -> Result<Self, Failure> {
        let class = class_by_name(class)?;
        let mut object = null_mut();
        // SAFETY: the pointers live until the function returns.
        let object = unsafe {
            Failure::check(GetActiveObject(
                &raw const class,
                null_mut(),
                &raw mut object,
            ))?;
            Self::from_raw(object).ok_or(Failure(E_POINTER))?
        };
        object.query_guid(&IDISPATCH)
    }

    /// Calls a method or property by its name. No name means the default member.
    pub fn invoke(&self, name: &str, put: bool, arguments: &[Value]) -> Result<Value, InvokeError> {
        const PROPERTY_PUT: i32 = -3;
        const DISPATCH_METHOD_OR_GET: u64 = 1 | 2;
        const DISPATCH_PUT: u64 = 4;
        const EXCEPTION: i32 = 0x8002_0009_u32 as i32;
        let method = |index, arguments: &[u64]| {
            // SAFETY: the object has the methods of `IDispatch`, and the caller passes what they take.
            let returned = unsafe { library::call(Function::method(self.0, index), arguments) };
            returned.integer as i32
        };
        let mut id = 0_i32;
        if !name.is_empty() {
            let name = wide_zero(name);
            let names = [name.as_ptr()];
            let result = method(
                5,
                &[
                    self.0 as u64,
                    &raw const NULL as u64,
                    names.as_ptr() as u64,
                    1,
                    LOCALE.into(),
                    &raw mut id as u64,
                ],
            );
            if result != 0 {
                return Err(InvokeError::UnknownMethod);
            }
        }
        // They go the other way round. Everything but texts goes by reference, as in the original.
        let mut owned: Vec<Raw> = arguments
            .iter()
            .rev()
            .map(|argument| {
                let mut raw = Raw::default();
                // SAFETY: the value is empty.
                unsafe { argument.store((&raw mut raw.0).cast()) };
                raw
            })
            .collect();
        let mut passed: Vec<VARIANT> = owned
            .iter_mut()
            .map(|raw| {
                // SAFETY: the type says which field counts.
                unsafe {
                    if raw.0.Anonymous.Anonymous.vt == VT_BSTR {
                        return raw.0;
                    }
                    let mut reference = VARIANT::default();
                    reference.Anonymous.Anonymous.vt = VT_VARIANT | VT_BYREF;
                    reference.Anonymous.Anonymous.Anonymous.pvarVal = &raw mut raw.0;
                    reference
                }
            })
            .collect();
        let mut put_id = PROPERTY_PUT;
        let parameters = DISPPARAMS {
            rgvarg: passed.as_mut_ptr(),
            rgdispidNamedArgs: if put { &raw mut put_id } else { null_mut() },
            cArgs: passed.len() as u32,
            cNamedArgs: put.into(),
        };
        let mut result = Raw::default();
        let mut info = EXCEPINFO::default();
        let mut wrong_argument = 0_u32;
        let status = method(
            6,
            &[
                self.0 as u64,
                id as i64 as u64,
                &raw const NULL as u64,
                LOCALE.into(),
                if put {
                    DISPATCH_PUT
                } else {
                    DISPATCH_METHOD_OR_GET
                },
                &raw const parameters as u64,
                &raw mut result.0 as u64,
                &raw mut info as u64,
                &raw mut wrong_argument as u64,
            ],
        );
        // SAFETY: the texts belong to this function now.
        let texts = unsafe {
            take_text(info.bstrHelpFile);
            (take_text(info.bstrSource), take_text(info.bstrDescription))
        };
        match Failure::check(status) {
            // SAFETY: the method has set the result.
            Ok(()) => Ok(unsafe { Value::load((&raw const result.0).cast()) }),
            Err(Failure(EXCEPTION)) => {
                let text = |text: Vec<u16>| String::from_utf16_lossy(&text);
                Err(InvokeError::Exception(format!(
                    "{}: {}",
                    text(texts.0),
                    text(texts.1)
                )))
            }
            Err(failure) => Err(InvokeError::Failed(failure)),
        }
    }
}

const E_POINTER: i32 = 0x8000_4003_u32 as i32;

fn class_by_name(name: &str) -> Result<GUID, Failure> {
    let mut class = NULL;
    // SAFETY: the text ends with a zero.
    Failure::check(unsafe { CLSIDFromProgID(wide_zero(name).as_ptr(), &raw mut class) })?;
    Ok(class)
}

/// Why a call by name failed.
#[derive(Clone, Debug)]
pub enum InvokeError {
    /// The object has no such member.
    UnknownMethod,
    /// The text that the object gave.
    Exception(String),
    /// Another failure.
    Failed(Failure),
}

/// The value of a `VARIANT`.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs, reason = "the names are those of the types in Delphi")]
pub enum Value {
    #[default]
    Empty,
    Null,
    SmallInt(i16),
    Integer(i32),
    Single(f32),
    Double(f64),
    /// In units of 1/10000.
    Currency(i64),
    Date(f64),
    Text(Vec<u16>),
    Dispatch(Option<Object>),
    Error(i32),
    Boolean(bool),
    Unknown(Option<Object>),
    ShortInt(i8),
    Byte(u8),
    Word(u16),
    LongWord(u32),
    Int64(i64),
    UInt64(u64),
    /// The first index, and the elements.
    Array(i32, Vec<Value>),
}

/// The size of a `VARIANT`.
pub const VALUE_SIZE: usize = size_of::<VARIANT>();

/// A `VARIANT` that is cleared at the end.
#[derive(Default)]
struct Raw(VARIANT);

impl Drop for Raw {
    fn drop(&mut self) {
        // SAFETY: the value is valid.
        unsafe { VariantClear(&raw mut self.0) };
    }
}

/// Empties the `VARIANT` at an address.
///
/// # Safety
/// There must be a valid one.
pub unsafe fn clear(place: *mut u8) {
    // SAFETY: as the caller says.
    unsafe { VariantClear(place.cast()) };
}

impl Value {
    /// Writes the value into an empty `VARIANT`, which then has to be cleared.
    ///
    /// # Safety
    /// There must be room for one at the address.
    pub unsafe fn store(&self, place: *mut u8) {
        let mut raw = VARIANT::default();
        // SAFETY: only fields that fit to the type are set.
        unsafe {
            let inner = &mut raw.Anonymous.Anonymous;
            let data = &mut inner.Anonymous;
            inner.vt = match self {
                Self::Empty => VT_EMPTY,
                Self::Null => VT_NULL,
                Self::SmallInt(value) => {
                    data.iVal = *value;
                    VT_I2
                }
                Self::Integer(value) => {
                    data.lVal = *value;
                    VT_I4
                }
                Self::Single(value) => {
                    data.fltVal = *value;
                    VT_R4
                }
                Self::Double(value) => {
                    data.dblVal = *value;
                    VT_R8
                }
                Self::Currency(value) => {
                    data.llVal = *value;
                    VT_CY
                }
                Self::Date(value) => {
                    data.dblVal = *value;
                    VT_DATE
                }
                Self::Text(text) => {
                    data.bstrVal = new_text(text);
                    VT_BSTR
                }
                Self::Dispatch(object) => {
                    data.pdispVal = object.clone().map_or(null_mut(), Object::into_raw);
                    VT_DISPATCH
                }
                Self::Error(value) => {
                    data.scode = *value;
                    VT_ERROR
                }
                Self::Boolean(value) => {
                    data.boolVal = if *value { -1 } else { 0 };
                    VT_BOOL
                }
                Self::Unknown(object) => {
                    data.punkVal = object.clone().map_or(null_mut(), Object::into_raw);
                    VT_UNKNOWN
                }
                Self::ShortInt(value) => {
                    data.cVal = *value;
                    VT_I1
                }
                Self::Byte(value) => {
                    data.bVal = *value;
                    VT_UI1
                }
                Self::Word(value) => {
                    data.uiVal = *value;
                    VT_UI2
                }
                Self::LongWord(value) => {
                    data.ulVal = *value;
                    VT_UI4
                }
                Self::Int64(value) => {
                    data.llVal = *value;
                    VT_I8
                }
                Self::UInt64(value) => {
                    data.ullVal = *value;
                    VT_UI8
                }
                Self::Array(low, items) => {
                    let bound = SAFEARRAYBOUND {
                        cElements: items.len() as u32,
                        lLbound: *low,
                    };
                    let array = SafeArrayCreate(VT_VARIANT, 1, &raw const bound);
                    for (index, item) in (*low..).zip(items) {
                        let mut element = Raw::default();
                        item.store((&raw mut element.0).cast());
                        SafeArrayPutElement(array, &raw const index, (&raw const element.0).cast());
                    }
                    data.parray = array;
                    VT_ARRAY | VT_VARIANT
                }
            };
            place.cast::<VARIANT>().write_unaligned(raw);
        }
    }

    /// Reads a `VARIANT`, which stays as it is.
    ///
    /// # Safety
    /// There must be a valid one at the address.
    pub unsafe fn load(place: *const u8) -> Self {
        let mut raw = Raw::default();
        // SAFETY: the copy has no references to other places. Its type says which field counts.
        unsafe {
            VariantCopyInd(&raw mut raw.0, place.cast());
            let inner = &raw.0.Anonymous.Anonymous;
            let data = &inner.Anonymous;
            match inner.vt {
                VT_NULL => Self::Null,
                VT_I2 => Self::SmallInt(data.iVal),
                VT_I4 | VT_INT => Self::Integer(data.lVal),
                VT_R4 => Self::Single(data.fltVal),
                VT_R8 => Self::Double(data.dblVal),
                VT_CY => Self::Currency(data.llVal),
                VT_DATE => Self::Date(data.dblVal),
                VT_BSTR => Self::Text(text(data.bstrVal)),
                VT_DISPATCH => Self::Dispatch(Object::from_borrowed(data.pdispVal)),
                VT_ERROR => Self::Error(data.scode),
                VT_BOOL => Self::Boolean(data.boolVal != 0),
                VT_UNKNOWN => Self::Unknown(Object::from_borrowed(data.punkVal)),
                VT_I1 => Self::ShortInt(data.cVal),
                VT_UI1 => Self::Byte(data.bVal),
                VT_UI2 => Self::Word(data.uiVal),
                VT_UI4 | VT_UINT => Self::LongWord(data.ulVal),
                VT_I8 => Self::Int64(data.llVal),
                VT_UI8 => Self::UInt64(data.ullVal),
                VT_DECIMAL => {
                    let mut double = Raw::default();
                    VariantChangeType(&raw mut double.0, &raw const raw.0, 0, VT_R8);
                    Self::Double(double.0.Anonymous.Anonymous.Anonymous.dblVal)
                }
                kind if kind & VT_ARRAY != 0 => load_array(data.parray),
                _ => Self::Empty,
            }
        }
    }
}

/// Reads an array. Those with more dimensions are empty, as scripts cannot use them.
unsafe fn load_array(array: *mut SAFEARRAY) -> Value {
    let (mut low, mut high, mut kind) = (0, -1, VT_EMPTY);
    // SAFETY: the array is valid, and there is room for any element.
    unsafe {
        if array.is_null() || SafeArrayGetDim(array) != 1 {
            return Value::Empty;
        }
        SafeArrayGetLBound(array, 1, &raw mut low);
        SafeArrayGetUBound(array, 1, &raw mut high);
        SafeArrayGetVartype(array, &raw mut kind);
        let items = (low..=high).map(|index| {
            let mut element = Raw::default();
            let place = &raw mut element.0;
            if kind == VT_VARIANT {
                SafeArrayGetElement(array, &raw const index, place.cast());
            } else {
                (*place).Anonymous.Anonymous.vt = kind;
                let data = &raw mut (*place).Anonymous.Anonymous.Anonymous;
                SafeArrayGetElement(array, &raw const index, data.cast());
            }
            Value::load(place.cast_const().cast())
        });
        Value::Array(low, items.collect())
    }
}

/// Makes a text of COM, which someone has to free. An empty one has no address.
pub fn new_text(text: &[u16]) -> *mut u16 {
    match text.is_empty() {
        true => null_mut(),
        // SAFETY: the text is as long as said.
        false => unsafe { SysAllocStringLen(text.as_ptr(), text.len() as u32).cast_mut() },
    }
}

/// Copies a text of COM.
///
/// # Safety
/// The address must be that of such a text, or null.
pub unsafe fn text(text: *const u16) -> Vec<u16> {
    match text.is_null() {
        true => Vec::new(),
        // SAFETY: the text is as long as Windows says.
        false => unsafe { std::slice::from_raw_parts(text, SysStringLen(text) as usize).to_vec() },
    }
}

/// Frees a text of COM.
///
/// # Safety
/// The address must be that of such a text, or null.
pub unsafe fn free_text(text: *mut u16) {
    // SAFETY: as the caller says.
    unsafe { SysFreeString(text) };
}

unsafe fn take_text(address: windows_sys::core::BSTR) -> Vec<u16> {
    // SAFETY: as the caller says.
    unsafe {
        let copy = text(address);
        SysFreeString(address);
        copy
    }
}

/// Copies a text of a function that ends with a zero.
///
/// # Safety
/// The address must be that of such a text, or null.
pub unsafe fn zero_text(text: *const u16) -> Vec<u16> {
    match text.is_null() {
        true => Vec::new(),
        // SAFETY: as the caller says.
        false => unsafe { from_pointer(text) },
    }
}
