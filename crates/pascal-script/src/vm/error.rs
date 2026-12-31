// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC
// Copyright (C) 2000-2009 by Carlo Kok (ck@carlo-kok.com)

//! The errors of a running script, after `TPSError` and `PSErrorToString` in `uPSRuntime.pas`.

use std::{any::Any, fmt, rc::Rc};

/// The kind of an error, as `TIFException` numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum ErrorCode {
    NoError,
    CannotImport,
    InvalidType,
    InternalError,
    InvalidHeader,
    InvalidOpcode,
    InvalidOpcodeParameter,
    NoMainProc,
    OutOfGlobalVarsRange,
    OutOfProcRange,
    OutOfRange,
    OutOfStackRange,
    TypeMismatch,
    UnexpectedEof,
    VersionError,
    DivideByZero,
    MathError,
    CouldNotCallProc,
    OutOfRecordRange,
    OutOfMemory,
    /// An exception which the host or the runtime library raised.
    Exception,
    NullPointer,
    NullVariant,
    InterfaceNotSupported,
    /// An error with its own text.
    Custom,
}

const CODES: [ErrorCode; 25] = {
    use ErrorCode::*;
    [
        NoError,
        CannotImport,
        InvalidType,
        InternalError,
        InvalidHeader,
        InvalidOpcode,
        InvalidOpcodeParameter,
        NoMainProc,
        OutOfGlobalVarsRange,
        OutOfProcRange,
        OutOfRange,
        OutOfStackRange,
        TypeMismatch,
        UnexpectedEof,
        VersionError,
        DivideByZero,
        MathError,
        CouldNotCallProc,
        OutOfRecordRange,
        OutOfMemory,
        Exception,
        NullPointer,
        NullVariant,
        InterfaceNotSupported,
        Custom,
    ]
};

/// Where in the program an error came up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Location {
    /// The number of the procedure.
    pub proc: u32,
    /// The number of the instruction.
    pub op: u32,
    /// The line in the source, or 0 if it is not known.
    pub line: u32,
    /// The column in the source.
    pub column: u32,
}

/// An error of a running script, which `try` can catch.
#[derive(Clone)]
pub struct Error {
    /// The kind.
    pub code: ErrorCode,
    /// The text that goes with it (`ExceptionParam`).
    pub param: String,
    /// Something of the host's that goes with the error, such as a mark for
    /// `Abort`. It comes back as it is when no `try` catches the error.
    pub payload: Option<Rc<dyn Any>>,
    /// Where it came up. The virtual machine fills it in.
    pub location: Option<Location>,
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}({:?}) at {:?}",
            self.code, self.param, self.location
        )
    }
}

impl PartialEq for Error {
    /// Compares the kind and the text.
    fn eq(&self, other: &Self) -> bool {
        self.code == other.code && self.param == other.param
    }
}

impl std::error::Error for Error {}

impl fmt::Display for Error {
    /// The text as Setup shows it, with the place in the program.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(l) = self.location {
            write!(f, "Runtime error (at {}:{}):\r\n\r\n", l.proc, l.op)?;
        }
        f.write_str(&self.message())
    }
}

impl Error {
    pub(crate) fn new(code: ErrorCode, param: impl Into<String>) -> Self {
        Error {
            code,
            param: param.into(),
            payload: None,
            location: None,
        }
    }

    /// An exception with a message, as a function of the host raises it.
    pub fn exception(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Exception, message)
    }

    /// The error for something which the host does not have.
    pub fn cannot_import(name: impl Into<String>) -> Self {
        Self::new(ErrorCode::CannotImport, name)
    }

    /// The error for a procedure that is not there.
    pub fn could_not_call() -> Self {
        Self::new(ErrorCode::CouldNotCallProc, "")
    }

    /// Adds something of the host's.
    pub fn with_payload(mut self, payload: Rc<dyn Any>) -> Self {
        self.payload = Some(payload);
        self
    }

    pub(crate) fn custom(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Custom, message)
    }

    /// The error for a value of a type that does not fit.
    pub fn mismatch() -> Self {
        Self::new(ErrorCode::TypeMismatch, "")
    }

    /// The error of the functions which read a value as another type.
    pub(crate) fn bad_value() -> Self {
        Self::exception("Type Mismatch")
    }

    pub(crate) fn null_pointer() -> Self {
        Self::new(ErrorCode::NullPointer, "")
    }

    pub(crate) fn out_of_memory() -> Self {
        Self::new(ErrorCode::OutOfMemory, "")
    }

    pub(crate) fn stack() -> Self {
        Self::new(ErrorCode::OutOfStackRange, "")
    }

    /// The message without the place.
    pub fn message(&self) -> String {
        match self.code {
            // The original raises the exception itself again.
            ErrorCode::Exception | ErrorCode::MathError | ErrorCode::DivideByZero
                if !self.param.is_empty() || self.payload.is_some() =>
            {
                self.param.clone()
            }
            code => error_text(code, &self.param),
        }
    }
}

/// `PSErrorToString`.
pub fn error_text(code: ErrorCode, param: &str) -> String {
    use ErrorCode::*;
    let text = match code {
        NoError => "No Error",
        CannotImport => return format!("Cannot Import {param}"),
        InvalidType => "Invalid Type",
        InternalError => "Internal error",
        InvalidHeader => "Invalid Header",
        InvalidOpcode => "Invalid Opcode",
        InvalidOpcodeParameter => "Invalid Opcode Parameter",
        NoMainProc => "no Main Proc",
        OutOfGlobalVarsRange => "Out of Global Vars range",
        OutOfProcRange => "Out of Proc Range",
        OutOfRange => "Out Of Range",
        OutOfStackRange => "Out Of Stack Range",
        TypeMismatch => "Type Mismatch",
        UnexpectedEof => "Unexpected End Of File",
        VersionError => "Version error",
        DivideByZero => "divide by Zero",
        MathError => "Math error",
        CouldNotCallProc if !param.is_empty() => {
            return format!("Could not call proc ({param})");
        }
        CouldNotCallProc => "Could not call proc",
        OutOfRecordRange => "Out of Record Fields Range",
        OutOfMemory => "Out Of Memory",
        Exception => return format!("Exception: {param}"),
        NullPointer => "Null Pointer Exception",
        NullVariant => "Null variant error",
        InterfaceNotSupported => "Interface not supported",
        Custom => param,
    };
    text.to_string()
}

/// The kind with this number.
pub(crate) fn code_from(n: i64) -> Option<ErrorCode> {
    CODES.get(usize::try_from(n).ok()?).copied()
}
