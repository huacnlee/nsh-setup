//! The compiled form of a script: a versioned, compact byte format.
//!
//! The compiler makes a [`Program`] and writes it with [`Program::to_bytes`].
//! The installer reads it with [`Program::from_bytes`], which checks every
//! index and every jump, so that a damaged file is an error and never a panic.

use std::fmt;

use crate::{base::BaseType, builtins::Builtin};

const MAGIC: &[u8; 4] = b"PSBC";
/// The version of the format. A program of another version is refused.
pub const VERSION: u32 = 1;
/// The most values which one variable may hold in itself, counted through
/// records and static arrays.
const MAX_CELLS: u64 = 1 << 26;
const MAX_TYPE_DEPTH: u32 = 256;
const MAX_SET_BITS: u32 = 1 << 20;

/// The index of a type in a program.
pub type TypeId = u32;
/// The index of a procedure in a program.
pub type ProcId = u32;

/// A type at run time.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Type {
    U8,
    S8,
    U16,
    S16,
    U32,
    S32,
    S64,
    U64,
    /// `Boolean`: one byte, but a Boolean within a Variant.
    Boolean,
    Single,
    Double,
    Extended,
    Currency,
    AnsiString,
    PChar,
    AnsiChar,
    WideChar,
    WideString,
    UnicodeString,
    Variant,
    Record(Vec<TypeId>),
    Array(TypeId),
    StaticArray {
        elem: TypeId,
        start: i32,
        len: u32,
    },
    /// A set with this many possible members.
    Set {
        bits: u32,
    },
    /// A procedure of the script, or one of the host.
    ProcPtr,
    Class(String),
    Interface {
        name: String,
        guid: [u8; 16],
    },
    /// An element of `array of const`: a value which knows its own type.
    Any,
}

impl Type {
    /// The base type which the conversions go by.
    pub fn base(&self) -> BaseType {
        match self {
            Type::U8 | Type::Boolean => BaseType::U8,
            Type::S8 => BaseType::S8,
            Type::U16 => BaseType::U16,
            Type::S16 => BaseType::S16,
            Type::U32 => BaseType::U32,
            Type::S32 => BaseType::S32,
            Type::S64 => BaseType::S64,
            Type::U64 => BaseType::U64,
            Type::Single => BaseType::Single,
            Type::Double => BaseType::Double,
            Type::Extended => BaseType::Extended,
            Type::Currency => BaseType::Currency,
            Type::AnsiString => BaseType::String,
            Type::PChar => BaseType::PChar,
            Type::AnsiChar => BaseType::Char,
            Type::WideChar => BaseType::WideChar,
            Type::WideString => BaseType::WideString,
            Type::UnicodeString => BaseType::UnicodeString,
            Type::Variant => BaseType::Variant,
            Type::Record(_) => BaseType::Record,
            Type::Array(_) => BaseType::Array,
            Type::StaticArray { .. } => BaseType::StaticArray,
            Type::Set { .. } => BaseType::Set,
            Type::ProcPtr => BaseType::ProcPtr,
            Type::Class(_) => BaseType::Class,
            Type::Interface { .. } => BaseType::Interface,
            Type::Any => BaseType::Pointer,
        }
    }
}

/// The data of a constant. Which kind it is follows from its type.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs)]
pub enum ConstData {
    /// Integers, characters, and Currency in units of 1/10000.
    Int(i64),
    Real(f64),
    /// `AnsiString`, `PAnsiChar` and sets.
    Bytes(Vec<u8>),
    /// `WideString` and `UnicodeString`.
    Wide(Vec<u16>),
    /// The default value of the type: `nil`, or an empty Variant.
    Default,
    /// A procedure pointer.
    Proc(ProcId),
}

/// A constant with its type.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs)]
pub struct Const {
    pub ty: TypeId,
    pub data: ConstData,
}

/// The arithmetic operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    And,
    Or,
    Xor,
}

/// The comparing operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum CmpOp {
    Ge,
    Le,
    Gt,
    Lt,
    Ne,
    Eq,
    In,
}

const BIN_OPS: [BinOp; 10] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Mod,
    BinOp::Shl,
    BinOp::Shr,
    BinOp::And,
    BinOp::Or,
    BinOp::Xor,
];
const CMP_OPS: [CmpOp; 7] = [
    CmpOp::Ge,
    CmpOp::Le,
    CmpOp::Gt,
    CmpOp::Lt,
    CmpOp::Ne,
    CmpOp::Eq,
    CmpOp::In,
];

/// Where a jump goes: the index of an instruction.
pub type Target = u32;
/// A handler which a `try` does not have.
pub const NO_TARGET: Target = u32::MAX;

/// The instructions of the stack machine.
///
/// A slot is a local variable (0 and up) or a parameter (-1 is the first, -2
/// the second and so on). A slot may hold a reference: the instructions which
/// load and store then go through it, except for `SetSlot`.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs)]
pub enum Op {
    /// Pushes a constant.
    Const(u32),
    LoadSlot(i32),
    StoreSlot(i32),
    /// Pushes a reference to a slot.
    RefSlot(i32),
    /// Pops a value into the slot itself, over a reference it may hold.
    SetSlot(i32),
    LoadGlobal(u32),
    StoreGlobal(u32),
    RefGlobal(u32),
    /// Turns a reference to a record into one to its field.
    RefField(u32),
    /// Turns a reference to an array into one to its element.
    RefElem(u32),
    /// Pops an index, then as `RefElem`.
    RefElemDyn,
    /// Turns a value of a record into the field.
    Field(u32),
    /// Replaces a reference by the value it refers to.
    LoadRef,
    /// Pops a value, then a reference, and stores the value there.
    StoreRef,
    Convert {
        from: TypeId,
        to: TypeId,
    },
    /// Pushes the default value of a type.
    New(TypeId),
    Pop,
    Dup,
    /// Pops the right operand, then the left one. The result has the left type.
    Bin {
        op: BinOp,
        left: TypeId,
        right: TypeId,
    },
    /// Pops the right operand, then the left one, and pushes a Boolean.
    Cmp {
        op: CmpOp,
        left: TypeId,
        right: TypeId,
    },
    /// Pops an object and pushes whether it is of the class.
    Is(TypeId),
    /// Checks that the object on the stack is of the class (`as`).
    CheckClass(TypeId),
    /// Casts a class or an interface to another one.
    Cast {
        from: TypeId,
        to: TypeId,
    },
    Neg(TypeId),
    BoolNot,
    IntNot(TypeId),
    Jump(Target),
    JumpIfTrue(Target),
    JumpIfFalse(Target),
    /// Calls a procedure. The arguments are on the stack, the first one on top.
    Call(ProcId),
    /// Pops a procedure pointer and calls it with so many arguments.
    CallPtr {
        args: u32,
        result: bool,
    },
    Ret,
    /// Pops the elements, the last one from the top, into an array.
    MakeArray {
        ty: TypeId,
        len: u32,
    },
    /// Adds a constant to an integer slot.
    AddSlot(i32, i32),
    /// Begins a protected block.
    Try {
        finally: Target,
        except: Target,
        finally2: Target,
        end: Target,
    },
    /// Leaves a part of a protected block: 0 the block itself, 1 the first
    /// finally, 2 the except part, 3 the second finally.
    EndTry(u8),
}

/// How a parameter is passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Mode {
    In,
    Out,
    InOut,
}

/// A parameter of a procedure.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Param {
    pub name: String,
    pub mode: Mode,
    pub ty: TypeId,
}

/// How a function of a DLL takes its parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum CallConv {
    Register,
    Pascal,
    Cdecl,
    Stdcall,
}

/// In which program an imported function may be called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum DllScope {
    Both,
    /// `setuponly`.
    SetupOnly,
    /// `uninstallonly`.
    UninstallOnly,
}

/// A function from a DLL, as `external 'func@dll flags'` declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct DllImport {
    /// The DLL without the prefixes `setup:`, `uninstall:` and `files:`.
    pub dll: String,
    /// The files after `files:`. The first is the DLL, the others go with it.
    pub files: Vec<String>,
    pub function: String,
    pub conv: CallConv,
    pub delay_load: bool,
    pub altered_search_path: bool,
    pub scope: DllScope,
}

/// What a procedure outside of the script is.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Import {
    Builtin(Builtin),
    /// A function of the host, with the name it was registered by.
    Function(String),
    Constructor {
        class: String,
        name: String,
    },
    Method {
        class: String,
        name: String,
    },
    PropertyGet {
        class: String,
        name: String,
    },
    PropertySet {
        class: String,
        name: String,
    },
    /// A method of an interface, with its index in the table of methods.
    InterfaceMethod {
        interface: String,
        name: String,
        index: u32,
        safecall: bool,
    },
    Dll(DllImport),
}

/// A place in the source for the instructions from `op` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Line {
    pub op: u32,
    pub line: u32,
    pub column: u32,
}

/// What a procedure consists of.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs)]
pub enum ProcKind {
    Script {
        locals: Vec<TypeId>,
        code: Vec<Op>,
        lines: Vec<Line>,
    },
    Import(Import),
}

/// A procedure of the script, or one from outside which the script calls.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs)]
pub struct Proc {
    /// The name as declared. The main block has the name `!MAIN`.
    pub name: String,
    pub params: Vec<Param>,
    pub result: Option<TypeId>,
    /// The values of the `<event('...')>` attributes.
    pub events: Vec<String>,
    pub kind: ProcKind,
}

/// A global variable.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Global {
    pub name: String,
    pub ty: TypeId,
    /// Whether the host has to supply the value, as for `WizardForm`.
    pub imported: bool,
}

/// A compiled script.
#[derive(Clone, Debug, PartialEq, Default)]
#[allow(missing_docs)]
pub struct Program {
    /// Whether the program was compiled for a 64-bit Setup.
    pub is_64bit: bool,
    pub types: Vec<Type>,
    pub consts: Vec<Const>,
    pub globals: Vec<Global>,
    pub procs: Vec<Proc>,
}

/// Why bytes are not a program.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum LoadError {
    InvalidHeader,
    Version(u32),
    UnexpectedEof,
    Invalid(&'static str),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::InvalidHeader => f.write_str("Invalid Header"),
            LoadError::Version(v) => write!(f, "Version error: {v}"),
            LoadError::UnexpectedEof => f.write_str("Unexpected End Of File"),
            LoadError::Invalid(what) => write!(f, "Invalid program: {what}"),
        }
    }
}

impl std::error::Error for LoadError {}

type Result<T, E = LoadError> = std::result::Result<T, E>;

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    fn u64(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.0.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }

    fn u32(&mut self, v: u32) {
        self.u64(v as u64);
    }

    fn i64(&mut self, v: i64) {
        self.u64(((v << 1) ^ (v >> 63)) as u64);
    }

    fn len(&mut self, v: usize) {
        self.u64(v as u64);
    }

    fn bytes(&mut self, v: &[u8]) {
        self.len(v.len());
        self.0.extend_from_slice(v);
    }

    fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    fn list<T>(&mut self, items: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.len(items.len());
        for item in items {
            f(self, item);
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8> {
        let v = *self.data.get(self.pos).ok_or(LoadError::UnexpectedEof)?;
        self.pos += 1;
        Ok(v)
    }

    fn u64(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            if shift == 63 && b > 1 {
                break;
            }
            v |= ((b & 0x7F) as u64) << shift;
            if b < 0x80 {
                return Ok(v);
            }
        }
        Err(LoadError::Invalid("number"))
    }

    fn u32(&mut self) -> Result<u32> {
        u32::try_from(self.u64()?).map_err(|_| LoadError::Invalid("number"))
    }

    fn i64(&mut self) -> Result<i64> {
        let v = self.u64()?;
        Ok((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    fn i32(&mut self) -> Result<i32> {
        i32::try_from(self.i64()?).map_err(|_| LoadError::Invalid("number"))
    }

    fn bool(&mut self) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(LoadError::Invalid("flag")),
        }
    }

    /// A number of items. Each takes a byte at least, so that a larger number
    /// than there are bytes left is wrong.
    fn len(&mut self) -> Result<usize> {
        let n = self.u64()?;
        if n > (self.data.len() - self.pos) as u64 {
            return Err(LoadError::UnexpectedEof);
        }
        Ok(n as usize)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or(LoadError::UnexpectedEof)?;
        let v = self
            .data
            .get(self.pos..end)
            .ok_or(LoadError::UnexpectedEof)?;
        self.pos = end;
        Ok(v)
    }

    fn bytes(&mut self) -> Result<Vec<u8>> {
        let n = self.len()?;
        Ok(self.take(n)?.to_vec())
    }

    fn str(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| LoadError::Invalid("text"))
    }

    fn list<T>(&mut self, mut f: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let n = self.len()?;
        let mut items = Vec::new();
        for _ in 0..n {
            items.push(f(self)?);
        }
        Ok(items)
    }
}

/// The types without a payload, by their number in the format.
const PLAIN: [Type; 22] = [
    Type::U8,
    Type::S8,
    Type::U16,
    Type::S16,
    Type::U32,
    Type::S32,
    Type::S64,
    Type::U64,
    Type::Boolean,
    Type::Single,
    Type::Double,
    Type::Extended,
    Type::Currency,
    Type::AnsiString,
    Type::PChar,
    Type::AnsiChar,
    Type::WideChar,
    Type::WideString,
    Type::UnicodeString,
    Type::Variant,
    Type::ProcPtr,
    Type::Any,
];

fn write_type(w: &mut Writer, ty: &Type) {
    match ty {
        Type::Record(fields) => {
            w.u8(100);
            w.list(fields, |w, f| w.u32(*f));
        }
        Type::Array(elem) => {
            w.u8(101);
            w.u32(*elem);
        }
        Type::StaticArray { elem, start, len } => {
            w.u8(102);
            w.u32(*elem);
            w.i64(*start as i64);
            w.u32(*len);
        }
        Type::Set { bits } => {
            w.u8(103);
            w.u32(*bits);
        }
        Type::Class(name) => {
            w.u8(104);
            w.str(name);
        }
        Type::Interface { name, guid } => {
            w.u8(105);
            w.str(name);
            w.0.extend_from_slice(guid);
        }
        plain => w.u8(PLAIN.iter().position(|p| p == plain).unwrap_or(0) as u8),
    }
}

fn read_type(r: &mut Reader) -> Result<Type> {
    Ok(match r.u8()? {
        100 => Type::Record(r.list(Reader::u32)?),
        101 => Type::Array(r.u32()?),
        102 => Type::StaticArray {
            elem: r.u32()?,
            start: r.i32()?,
            len: r.u32()?,
        },
        103 => Type::Set { bits: r.u32()? },
        104 => Type::Class(r.str()?),
        105 => {
            let name = r.str()?;
            let mut guid = [0; 16];
            guid.copy_from_slice(r.take(16)?);
            Type::Interface { name, guid }
        }
        n => PLAIN
            .get(n as usize)
            .cloned()
            .ok_or(LoadError::Invalid("type"))?,
    })
}

fn write_const(w: &mut Writer, c: &Const) {
    w.u32(c.ty);
    match &c.data {
        ConstData::Int(v) => {
            w.u8(0);
            w.i64(*v);
        }
        ConstData::Real(v) => {
            w.u8(1);
            w.0.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        ConstData::Bytes(v) => {
            w.u8(2);
            w.bytes(v);
        }
        ConstData::Wide(v) => {
            w.u8(3);
            w.list(v, |w, c| w.u32(*c as u32));
        }
        ConstData::Default => w.u8(4),
        ConstData::Proc(p) => {
            w.u8(5);
            w.u32(*p);
        }
    }
}

fn read_const(r: &mut Reader) -> Result<Const> {
    let ty = r.u32()?;
    let data = match r.u8()? {
        0 => ConstData::Int(r.i64()?),
        1 => {
            let mut b = [0; 8];
            b.copy_from_slice(r.take(8)?);
            ConstData::Real(f64::from_bits(u64::from_le_bytes(b)))
        }
        2 => ConstData::Bytes(r.bytes()?),
        3 => ConstData::Wide(
            r.list(|r| u16::try_from(r.u64()?).map_err(|_| LoadError::Invalid("character")))?,
        ),
        4 => ConstData::Default,
        5 => ConstData::Proc(r.u32()?),
        _ => return Err(LoadError::Invalid("constant")),
    };
    Ok(Const { ty, data })
}

fn write_op(w: &mut Writer, op: &Op) {
    let target = |t: Target| if t == NO_TARGET { 0 } else { t + 1 };
    macro_rules! put {
        ($code:literal $(, u $u:expr)* $(, i $i:expr)*) => {{
            w.u8($code);
            $(w.u32($u);)*
            $(w.i64($i as i64);)*
        }};
    }
    match *op {
        Op::Const(n) => put!(0, u n),
        Op::LoadSlot(n) => put!(1, i n),
        Op::StoreSlot(n) => put!(2, i n),
        Op::RefSlot(n) => put!(3, i n),
        Op::SetSlot(n) => put!(4, i n),
        Op::LoadGlobal(n) => put!(5, u n),
        Op::StoreGlobal(n) => put!(6, u n),
        Op::RefGlobal(n) => put!(7, u n),
        Op::RefField(n) => put!(8, u n),
        Op::RefElem(n) => put!(9, u n),
        Op::RefElemDyn => put!(10),
        Op::Field(n) => put!(11, u n),
        Op::LoadRef => put!(12),
        Op::StoreRef => put!(13),
        Op::Convert { from, to } => put!(14, u from, u to),
        Op::New(t) => put!(15, u t),
        Op::Pop => put!(16),
        Op::Dup => put!(17),
        Op::Bin { op, left, right } => put!(18, u op as u32, u left, u right),
        Op::Cmp { op, left, right } => put!(19, u op as u32, u left, u right),
        Op::Is(t) => put!(20, u t),
        Op::CheckClass(t) => put!(21, u t),
        Op::Cast { from, to } => put!(22, u from, u to),
        Op::Neg(t) => put!(23, u t),
        Op::BoolNot => put!(24),
        Op::IntNot(t) => put!(25, u t),
        Op::Jump(t) => put!(26, u t),
        Op::JumpIfTrue(t) => put!(27, u t),
        Op::JumpIfFalse(t) => put!(28, u t),
        Op::Call(p) => put!(29, u p),
        Op::CallPtr { args, result } => put!(30, u args, u result as u32),
        Op::Ret => put!(31),
        Op::MakeArray { ty, len } => put!(32, u ty, u len),
        Op::AddSlot(slot, n) => put!(33, i slot, i n),
        Op::Try {
            finally,
            except,
            finally2,
            end,
        } => {
            put!(34, u target(finally), u target(except), u target(finally2), u target(end))
        }
        Op::EndTry(n) => put!(35, u n as u32),
    }
}

fn read_op(r: &mut Reader) -> Result<Op> {
    let target = |r: &mut Reader| Ok(r.u32()?.checked_sub(1).unwrap_or(NO_TARGET));
    let bin = |r: &mut Reader| {
        BIN_OPS
            .get(r.u8()? as usize)
            .copied()
            .ok_or(LoadError::Invalid("operator"))
    };
    let cmp = |r: &mut Reader| {
        CMP_OPS
            .get(r.u8()? as usize)
            .copied()
            .ok_or(LoadError::Invalid("operator"))
    };
    Ok(match r.u8()? {
        0 => Op::Const(r.u32()?),
        1 => Op::LoadSlot(r.i32()?),
        2 => Op::StoreSlot(r.i32()?),
        3 => Op::RefSlot(r.i32()?),
        4 => Op::SetSlot(r.i32()?),
        5 => Op::LoadGlobal(r.u32()?),
        6 => Op::StoreGlobal(r.u32()?),
        7 => Op::RefGlobal(r.u32()?),
        8 => Op::RefField(r.u32()?),
        9 => Op::RefElem(r.u32()?),
        10 => Op::RefElemDyn,
        11 => Op::Field(r.u32()?),
        12 => Op::LoadRef,
        13 => Op::StoreRef,
        14 => Op::Convert {
            from: r.u32()?,
            to: r.u32()?,
        },
        15 => Op::New(r.u32()?),
        16 => Op::Pop,
        17 => Op::Dup,
        18 => Op::Bin {
            op: bin(r)?,
            left: r.u32()?,
            right: r.u32()?,
        },
        19 => Op::Cmp {
            op: cmp(r)?,
            left: r.u32()?,
            right: r.u32()?,
        },
        20 => Op::Is(r.u32()?),
        21 => Op::CheckClass(r.u32()?),
        22 => Op::Cast {
            from: r.u32()?,
            to: r.u32()?,
        },
        23 => Op::Neg(r.u32()?),
        24 => Op::BoolNot,
        25 => Op::IntNot(r.u32()?),
        26 => Op::Jump(r.u32()?),
        27 => Op::JumpIfTrue(r.u32()?),
        28 => Op::JumpIfFalse(r.u32()?),
        29 => Op::Call(r.u32()?),
        30 => Op::CallPtr {
            args: r.u32()?,
            result: r.bool()?,
        },
        31 => Op::Ret,
        32 => Op::MakeArray {
            ty: r.u32()?,
            len: r.u32()?,
        },
        33 => Op::AddSlot(r.i32()?, r.i32()?),
        34 => Op::Try {
            finally: target(r)?,
            except: target(r)?,
            finally2: target(r)?,
            end: target(r)?,
        },
        35 => Op::EndTry(r.u8()?),
        _ => return Err(LoadError::Invalid("instruction")),
    })
}

fn write_import(w: &mut Writer, import: &Import) {
    let pair = |w: &mut Writer, code: u8, class: &str, name: &str| {
        w.u8(code);
        w.str(class);
        w.str(name);
    };
    match import {
        Import::Builtin(b) => {
            w.u8(0);
            w.u8(*b as u8);
        }
        Import::Function(name) => {
            w.u8(1);
            w.str(name);
        }
        Import::Constructor { class, name } => pair(w, 2, class, name),
        Import::Method { class, name } => pair(w, 3, class, name),
        Import::PropertyGet { class, name } => pair(w, 4, class, name),
        Import::PropertySet { class, name } => pair(w, 5, class, name),
        Import::InterfaceMethod {
            interface,
            name,
            index,
            safecall,
        } => {
            pair(w, 6, interface, name);
            w.u32(*index);
            w.u8(*safecall as u8);
        }
        Import::Dll(d) => {
            w.u8(7);
            w.str(&d.dll);
            w.list(&d.files, |w, f| w.str(f));
            w.str(&d.function);
            w.u8(d.conv as u8);
            w.u8(d.delay_load as u8);
            w.u8(d.altered_search_path as u8);
            w.u8(d.scope as u8);
        }
    }
}

fn read_import(r: &mut Reader) -> Result<Import> {
    Ok(match r.u8()? {
        0 => Import::Builtin(Builtin::from_u8(r.u8()?).ok_or(LoadError::Invalid("function"))?),
        1 => Import::Function(r.str()?),
        2 => Import::Constructor {
            class: r.str()?,
            name: r.str()?,
        },
        3 => Import::Method {
            class: r.str()?,
            name: r.str()?,
        },
        4 => Import::PropertyGet {
            class: r.str()?,
            name: r.str()?,
        },
        5 => Import::PropertySet {
            class: r.str()?,
            name: r.str()?,
        },
        6 => Import::InterfaceMethod {
            interface: r.str()?,
            name: r.str()?,
            index: r.u32()?,
            safecall: r.bool()?,
        },
        7 => Import::Dll(DllImport {
            dll: r.str()?,
            files: r.list(Reader::str)?,
            function: r.str()?,
            conv: match r.u8()? {
                0 => CallConv::Register,
                1 => CallConv::Pascal,
                2 => CallConv::Cdecl,
                3 => CallConv::Stdcall,
                _ => return Err(LoadError::Invalid("calling convention")),
            },
            delay_load: r.bool()?,
            altered_search_path: r.bool()?,
            scope: match r.u8()? {
                0 => DllScope::Both,
                1 => DllScope::SetupOnly,
                2 => DllScope::UninstallOnly,
                _ => return Err(LoadError::Invalid("scope")),
            },
        }),
        _ => return Err(LoadError::Invalid("import")),
    })
}

fn write_proc(w: &mut Writer, p: &Proc) {
    w.str(&p.name);
    w.list(&p.params, |w, p| {
        w.str(&p.name);
        w.u8(p.mode as u8);
        w.u32(p.ty);
    });
    w.u32(p.result.map_or(0, |t| t + 1));
    w.list(&p.events, |w, e| w.str(e));
    match &p.kind {
        ProcKind::Script {
            locals,
            code,
            lines,
        } => {
            w.u8(0);
            w.list(locals, |w, t| w.u32(*t));
            w.list(code, write_op);
            let mut last = Line {
                op: 0,
                line: 0,
                column: 0,
            };
            w.list(lines, |w, l| {
                w.i64(l.op as i64 - last.op as i64);
                w.i64(l.line as i64 - last.line as i64);
                w.u32(l.column);
                last = *l;
            });
        }
        ProcKind::Import(i) => {
            w.u8(1);
            write_import(w, i);
        }
    }
}

fn read_proc(r: &mut Reader) -> Result<Proc> {
    let name = r.str()?;
    let params = r.list(|r| {
        Ok(Param {
            name: r.str()?,
            mode: match r.u8()? {
                0 => Mode::In,
                1 => Mode::Out,
                2 => Mode::InOut,
                _ => return Err(LoadError::Invalid("parameter")),
            },
            ty: r.u32()?,
        })
    })?;
    let result = r.u32()?.checked_sub(1);
    let events = r.list(Reader::str)?;
    let kind = match r.u8()? {
        0 => {
            let locals = r.list(Reader::u32)?;
            let code = r.list(read_op)?;
            let mut last = Line {
                op: 0,
                line: 0,
                column: 0,
            };
            let lines = r.list(|r| {
                let mut add = |v: u32| {
                    let d = r.i64()?;
                    let sum = (v as i64)
                        .checked_add(d)
                        .and_then(|v| u32::try_from(v).ok());
                    sum.ok_or(LoadError::Invalid("line"))
                };
                last = Line {
                    op: add(last.op)?,
                    line: add(last.line)?,
                    column: 0,
                };
                last.column = r.u32()?;
                Ok(last)
            })?;
            ProcKind::Script {
                locals,
                code,
                lines,
            }
        }
        1 => ProcKind::Import(read_import(r)?),
        _ => return Err(LoadError::Invalid("procedure")),
    };
    Ok(Proc {
        name,
        params,
        result,
        events,
        kind,
    })
}

impl Program {
    /// The procedures of the script with their numbers. The first one is the main
    /// block, `!MAIN`.
    pub fn script_procs(&self) -> impl Iterator<Item = (ProcId, &Proc)> {
        let procs = self.procs.iter().enumerate().map(|(i, p)| (i as ProcId, p));
        procs.filter(|(_, p)| matches!(p.kind, ProcKind::Script { .. }))
    }

    /// The procedure with this name in any case: one of the script, or else a
    /// function from outside which the script uses. The compiler puts in the
    /// functions which its `Exports` require, such as one of the host in a
    /// `Check:` parameter.
    pub fn find_proc(&self, name: &str) -> Option<ProcId> {
        let is_function = |p: &Proc| {
            matches!(
                p.kind,
                ProcKind::Import(Import::Builtin(_) | Import::Function(_) | Import::Dll(_))
            )
        };
        let find = |test: &dyn Fn(&Proc) -> bool| {
            let found = |p: &Proc| test(p) && p.name.eq_ignore_ascii_case(name);
            self.procs.iter().position(found).map(|i| i as ProcId)
        };
        find(&|p| matches!(p.kind, ProcKind::Script { .. })).or_else(|| find(&is_function))
    }

    /// The procedures for an event in the order in which they run: those with the
    /// attribute `<event('name')>`, then the one which has the name itself.
    pub fn event_procs(&self, name: &str) -> Vec<ProcId> {
        let with = self
            .script_procs()
            .filter(|(_, p)| p.events.iter().any(|e| e.eq_ignore_ascii_case(name)))
            .map(|(i, _)| i);
        let named = self
            .script_procs()
            .find(|(_, p)| p.name.eq_ignore_ascii_case(name));
        with.chain(named.map(|(i, _)| i)).collect()
    }

    /// Writes the program in the format of [`VERSION`].
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer(MAGIC.to_vec());
        w.u32(VERSION);
        w.u8(self.is_64bit as u8);
        w.list(&self.types, write_type);
        w.list(&self.consts, write_const);
        w.list(&self.globals, |w, g| {
            w.str(&g.name);
            w.u32(g.ty);
            w.u8(g.imported as u8);
        });
        w.list(&self.procs, write_proc);
        w.0
    }

    /// Reads a program and checks it.
    pub fn from_bytes(data: &[u8]) -> Result<Program> {
        if data.get(..4) != Some(MAGIC) {
            return Err(LoadError::InvalidHeader);
        }
        let r = &mut Reader { data, pos: 4 };
        let version = r.u32()?;
        if version != VERSION {
            return Err(LoadError::Version(version));
        }
        let program = Program {
            is_64bit: r.bool()?,
            types: r.list(read_type)?,
            consts: r.list(read_const)?,
            globals: r.list(|r| {
                Ok(Global {
                    name: r.str()?,
                    ty: r.u32()?,
                    imported: r.bool()?,
                })
            })?,
            procs: r.list(read_proc)?,
        };
        if r.pos != data.len() {
            return Err(LoadError::Invalid("length"));
        }
        program.validate()?;
        Ok(program)
    }

    /// Checks every index and every jump of the program.
    pub fn validate(&self) -> Result<()> {
        self.validate_types()?;
        let types = self.types.len() as u32;
        let ty = |t: TypeId| {
            if t < types {
                Ok(())
            } else {
                Err(LoadError::Invalid("type index"))
            }
        };
        for c in &self.consts {
            ty(c.ty)?;
            self.validate_const(c)?;
        }
        for g in &self.globals {
            ty(g.ty)?;
        }
        for p in &self.procs {
            for param in &p.params {
                ty(param.ty)?;
            }
            if let Some(t) = p.result {
                ty(t)?;
            }
            match &p.kind {
                ProcKind::Script { locals, code, .. } => {
                    for t in locals {
                        ty(*t)?;
                    }
                    if p.result.is_some() && locals.first() != p.result.as_ref() {
                        return Err(LoadError::Invalid("result"));
                    }
                    self.validate_code(p.params.len(), locals.len(), code)?;
                }
                ProcKind::Import(import) => {
                    let count = p.params.len();
                    let ok = match import {
                        Import::Builtin(b) => count == b.param_count(),
                        Import::Function(_) | Import::Constructor { .. } | Import::Dll(_) => true,
                        // The first one is the object, and the last one the value.
                        Import::Method { .. }
                        | Import::PropertyGet { .. }
                        | Import::InterfaceMethod { .. } => count >= 1,
                        Import::PropertySet { .. } => {
                            count >= 2 && p.params.iter().all(|p| p.mode == Mode::In)
                        }
                    };
                    if !ok {
                        return Err(LoadError::Invalid("parameters"));
                    }
                }
            }
        }
        Ok(())
    }

    /// The parts of a type come before it, so that no type holds itself.
    fn validate_types(&self) -> Result<()> {
        let mut depth: Vec<u32> = Vec::with_capacity(self.types.len());
        let mut cells: Vec<u64> = Vec::with_capacity(self.types.len());
        for (i, ty) in self.types.iter().enumerate() {
            let part = |t: TypeId| {
                if (t as usize) < i {
                    Ok(t as usize)
                } else {
                    Err(LoadError::Invalid("type"))
                }
            };
            let (d, c) = match ty {
                Type::Record(fields) => {
                    let (mut d, mut c) = (0, 1u64);
                    for f in fields {
                        let f = part(*f)?;
                        d = d.max(depth[f]);
                        c = c.saturating_add(cells[f]);
                    }
                    (d + 1, c)
                }
                Type::Array(elem) => (depth[part(*elem)?] + 1, 1),
                Type::StaticArray { elem, len, .. } => {
                    let e = part(*elem)?;
                    (
                        depth[e] + 1,
                        cells[e].saturating_mul(*len as u64).saturating_add(1),
                    )
                }
                Type::Set { bits } if *bits > MAX_SET_BITS => {
                    return Err(LoadError::Invalid("set"));
                }
                _ => (0, 1),
            };
            if d > MAX_TYPE_DEPTH || c > MAX_CELLS {
                return Err(LoadError::Invalid("type too large"));
            }
            depth.push(d);
            cells.push(c);
        }
        Ok(())
    }

    fn validate_const(&self, c: &Const) -> Result<()> {
        use BaseType::*;
        let ty = &self.types[c.ty as usize];
        let base = ty.base();
        let ok = match &c.data {
            ConstData::Int(_) => base.is_int() || matches!(base, Char | WideChar | Currency),
            ConstData::Real(_) => matches!(base, Single | Double | Extended),
            ConstData::Bytes(b) => match ty {
                self::Type::Set { bits } => b.len() == bits.div_ceil(8) as usize,
                _ => matches!(base, String | PChar),
            },
            ConstData::Wide(_) => matches!(base, WideString | UnicodeString),
            ConstData::Default => true,
            ConstData::Proc(p) => base == ProcPtr && (*p as usize) < self.procs.len(),
        };
        if ok {
            Ok(())
        } else {
            Err(LoadError::Invalid("constant"))
        }
    }

    fn validate_code(&self, params: usize, locals: usize, code: &[Op]) -> Result<()> {
        let check = |ok: bool, what| {
            if ok {
                Ok(())
            } else {
                Err(LoadError::Invalid(what))
            }
        };
        let ty = |t: TypeId| check((t as usize) < self.types.len(), "type index");
        let slot = |s: i32| {
            check(
                if s < 0 {
                    !(s as i64) < params as i64
                } else {
                    (s as usize) < locals
                },
                "slot",
            )
        };
        let global = |g: u32| check((g as usize) < self.globals.len(), "variable");
        let jump = |t: Target| check((t as usize) < code.len(), "jump");
        let part = |t: Target| if t == NO_TARGET { Ok(()) } else { jump(t) };
        // The last instruction does not run past the end.
        check(
            matches!(code.last(), Some(Op::Ret | Op::Jump(_))),
            "end of a procedure",
        )?;
        for op in code {
            match *op {
                Op::Const(n) => check((n as usize) < self.consts.len(), "constant index")?,
                Op::LoadSlot(s) | Op::StoreSlot(s) | Op::RefSlot(s) | Op::SetSlot(s) => slot(s)?,
                Op::AddSlot(s, _) => slot(s)?,
                Op::LoadGlobal(g) | Op::StoreGlobal(g) | Op::RefGlobal(g) => global(g)?,
                Op::Convert { from, to } | Op::Cast { from, to } => {
                    ty(from)?;
                    ty(to)?;
                }
                Op::Bin { left, right, .. } | Op::Cmp { left, right, .. } => {
                    ty(left)?;
                    ty(right)?;
                }
                Op::New(t) | Op::Is(t) | Op::CheckClass(t) | Op::Neg(t) | Op::IntNot(t) => ty(t)?,
                Op::MakeArray { ty: t, .. } => {
                    ty(t)?;
                    check(matches!(self.types[t as usize], Type::Array(_)), "array")?;
                }
                Op::Jump(t) | Op::JumpIfTrue(t) | Op::JumpIfFalse(t) => jump(t)?,
                Op::Call(p) => check((p as usize) < self.procs.len(), "procedure index")?,
                Op::Try {
                    finally,
                    except,
                    finally2,
                    end,
                } => {
                    part(finally)?;
                    part(except)?;
                    part(finally2)?;
                    jump(end)?;
                }
                Op::EndTry(n) => check(n <= 3, "end of a block")?,
                Op::RefField(_)
                | Op::RefElem(_)
                | Op::RefElemDyn
                | Op::Field(_)
                | Op::LoadRef
                | Op::StoreRef
                | Op::Pop
                | Op::Dup
                | Op::BoolNot
                | Op::CallPtr { .. }
                | Op::Ret => {}
            }
        }
        Ok(())
    }
}
