// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! The messages of the compiler, with the texts of `uPSCompiler.pas`.

use std::fmt;

/// A place in the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The offset in bytes, counted from 0.
    pub offset: u32,
    /// The line, counted from 1.
    pub row: u32,
    /// The column in units of UTF-16, counted from 1.
    pub col: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// How serious a message is.
#[allow(missing_docs)]
pub enum MessageKind {
    Error,
    Hint,
    Warning,
}

impl fmt::Display for MessageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MessageKind::Error => "Error",
            MessageKind::Hint => "Hint",
            MessageKind::Warning => "Warning",
        })
    }
}

/// What the compiler has to say about the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Whether it is an error, a warning or a hint.
    pub kind: MessageKind,
    /// The text without the position.
    pub text: String,
    /// Where it is in the source.
    pub pos: Position,
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] ({}:{}): {}",
            self.kind, self.pos.row, self.pos.col, self.text
        )
    }
}

/// The errors (`TPSPascalCompilerErrorType`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    UnknownIdentifier(String),
    IdentifierExpected,
    Comment,
    String,
    Char,
    Syntax,
    UnexpectedEndOfFile,
    SemicolonExpected,
    BeginExpected,
    PeriodExpected,
    DuplicateIdentifier(String),
    ColonExpected,
    UnknownType(String),
    CloseRoundExpected,
    TypeMismatch,
    Internal(String),
    AssignmentExpected,
    ThenExpected,
    DoExpected,
    NoResult,
    OpenRoundExpected,
    CommaExpected,
    ToExpected,
    IsExpected,
    OfExpected,
    CloseBlockExpected,
    VariableExpected,
    StringExpected,
    EndExpected,
    UnsetLabel(String),
    NotInLoop,
    InvalidJump,
    WriteOnlyProperty,
    ReadOnlyProperty,
    ClassTypeExpected,
    Custom(String),
    DivideByZero,
    UnsatisfiedForward(String),
    ForwardParameterMismatch,
    InvalidNumberOfParameters,
    UnclosedAttributes,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;
        f.write_str(match self {
            UnknownIdentifier(s) => return write!(f, "Unknown identifier '{s}'"),
            DuplicateIdentifier(s) => return write!(f, "Duplicate identifier '{s}'"),
            UnknownType(s) => return write!(f, "Unknown type '{s}'"),
            Internal(s) => return write!(f, "Internal error ({s})"),
            UnsetLabel(s) => return write!(f, "Label '{s}' not set"),
            UnsatisfiedForward(s) => return write!(f, "Unsatisfied Forward {s}"),
            Custom(s) => s,
            IdentifierExpected => "Identifier expected",
            Comment => "Comment error",
            String => "String error",
            Char => "Char error",
            Syntax => "Syntax error",
            UnexpectedEndOfFile => "Unexpected end of file",
            SemicolonExpected => "Semicolon (';') expected",
            BeginExpected => "'BEGIN' expected",
            PeriodExpected => "period ('.') expected",
            ColonExpected => "colon (':') expected",
            CloseRoundExpected => "Closing parenthesis expected",
            TypeMismatch => "Type mismatch",
            AssignmentExpected => "Assignment expected",
            ThenExpected => "'THEN' expected",
            DoExpected => "'DO' expected",
            NoResult => "No result",
            OpenRoundExpected => "opening parenthesis ('(')expected",
            CommaExpected => "comma (',') expected",
            ToExpected => "'TO' expected",
            IsExpected => "is ('=') expected",
            OfExpected => "'OF' expected",
            CloseBlockExpected => "Closing square bracket (']') expected",
            VariableExpected => "Variable Expected",
            StringExpected => "String Expected",
            EndExpected => "'END' expected",
            NotInLoop => "Not in a loop",
            InvalidJump => "Invalid jump",
            WriteOnlyProperty => "Write-only property",
            ReadOnlyProperty => "Read-only property",
            ClassTypeExpected => "Class type expected",
            DivideByZero => "Divide by Zero",
            ForwardParameterMismatch => "Forward Parameter Mismatch",
            InvalidNumberOfParameters => "Invalid number of parameters",
            UnclosedAttributes => "Attributes not closed",
        })
    }
}

/// The hints and warnings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Note {
    VariableNotUsed(String),
    CalculationAlwaysEvaluatesTo(&'static str),
    IsNotNeeded(&'static str),
    AbstractClass,
}

impl Note {
    pub(crate) fn kind(&self) -> MessageKind {
        match self {
            Note::VariableNotUsed(_) => MessageKind::Hint,
            _ => MessageKind::Warning,
        }
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::VariableNotUsed(s) => write!(f, "Variable '{s}' never used"),
            Note::CalculationAlwaysEvaluatesTo(s) => {
                write!(f, "Calculation always evaluates to {s}")
            }
            Note::IsNotNeeded(s) => write!(f, "{s} is not needed"),
            Note::AbstractClass => f.write_str("Abstract Class Construction"),
        }
    }
}
