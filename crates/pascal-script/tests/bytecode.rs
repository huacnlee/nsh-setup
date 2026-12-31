//! Bytes which are no program, or a broken one.

#![cfg(all(feature = "compiler", feature = "vm"))]

mod common;

use common::Printer;
use pascal_script::{
    bytecode::{ConstData, LoadError, Op, Proc, ProcKind, Program},
    vm::{Error, Host, StartError, Value, Vm},
};

/// Has all the ways in which a program goes on, and ends.
const SOURCE: &str = "type TE = (eA, eB); TRec = record A: Integer; S: String; L: array of Integer; end; TF = function(N: Integer): Int64;
var G: TRec; V: Variant; F: array[0..3] of Double; E: set of TE;
function Fact(N: Integer): Int64;
begin if N < 2 then Result := 1 else Result := N * Fact(N - 1); end;
procedure P(var R: TRec; const S: String);
var I: Integer;
begin
  SetArrayLength(R.L, 5);
  for I := 0 to 4 do R.L[I] := I * I;
  R.S := R.S + S;
  with R do A := L[3];
  Swap(R.A, R.L[1]);
end;
var I: Integer; Q: TF;
begin
  try P(G, 'abc'); P(G, 'x'); Fail('no'); except Print(GetExceptionMessage); finally Print(G.S); end;
  V := G.A; V := V + 1.5; PrintV(V);
  Q := @Fact; Print(IntToStr(Q(10)));
  E := [eB]; if eB in E then F[2] := 1.5;
  case 2 of 1: ; 2: Print('two'); else Print('other'); end;
  Print(Copy('hello', 2, 3) + IntToStr(Pos('l', 'hello')));
  repeat I := I + 1; if I = 3 then Continue; until I > 5;
  Dump([1, 'a', 2.5, True]);
end.";

/// Has no loops, so that a change which makes one can be told.
const STRAIGHT: &str = "type TE = (eA, eB); TRec = record A: Integer; S: String; L: array of Integer; end; TF = function(N: Integer): Int64;
var G: TRec; V: Variant; F: array[0..3] of Double; E: set of TE; C: Currency;
  Q: TF; W: WideString; A: AnsiString; I: Integer;
procedure P(var R: TRec; const S: String);
var I: Integer;
begin
  SetArrayLength(R.L, 5); I := 3; R.L[I] := I * I; R.S := R.S + S;
  with R do A := L[3];
  Swap(R.A, R.L[1]);
  if R.A > 100 then Exit;
end;
function Twice(N: Integer): Int64;
begin Result := N * 2; end;
begin
  try P(G, 'abc'); P(G, 'x'); Fail('no'); except Print(GetExceptionMessage); finally Print(G.S); end;
  try V := G.A; V := V + 1.5; PrintV(V); finally V := Null; end;
  Q := @Twice; Print(IntToStr(Q(10))); C := 1.25; C := -C * 2; F[1] := C;
  E := [eB]; if eB in E then F[2] := 1.5; E := E + [eA] - [eB];
  case 2 of 1: ; 2: Print('two'); else Print('other'); end;
  Print(Copy('hello', 2, 3) + IntToStr(Pos('l', 'hello')));
  A := 'x'; W := A + 'y'; W[1] := 'z'; Insert('q', W, 2); Delete(W, 1, 1); Print(W);
  I := not I; I := I shl 3 or 5; I := I div 3; Inc(I);
  Dump([1, 'a', 2.5, True, W]); Print(Join(['a', 'b']));
  V := ['a', 1]; I := StrToIntDef('12', 0);
end.";

/// Whether the program surely ends: it only goes forward, and only calls
/// procedures which come later.
fn ends(program: &Program) -> bool {
    let no_pointer_to_main = !program
        .consts
        .iter()
        .any(|c| matches!(c.data, ConstData::Proc(0)));
    let forward = program
        .procs
        .iter()
        .enumerate()
        .all(|(own, p)| match &p.kind {
            ProcKind::Script { code, .. } => code.iter().enumerate().all(|(i, op)| match op {
                Op::Jump(t) | Op::JumpIfTrue(t) | Op::JumpIfFalse(t) => *t as usize > i,
                Op::Try {
                    finally,
                    except,
                    finally2,
                    end,
                } => [finally, except, finally2, end]
                    .iter()
                    .all(|t| **t as usize > i),
                Op::Call(p) => *p as usize > own,
                Op::CallPtr { .. } => own == 0,
                _ => true,
            }),
            ProcKind::Import(_) => true,
        });
    no_pointer_to_main && forward
}

fn bytes() -> Vec<u8> {
    common::program(SOURCE).to_bytes()
}

#[test]
fn headers() {
    assert!(matches!(
        Program::from_bytes(b""),
        Err(LoadError::InvalidHeader | LoadError::UnexpectedEof)
    ));
    assert!(matches!(
        Program::from_bytes(b"IFPS1234"),
        Err(LoadError::InvalidHeader)
    ));
    let good = bytes();
    let mut version = good.clone();
    version[4] ^= 0x40;
    assert!(matches!(
        Program::from_bytes(&version),
        Err(LoadError::Version(_))
    ));
    let mut host = Printer::default();
    assert!(matches!(
        Vm::from_bytes(&version, &mut host),
        Err(StartError::Load(LoadError::Version(_)))
    ));
    let mut long = good.clone();
    long.push(0);
    assert!(Program::from_bytes(&long).is_err(), "bytes after the end");
}

#[test]
fn every_prefix_is_an_error() {
    let good = bytes();
    for n in 0..good.len() {
        assert!(
            Program::from_bytes(&good[..n]).is_err(),
            "{n} of {}",
            good.len()
        );
    }
}

fn random(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed as usize
}

/// Calls `test` with copies of the bytes which have some of them changed.
fn damage(good: &[u8], mut test: impl FnMut(&[u8])) {
    for at in 0..good.len() {
        for value in [
            0,
            1,
            2,
            5,
            0x7F,
            0x80,
            0xFF,
            good[at] ^ 1,
            good[at].wrapping_add(1),
        ] {
            let mut b = good.to_vec();
            b[at] = value;
            test(&b);
        }
    }
    let seed = &mut 7;
    for _ in 0..20_000 {
        let mut b = good.to_vec();
        for _ in 0..2 + random(seed) % 4 {
            let at = random(seed) % b.len();
            b[at] = random(seed) as u8;
        }
        test(&b);
    }
}

#[test]
fn broken_programs_load_or_not() {
    let mut loaded = 0;
    damage(&bytes(), |b| {
        if let Ok(program) = Program::from_bytes(b) {
            // What was read can be written again.
            assert!(Program::from_bytes(&program.to_bytes()).is_ok());
            loaded += 1;
        }
    });
    assert!(loaded > 1000, "{loaded}");
}

/// A broken program which loads runs to its end or to an error, and does not take
/// the process down.
#[test]
fn broken_programs_do_not_panic() {
    let program = common::program(STRAIGHT);
    assert!(ends(&program));
    let mut host = Printer::default();
    let mut vm = Vm::new(program.clone(), &mut host).unwrap();
    vm.run_main(&mut host)
        .unwrap_or_else(|e| panic!("{e} {:?}", e.location));

    let (mut good, mut bad) = (0, 0);
    damage(&program.to_bytes(), |b| {
        let Ok(program) = Program::from_bytes(b) else {
            return;
        };
        if ends(&program)
            && let Ok(mut vm) = Vm::new(program, &mut Lenient)
        {
            match vm.run_main(&mut Lenient) {
                Ok(()) => good += 1,
                Err(_) => bad += 1,
            }
        }
    });
    assert!(good > 500 && bad > 500, "{good} {bad}");
}

/// Takes any call with any arguments.
struct Lenient;

impl Host for Lenient {
    fn call_function(
        &mut self,
        _: &mut Vm,
        proc: &Proc,
        _: &mut [Value],
    ) -> Result<Option<Value>, Error> {
        match proc.name.as_str() {
            "Fail" => Err(Error::exception("no")),
            _ => Ok(None),
        }
    }
}
