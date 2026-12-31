//! The expression language.

use crate::common::*;

fn check(cases: &[(&str, &str)]) {
    for (e, v) in cases {
        assert_eq!(eval(e), *v, "{e}");
    }
}

#[test]
fn literals() {
    check(&[
        ("0x1F", "31"),
        ("5L + 5UL", "10"),
        ("0xFFFFFFFFFFFFFFFF", "-1"),
        ("'it''s' + \" say \"\"x\"\"\"", "it's say \"x\""),
        ("\"a'b\" + 'a\"b'", "a'ba\"b"),
        ("'é' + 'ж'", "éж"),
    ]);
}

#[test]
fn operators() {
    check(&[
        ("1 + 2 * 3 - 4 / 2 % 3", "5"),
        ("(1 + 2) * 3", "9"),
        ("-7 / 2", "-3"),
        ("-7 % 3", "-1"),
        ("1 << 4 | 3 & 2 ^ 1", "19"),
        ("~0", "-1"),
        ("!5 + !0", "1"),
        ("1 < 2 && 2 <= 2 && 3 > 2 && 3 >= 3 && 1 != 2", "1"),
        ("0 || 'x' == 'X'", "1"),
        ("'a' < 'B'", "1"),
        ("'a' + 'b'", "ab"),
        ("0 ? 'a' : 1 ? 'b' : 'c'", "b"),
        ("(1, 2, 3)", "3"),
        ("MaxInt + 1 == MinInt", "1"),
        ("NULL + 1", "1"),
        ("NULL + 'x'", "x"),
    ]);
}

#[test]
fn assignment() {
    assert_eq!(
        lines(
            "#define A 5\n#expr A += 3, A *= 2, A -= 1, A /= 3, A <<= 2, A |= 3, A &= 22, A %= 15\n#emit A"
        ),
        ["7"]
    );
    assert_eq!(
        lines("#define A 5\n{#A++}{#A}{#(++A)}{#A--}{#--A}"),
        ["56775"]
    );
    assert_eq!(
        lines("#define A\n#define B\n#expr A = B = 4\n{#A}{#B}"),
        ["44"]
    );
    assert_eq!(
        fail("#expr 5 = 6"),
        "Left side cannot be assigned to (expression is not an l-value)."
    );
}

#[test]
fn short_circuit() {
    let count = "#define N 0\n#define Inc() N++, 0\n";
    assert_eq!(
        lines(&format!(
            "{count}#expr 0 && Inc()\n#expr 1 || Inc()\n#emit N"
        )),
        ["0"]
    );
    assert_eq!(
        lines(&format!(
            "{count}#pragma parseroption -b-\n#expr 0 && Inc()\n#emit N"
        )),
        ["1"]
    );
    assert_eq!(lines(&format!("{count}#expr 0 * Inc()\n#emit N")), ["1"]);
    assert_eq!(
        lines(&format!(
            "{count}#pragma parseroption -m+\n#expr 0 * Inc()\n#emit N"
        )),
        ["0"]
    );
    assert_eq!(
        lines(&format!("{count}#expr 1 ? 0 : Inc()\n#emit N")),
        ["0"]
    );
}

#[test]
fn documented_functions() {
    assert_eq!(
        lines(
            "#define Apply(func Callback, str Value) Callback(Value)\n\
               #define Decorate(str S) \"(\" + S + \")\"\n#emit Apply(@Decorate, \"hello\")\n\
               #emit Apply(@UpperCase, \"hello\")"
        ),
        ["(hello)", "HELLO"]
    );
    assert_eq!(
        lines(
            "#dim MyData[3] {10, 20, 30}\n#define Sum3(array A) A[0] + A[1] + A[2]\n\
               #emit Sum3(@MyData)\n#define GetDim(array A) DimOf(A)\n#emit GetDim(@MyData)"
        ),
        ["60", "3"]
    );
    let f = "#define MyFunction(int A = 2, int B = 2) A + B\n#define MyVar\n";
    for (call, v) in [
        ("MyFunction(A = 5, B = 10)", "15"),
        ("MyFunction(B = 3)", "5"),
        ("MyFunction(B = 10, A = 5)", "15"),
        ("MyFunction()", "4"),
        ("MyFunction", "4"),
        ("MyFunction((MyVar = 5), 10) + MyVar", "20"),
        ("MyFunction((1, 5), 10)", "15"),
    ] {
        assert_eq!(lines(&format!("{f}#emit {call}")), [v], "{call}");
    }
}

#[test]
fn macro_parameters() {
    assert_eq!(
        lines("#define Inc(*X) X = X + 1\n#define V 1\n#expr Inc(V)\n#emit V"),
        ["2"]
    );
    assert_eq!(
        fail("#define Inc(*X) X = 1\n#expr Inc(5)"),
        "L-value required for by-reference parameter X."
    );
    assert_eq!(
        fail("#define F(X) X\n#emit F()"),
        "Required parameter X missing."
    );
    assert_eq!(
        fail("#define F(X) X\n#emit F(1, 2)"),
        "Too many actual parameters."
    );
    // Local is separate for each call
    assert_eq!(
        lines("#define F(int N) Local[0] = N, N > 0 ? F(N - 1) : 0, Local[0]\n#emit F(3)"),
        ["3"]
    );
    assert_eq!(
        lines("#define Fact(int N) N < 2 ? 1 : N * Fact(N - 1)\n#emit Fact(10)"),
        ["3628800"]
    );
}

#[test]
fn runaway_recursion_is_an_error() {
    for src in [
        "#define F(X) F(X + 1)\n#emit F(1)",
        "#sub S\n#call S\n#endsub\n#call S",
    ] {
        assert!(fail(src).contains("Stack overflow"), "{src}");
    }
    let deep = format!("#emit {}1{}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(fail(&deep).contains("Stack overflow"));
}

#[test]
fn special_functions() {
    assert_eq!(
        lines(
            "#define V 1\n#define S 'x'\n#define N\n#define M() 1\n#dim A[2]\n\
               {#TypeOf(Nope)}{#TypeOf(N)}{#TypeOf(V)}{#TypeOf(S)}{#TypeOf(M)}{#TypeOf(Copy)}{#TypeOf(A)}\n\
               {#Defined V}{#Defined(V)}{#Defined Nope}{#DimOf A}{#DimOf(V)}"
        ),
        ["0123456", "11020"]
    );
}

#[test]
fn predefined_variables() {
    let t = Temp::new();
    t.file(
        "sub/inc.iss",
        "{#__FILENAME__}|{#__LINE__}|{#__PATHFILENAME__ == __DIR__ + '\\inc.iss'}\n",
    );
    assert_eq!(
        t.lines("#include \"sub\\inc.iss\"\n[{#__FILENAME__}{#__DIR__}]{#__LINE__}\n{#__COUNTER__}{#__COUNTER__}"),
        ["inc.iss|1|1", "[]2", "01"]
    );
    assert_eq!(
        eval("Defined(ISPP_INVOKED) + Defined(WINDOWS) + Defined(__WIN32__) + Defined(UNICODE)"),
        "4"
    );
}

#[test]
fn errors() {
    for (src, msg) in [
        ("#emit Nope", "Undeclared identifier: Nope."),
        ("#emit 1 / 0", "Division by zero."),
        ("#emit 'a' + 1", ""),
        ("#emit 1 2", ""),
        ("#emit (1", ""),
        ("#emit 'abc", "Unterminated string."),
        ("#emit /* x", ""),
        ("#emit $", ""),
    ] {
        let m = fail(src);
        assert!(msg.is_empty() || m == msg, "{src}: {m}");
    }
}
