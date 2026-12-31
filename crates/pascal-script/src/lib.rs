//! The `[Code]` language of Inno Setup: Pascal Script, as a compiler, a serialized bytecode and a
//! virtual machine.
//!
//! The language is that of UniPs in Inno Setup 7.2.0, which is a fork of RemObjects Pascal Script.
//! The parts which follow its source name it.
//!
//! * [`compiler`] (feature `compiler`) turns source into a
//!   [`Program`](bytecode::Program), with the messages of the original. What the
//!   host supplies is declared in a [`Registry`](compiler::Registry), and
//!   [`inno_decls`] fills one with everything that Inno Setup has.
//! * [`bytecode`] is the compiled form, with `to_bytes` and `from_bytes`.
//! * [`vm`] (feature `vm`) runs it. The functions of the host are behind a trait.

pub mod base;
pub mod builtins;
pub mod bytecode;
#[cfg(feature = "compiler")]
pub mod compiler;
pub mod inno_classes;
#[cfg(feature = "compiler")]
pub mod inno_decls;
pub mod text;
#[cfg(feature = "vm")]
pub mod vm;
