//! What the language does, from source to output.

#![cfg(all(feature = "compiler", feature = "vm"))]

mod common;

use common::{run, run_result, stmts};

#[test]
fn hello() {
    assert_eq!(run("begin Print('Hello'); end."), "Hello");
}

#[test]
fn integers_wrap_at_their_width() {
    let out = stmts(
        "var B: Byte; S: ShortInt; W: Word; I: SmallInt; L: LongInt; C: Cardinal; Q: Int64; U: UInt64;",
        "B := 255; B := B + 1; Print(IntToStr(B));
         S := 127; S := S + 1; Print(IntToStr(S));
         W := 65535; W := W + 2; Print(IntToStr(W));
         I := -32768; I := I - 1; Print(IntToStr(I));
         L := 2147483647; L := L + 1; Print(IntToStr(L));
         C := 0; C := C - 1; Print(IntToStr(C));
         Q := 9223372036854775807; Q := Q + 1; Print(IntToStr(Q));
         U := 0; U := U - 1; Print(UIntToStr(U));",
    );
    assert_eq!(
        out,
        "0|-128|1|32767|-2147483648|4294967295|-9223372036854775808|18446744073709551615"
    );
}

#[test]
fn integer_operators() {
    let out = stmts(
        "var A, B: Integer;",
        "A := -7; B := 2;
         Print(IntToStr(A div B)); Print(IntToStr(A mod B)); Print(IntToStr(A shl 1));
         Print(IntToStr(A shr 28)); Print(IntToStr(A and 5)); Print(IntToStr(A or 1));
         Print(IntToStr(A xor 1)); Print(IntToStr(not A)); Print(IntToStr(-A));
         Print(IntToStr($FF)); Print(IntToStr(2 + 3 * 4 - 1));",
    );
    assert_eq!(out, "-3|-1|-14|15|1|-7|-8|6|7|255|13");
}

#[test]
fn reals() {
    let out = stmts(
        "var E: Extended; D: Double; S: Single; C: Currency; I: Integer;",
        "I := 3; E := I; E := E / 2; Print(FloatToStr(E));
         D := 0.1; D := D * 3; Print(FloatToStr(D));
         S := 0.5; S := S + 1; Print(FloatToStr(S));
         C := 1.23456; Print(FloatToStr(C));
         Print(FloatToStr(Sqrt(16))); Print(IntToStr(Round(2.5))); Print(IntToStr(Trunc(-2.7)));
         Print(FloatToStr(1 / 4)); Print(FloatToStr(1 / 4.0)); Print(FloatToStr(Abs(-1.5))); Print(FloatToStr(Int(3.9)));",
    );
    assert_eq!(out, "1.5|0.3|1.5|1.2346|4|2|-2|0|0.25|1.5|3");
}

#[test]
fn strings() {
    let out = stmts(
        "var S: String; A: AnsiString; C: Char; I: Integer;",
        "S := 'Hello' + ' ' + 'World'; Print(S);
         Print(Copy(S, 7, 5)); Print(IntToStr(Pos('World', S))); Print(IntToStr(Length(S)));
         Delete(S, 1, 6); Print(S); Insert('My ', S, 1); Print(S);
         C := S[1]; Print(C); S[1] := 'm'; Print(S);
         A := S; Print(A); A[2] := 'Y'; PrintAnsi(A);
         Print(Uppercase('abc') + LowerCase('DEF')); Print('[' + Trim('  x ') + ']');
         Print(StringOfChar('-', 3)); Print('it''s'); Print(#65#66 + 'C'#13#10);
         SetLength(S, 2); Print(S);
         S := ''; for I := 1 to 3 do S := S + IntToStr(I); Print(S);",
    );
    assert_eq!(
        out,
        "Hello World|World|7|11|World|My World|M|my World|my World|mY World|ABCdef|[x]|---|it's|ABC\r\n|mY|123"
            .replace("|mY|123", "|my|123")
    );
}

#[test]
fn unicode_strings_count_in_utf16() {
    let out = stmts(
        "var S: String; A: AnsiString;",
        "S := 'aé€'; Print(IntToStr(Length(S))); A := S; Print(IntToStr(Length(A)));
         Print(IntToStr(Ord(S[3]))); Print(IntToStr(Ord(A[3]))); Print(A); Print(#$20AC);",
    );
    assert_eq!(out, "3|3|8364|128|aé€|€");
}

#[test]
fn comparisons() {
    let out = stmts(
        "procedure T(B: Boolean); begin if B then Print('t') else Print('f'); end;",
        "T(1 < 2); T(2 <= 1); T('a' = 'a'); T('a' <> 'b'); T('ab' < 'b'); T(1.5 > 1);
         T(not (1 = 1)); T((1 = 1) and (2 = 3)); T((1 = 1) or (2 = 3)); T(True xor True);",
    );
    assert_eq!(out, "t|f|t|t|t|t|f|f|t|f");
}

#[test]
fn booleans_stop_early() {
    let out = stmts(
        "function F(R: Boolean; const S: String): Boolean; begin Print(S); Result := R; end;",
        "if F(False, 'a') and F(True, 'b') then Print('x');
         if F(True, 'c') or F(True, 'd') then Print('y');",
    );
    assert_eq!(out, "a|c|y");
}

#[test]
fn loops() {
    let out = stmts(
        "var I, N: Integer; B: Byte; E: (One, Two, Three);",
        "for I := 1 to 3 do Print(IntToStr(I));
         for I := 3 downto 2 do Print(IntToStr(I));
         for I := 2 to 1 do Print('never');
         N := 0; while N < 2 do begin Inc(N); Print('w' + IntToStr(N)); end;
         repeat Dec(N); if N = 1 then Continue; Print('r' + IntToStr(N)); until N <= 0;
         for I := 1 to 10 do begin if I = 2 then Continue; if I = 4 then Break; Print(IntToStr(I)); end;
         N := 0; for B := 250 to 255 do N := N + 1; Print(IntToStr(N));
         N := 0; for E := One to Three do N := N + Ord(E); Print(IntToStr(N));",
    );
    assert_eq!(out, "1|2|3|3|2|w1|w2|r0|1|3|6|3");
}

#[test]
fn case_statement() {
    let out = run("procedure P(I: Integer);
        begin
          case I of
            1: Print('one');
            2, 3: Print('few');
            4..6, 10: begin Print('some'); end;
          else
            Print('many');
            Print('!');
          end;
        end;
        procedure T(const S: String);
        begin
          case S of 'a': Print('A'); 'b', 'c': Print('BC'); end;
        end;
        begin P(1); P(3); P(5); P(10); P(7); T('a'); T('c'); T('z'); end.");
    assert_eq!(out, "one|few|some|some|many|!|A|BC");
}

#[test]
fn procedures() {
    let out = run("var G: Integer;
        function Fac(N: Integer): Integer; begin if N <= 1 then Result := 1 else Result := N * Fac(N - 1); end;
        procedure V(var X: Integer; out Y: String; const Z: Integer; W: Integer);
        begin X := X + Z; Y := 'out'; W := 100; end;
        function Odd(N: Integer): Boolean; forward;
        function Even(N: Integer): Boolean; begin if N = 0 then Result := True else Result := Odd(N - 1); end;
        function Odd(N: Integer): Boolean; begin if N = 0 then Result := False else Result := Even(N - 1); end;
        function Early(N: Integer): String; begin Result := 'a'; if N = 1 then Exit; Result := 'b'; end;
        function ByName: Integer; begin Result := 5; end;
        var S: String; I: Integer;
        begin
          Print(IntToStr(Fac(10))); I := 1; V(I, S, 2, I); Print(IntToStr(I) + S);
          if Even(10) then Print('even'); Print(Early(1) + Early(2)); Print(IntToStr(ByName + ByName()));
          V(G, S, 7, 0); Print(IntToStr(G));
        end.");
    assert_eq!(out, "3628800|3out|even|ab|10|7");
}

#[test]
fn records_and_arrays() {
    let out = run("type
          TPoint = record X, Y: Integer; Name: String; end;
          TGrid = array[1..2] of array[0..1] of Integer;
          TInts = array of Integer;
        var P, Q: TPoint; A: array of TPoint; S: array[0..2] of String; I: Integer; B, C: TInts;
          N: array of array of Integer;
        begin
          P.X := 1; P.Name := 'p'; Q := P; Q.X := 2; Print(IntToStr(P.X) + IntToStr(Q.X) + Q.Name);
          SetArrayLength(A, 2); A[1] := P; A[1].Y := 9; Print(IntToStr(A[1].Y) + IntToStr(A[0].Y));
          for I := 0 to 2 do S[I] := IntToStr(I * 2); Print(S[0] + S[1] + S[2]);
          Print(IntToStr(Low(S)) + IntToStr(High(S)) + IntToStr(GetArrayLength(A)) + IntToStr(High(A)));
          SetArrayLength(B, 2); B[0] := 5; C := B; C[0] := 6; Print(IntToStr(B[0]));
          SetArrayLength(C, 3); C[0] := 7; Print(IntToStr(B[0]) + IntToStr(Length(B)));
          SetArrayLength(N, 2); SetArrayLength(N[1], 3); N[1][2] := 4; Print(IntToStr(N[1][2]));
          with A[1] do begin X := 42; Name := 'w'; end; Print(IntToStr(A[1].X) + A[1].Name);
          B := [1, 2, 3]; Print(IntToStr(Length(B)) + IntToStr(B[2]));
        end.");
    assert_eq!(out, "12p|90|024|0221|6|62|4|42w|33");
}

#[test]
fn sets() {
    let out = run("type TE = (eA, eB, eC); TS = set of TE;
        var S, T: TS; C: Char;
        procedure P(B: Boolean); begin if B then Print('t') else Print('f'); end;
        begin
          S := [eA, eC]; P(eA in S); P(eB in S); T := S + [eB]; P(eB in T); T := T - [eA]; P(eA in T);
          P(S * T = [eC]); P(S <> T); T := [eA]; P(T <= S); P(S >= T); P(T >= S);
          Include(S, eB); P(eB in S); Exclude(S, eB); P(eB in S);
          C := 'x'; P(C in ['0', 'x']);
        end.");
    assert_eq!(out, "t|f|t|f|t|t|t|t|f|t|f|t");
}

#[test]
fn procedure_pointers() {
    let out = run(
        "type TF = function(A: Integer): Integer; TP = procedure(const S: String);
        var F: TF; P: TP; R: record F: TF; end; A: array[0..1] of TF;
        function Twice(A: Integer): Integer; begin Result := A * 2; end;
        function Thrice(A: Integer): Integer; begin Result := A * 3; end;
        procedure Say(const S: String); begin Print('say ' + S); end;
        function Apply(F: TF; A: Integer): Integer; begin Result := F(A); end;
        begin
          F := @Twice; Print(IntToStr(F(4))); Print(IntToStr(Apply(@Thrice, 4))); P := @Say; P('x');
          R.F := F; Print(IntToStr(R.F(5))); A[1] := @Thrice; Print(IntToStr(A[1](5)));
          if F <> nil then Print('set'); F := nil; if F = nil then Print('nil');
          
        end.",
    );
    assert_eq!(out, "8|12|say x|10|15|set|nil");
}

#[test]
fn exceptions() {
    let out = run("procedure Inner; begin try Fail('one'); finally Print('finally'); end; Print('never'); end;
        function F: Integer; begin Result := 1; try Result := 2; Exit; finally Result := Result + 5; Print('exit'); end; Result := 9; end;
        begin
          try Inner; except Print(GetExceptionMessage); end;
          try Print('ok'); except Print('never'); end;
          try try Fail('a'); except Fail('b' + GetExceptionMessage); end; except Print(GetExceptionMessage); end;
          try try Fail('x'); except Print('e'); RaiseLastException; end; except Print('again ' + GetExceptionMessage); end;
          try RaiseException(erCustomError, 'mine'); except Print(ExceptionParam); if ExceptionType = erCustomError then Print('custom'); end;
          Print(IntToStr(F));
          try Fail('z'); except Print('1'); finally Print('2'); end;
          try Print('0'); finally Print('3'); except Print('never'); end;
          Print(GetExceptionMessage);
        end.");
    assert_eq!(
        out,
        "finally|one|ok|ba|e|again x|mine|custom|exit|7|1|2|0|3|(There is no current exception)"
    );
}

#[test]
fn runtime_errors() {
    for (body, message) in [
        ("I := 0; I := 1 div I;", "Division by zero"),
        (
            "SetArrayLength(A, 2); A[2] := 1;",
            "Array index out of bounds (2). Length is 2.",
        ),
        (
            "I := -1; A[I] := 1;",
            "Array index out of bounds (-1). Length is 0.",
        ),
        (
            "I := 5; S[I] := 1;",
            "Static array index out of bounds (5). Length is 3.",
        ),
        ("T := 'abc'; T[4] := 'x';", "Out of string range"),
        ("StrToInt('1x');", "'1x' is not a valid integer value"),
        (
            "StrToFloat('1,x');",
            "'1,x' is not a valid floating point value",
        ),
        ("P();", "Null Pointer Exception"),
        ("Fail('from the host');", "from the host"),
        (
            "V := Null; I := V;",
            "Could not convert variant of type (Null) into type (Integer)",
        ),
        ("E := 0; E := 1 / E;", "Floating point division by zero"),
        ("Sqrt(-1);", "Invalid floating point operation"),
    ] {
        let decls = "type TP = procedure; var I: Integer; A: array of Integer; S: array[0..2] of Integer; T: String; V: Variant; E: Extended; P: TP;";
        let (_, error) = run_result(&format!("{decls}\nbegin\n  {body}\nend."));
        let error = error.unwrap_or_else(|| panic!("no error: {body}"));
        assert_eq!(error.message(), message, "{body}");
        assert_eq!(error.location.unwrap().line, 3, "{body}");
    }
}

#[test]
fn endless_recursion_is_an_error() {
    let (_, error) = run_result("procedure P; begin P; end; begin P; end.");
    assert_eq!(error.unwrap().message(), "Out Of Memory");
}

#[test]
fn variants() {
    let out = run("var V, W: Variant; I: Integer; S: String; A: array of Variant; T: TVariantArray;
        begin
          V := 5; W := V + 1; I := W; Print(IntToStr(I)); V := 'abc'; S := V + 'd'; Print(S);
          V := 1.5; PrintV(V); V := True; PrintV(V); Print(V);
          if VarIsNull(Null) then Print('null'); if VarIsEmpty(Unassigned) then Print('empty');
          V := 10; if V > 9 then Print('gt'); if VarType(V) = varInteger then Print('int');
          A := [1, 'two', 3.5]; V := A; PrintV(V); Print(VarArrayGet(V, 1)); VarArraySet('x', 0, V); PrintV(V);
          V := '42'; I := V; Print(IntToStr(I + 1)); V := 'x'; if V = 'x' then Print('same'); Print(IntToStr(Length(V)));
          if 1 in [1, 2] then Print('in');
        end.");
    assert_eq!(
        out,
        "6|abcd|Double(1.5)|Boolean(true)|True|null|empty|gt|int|[Integer(1) two Double(3.5)]|two|[x two Double(3.5)]|43|same|1|in"
    );
}

#[test]
fn labels() {
    let out = run("procedure P; label Again, Done; var I: Integer;
        begin I := 0; Again: I := I + 1; if I < 3 then goto Again; Print(IntToStr(I)); goto Done; Print('never'); Done: Print('done'); end;
        label L; begin P; goto L; Print('never'); L: Print('main'); end.");
    assert_eq!(out, "3|done|main");
}

#[test]
fn constants_and_types() {
    let out = run("const N = 3; M = N * 2 + 1; S = 'con' + 'st'; B = N > 2; F = 1.5; H = $1F; C = #9; X = -N;
        type TColor = (Red, Green, Blue); TNum = Integer; TName = String;
        var K: TColor; I: TNum; R: TName;
        begin
          Print(IntToStr(M) + S); if B then Print(FloatToStr(F)); Print(IntToStr(H) + C); Print(IntToStr(X));
          K := Blue; Print(IntToStr(Ord(K))); I := 7; R := 'n'; Print(R + IntToStr(I)); K := TColor(1); if K = Green then Print('green');
          Print(IntToStr(Ord('A'))); Print(Chr(66)); Print(Char('C'));
        end.");
    assert_eq!(out, "7const|1.5|31\t|-3|2|n7|green|65|B|C");
}

#[test]
fn open_arrays_and_references() {
    let out = run("function Sum(const A: array of Integer): Integer; var I: Integer; begin Result := 0; for I := 0 to GetArrayLength(A) - 1 do Result := Result + A[I]; end;
        var A: array[0..2] of Integer; D: array of Integer; X, Y: Integer; B: array of Integer;
        begin
          Print(IntToStr(Sum([1, 2, 3]))); A[0] := 4; Print(IntToStr(Sum(A))); SetArrayLength(D, 1); D[0] := 9; Print(IntToStr(Sum(D)));
          Dump([1, 'a', 2.5, True]); Print(Format('%d-%s', [5, 'xy'])); Print(Join(['a', 'b']));
          X := 1; Y := 2; Swap(X, Y); Print(IntToStr(X) + IntToStr(Y));
          SetArrayLength(B, 2); B[0] := 7; Swap(B[0], B[1]); Print(IntToStr(B[0]) + IntToStr(B[1]));
        end.");
    assert_eq!(
        out,
        "6|4|9|[S32:1 WideChar:97 Extended:2.5 U8:1]|5-xy|a+b|21|07"
    );
}
