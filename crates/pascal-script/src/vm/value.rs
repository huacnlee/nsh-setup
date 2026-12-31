//! The values of a running script.

use std::{any::Any, cell::RefCell, fmt, rc::Rc};

use crate::{
    base::BaseType,
    text::{ansi_to_wide, narrow, wide},
};

/// The elements of a dynamic array. Variables share them until `SetArrayLength`.
pub type Elements = Rc<RefCell<Vec<Value>>>;

/// A value of a script.
///
/// The type is known from the program, so that all integers, enumerations,
/// Booleans and characters are one kind here.
#[derive(Clone, Debug, Default)]
pub enum Value {
    /// No value.
    #[default]
    None,
    /// An integer, a Boolean (0 or 1), an enumeration or a character. A UInt64
    /// has the same bits.
    Int(i64),
    /// `Single`, `Double` and `Extended`.
    Real(f64),
    /// `Currency`, in units of 1/10000.
    Currency(i64),
    /// `AnsiString`.
    Ansi(Rc<Vec<u8>>),
    /// `String` and `WideString`, in units of UTF-16.
    Wide(Rc<Vec<u16>>),
    /// `Variant`.
    Variant(Variant),
    /// The fields of a record.
    Record(Rc<Vec<Value>>),
    /// The elements of an array of a fixed size.
    StaticArray(Rc<Vec<Value>>),
    /// The elements of a dynamic array, or `None` if it is empty.
    Array(Option<Elements>),
    /// A set, with one bit for each member.
    Set(Rc<Vec<u8>>),
    /// A procedure pointer.
    Proc(ProcRef),
    /// An object of the host.
    Object(ObjectRef),
    /// An interface of the host, or `None` for nil.
    Interface(Option<InterfaceRef>),
    /// An element of `array of const`: a value with its type.
    Any(Rc<AnyValue>),
    /// A reference to a variable.
    Ref(Box<Place>),
}

/// A value which knows its type.
#[derive(Clone, Debug)]
pub struct AnyValue {
    /// The kind of the type.
    pub base: BaseType,
    /// The value.
    pub value: Value,
}

/// An object of the host. 0 is nil.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ObjectRef(pub u64);

impl ObjectRef {
    /// No object.
    pub const NIL: ObjectRef = ObjectRef(0);

    /// Whether this is no object.
    pub fn is_nil(self) -> bool {
        self == Self::NIL
    }
}

/// An interface of the host. The host puts into it whatever it needs, and drops
/// its reference to the real interface when the last copy goes.
#[derive(Clone)]
pub struct InterfaceRef(pub Rc<dyn Any>);

impl InterfaceRef {
    /// An interface for an object of the host.
    pub fn new(object: impl Any) -> Self {
        InterfaceRef(Rc::new(object))
    }

    /// The object of the host if it has this type.
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl PartialEq for InterfaceRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for InterfaceRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "InterfaceRef({:p})", self.0)
    }
}

/// A procedure pointer, such as an event handler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProcRef {
    /// None.
    #[default]
    Nil,
    /// A procedure of the script, by its number.
    Script(u32),
    /// A procedure of the host, by a number which the host chose.
    Host(u64),
}

/// Where a variable is.
#[derive(Clone, Debug)]
pub struct Place {
    pub(crate) root: Root,
    /// The fields and elements within the variable.
    pub(crate) path: Vec<u32>,
}

#[derive(Clone, Debug)]
pub(crate) enum Root {
    Global(u32),
    Stack(usize),
    Element(Elements, u32),
}

/// The value of a `Variant`.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs)]
pub enum Variant {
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
    /// A `WideString`, as COM has them.
    OleStr(Rc<Vec<u16>>),
    Dispatch(Option<InterfaceRef>),
    Error(i32),
    Boolean(bool),
    Unknown(Option<InterfaceRef>),
    ShortInt(i8),
    Byte(u8),
    Word(u16),
    LongWord(u32),
    Int64(i64),
    UInt64(u64),
    AnsiString(Rc<Vec<u8>>),
    UnicodeString(Rc<Vec<u16>>),
    Array(VariantArray),
}

/// The most arrays within arrays, so that nothing runs out of stack.
const MAX_NESTING: u32 = 256;

/// An array in a `Variant`. It has one dimension.
#[derive(Clone, Debug)]
pub struct VariantArray {
    pub(crate) low: i32,
    pub(crate) items: Rc<Vec<Variant>>,
    nesting: u32,
}

impl VariantArray {
    /// An array whose first index is `low`. `None` if arrays lie too deep within
    /// each other.
    pub fn new(low: i32, items: Vec<Variant>) -> Option<Self> {
        let nesting = 1 + items.iter().map(Variant::nesting).max().unwrap_or(0);
        (nesting <= MAX_NESTING).then(|| VariantArray {
            low,
            items: Rc::new(items),
            nesting,
        })
    }

    /// The first index.
    pub fn low(&self) -> i32 {
        self.low
    }

    /// The elements.
    pub fn items(&self) -> &[Variant] {
        &self.items
    }

    /// Replaces an element. False if there is none or the value lies too deep.
    pub(crate) fn set(&mut self, index: usize, value: Variant) -> bool {
        let nesting = self.nesting.max(1 + value.nesting());
        if nesting > MAX_NESTING || index >= self.items.len() {
            return false;
        }
        Rc::make_mut(&mut self.items)[index] = value;
        self.nesting = nesting;
        true
    }
}

impl Variant {
    fn nesting(&self) -> u32 {
        match self {
            Variant::Array(a) => a.nesting,
            _ => 0,
        }
    }

    /// `VarType`.
    pub fn var_type(&self) -> u16 {
        match self {
            Variant::Empty => 0,
            Variant::Null => 1,
            Variant::SmallInt(_) => 2,
            Variant::Integer(_) => 3,
            Variant::Single(_) => 4,
            Variant::Double(_) => 5,
            Variant::Currency(_) => 6,
            Variant::Date(_) => 7,
            Variant::OleStr(_) => 8,
            Variant::Dispatch(_) => 9,
            Variant::Error(_) => 0xA,
            Variant::Boolean(_) => 0xB,
            Variant::Unknown(_) => 0xD,
            Variant::ShortInt(_) => 0x10,
            Variant::Byte(_) => 0x11,
            Variant::Word(_) => 0x12,
            Variant::LongWord(_) => 0x13,
            Variant::Int64(_) => 0x14,
            Variant::UInt64(_) => 0x15,
            Variant::AnsiString(_) => 0x100,
            Variant::UnicodeString(_) => 0x102,
            Variant::Array(_) => 0x200C,
        }
    }
}

impl Value {
    /// A `String`.
    pub fn string(s: &str) -> Self {
        Value::Wide(Rc::new(wide(s)))
    }

    /// An `AnsiString`.
    pub fn ansi(s: impl Into<Vec<u8>>) -> Self {
        Value::Ansi(Rc::new(s.into()))
    }

    /// A dynamic array.
    pub fn array(items: Vec<Value>) -> Self {
        Value::Array((!items.is_empty()).then(|| Rc::new(RefCell::new(items))))
    }

    /// A record.
    pub fn record(fields: Vec<Value>) -> Self {
        Value::Record(Rc::new(fields))
    }

    /// The integer, or `None` if it is something else.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Any(a) => a.value.as_int(),
            _ => None,
        }
    }

    /// The Boolean, or `None` if it is something else.
    pub fn as_bool(&self) -> Option<bool> {
        self.as_int().map(|v| v != 0)
    }

    /// The number, or `None` if it is something else.
    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Int(v) => Some(*v as f64),
            Value::Real(v) => Some(*v),
            Value::Currency(v) => Some(*v as f64 / 10000.0),
            Value::Any(a) => a.value.as_real(),
            _ => None,
        }
    }

    /// The text of a string of either kind, also in a Variant, or `None` if it is something else.
    /// Bytes are read in code page 1252.
    pub fn as_string(&self) -> Option<String> {
        match self {
            Value::Ansi(s) => Some(narrow(&ansi_to_wide(s))),
            Value::Wide(s) => Some(narrow(s)),
            Value::Any(a) => a.value.as_string(),
            Value::Variant(Variant::AnsiString(s)) => Some(narrow(&ansi_to_wide(s))),
            Value::Variant(Variant::OleStr(s) | Variant::UnicodeString(s)) => Some(narrow(s)),
            _ => None,
        }
    }

    /// The object, or `None` if it is something else.
    pub fn as_object(&self) -> Option<ObjectRef> {
        match self {
            Value::Object(o) => Some(*o),
            Value::Any(a) => a.value.as_object(),
            _ => None,
        }
    }

    /// A copy of the elements of an array of either kind, or of the fields of a
    /// record.
    pub fn items(&self) -> Option<Vec<Value>> {
        match self {
            Value::Array(None) => Some(vec![]),
            Value::Array(Some(a)) => Some(a.borrow().clone()),
            Value::Record(v) | Value::StaticArray(v) => Some(v.to_vec()),
            _ => None,
        }
    }
}

macro_rules! from_int {
    ($($t:ty)*) => { $(
        impl From<$t> for Value {
            fn from(v: $t) -> Self { Value::Int(v as i64) }
        }
    )* };
}
from_int!(bool u8 i8 u16 i16 u32 i32 i64 u64);

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Real(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::string(v)
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::string(&v)
    }
}

impl From<Variant> for Value {
    fn from(v: Variant) -> Self {
        Value::Variant(v)
    }
}

impl From<ObjectRef> for Value {
    fn from(v: ObjectRef) -> Self {
        Value::Object(v)
    }
}

impl From<ProcRef> for Value {
    fn from(v: ProcRef) -> Self {
        Value::Proc(v)
    }
}
