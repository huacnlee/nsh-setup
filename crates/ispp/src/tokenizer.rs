// Portions ported from Inno Setup (ISPP.CTokenizer.pas, ISPP.CTokenizer.Test.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Tokens of expressions.

use std::rc::Rc;

use crate::{
    consts::{EXPECTED_BUT_FOUND, msg},
    strutil::{from_utf16, parse_i64},
    value::{Exc, Result},
};

macro_rules! tokens {
    ($($name:ident = $desc:literal,)*) => {
        /// Kinds of tokens. Compound assignments are in the order of their operators, see [`Tok::assign_operator`].
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        #[repr(u8)]
        pub(crate) enum Tok { $($name),* }

        impl Tok {
            const ALL: &[Tok] = &[$(Tok::$name),*];
            fn description(self) -> &'static str {
                match self { $(Tok::$name => $desc),* }
            }
        }
    };
}

tokens! {
    Eof = "end of expression",
    Ident = "identifier",
    Number = "number",
    Str = "string literal",
    Greater = "right angle bracket (\">\")",
    Less = "left angle bracket (\"<\")",
    GreaterEqual = "greater-or-equal-to operator (\">=\")",
    LessEqual = "less-or-equal-to operator (\"<=\")",
    Equal = "equality operator (\"==\")",
    NotEqual = "inequality operator (\"!=\")",
    Or = "logical OR operator (\"||\")",
    And = "logical AND operator (\"&&\")",
    Add = "plus sign (\"+\")",
    Subtract = "minus sign (\"-\")",
    BwOr = "OR sign (\"|\")",
    Xor = "XOR operator (\"^\")",
    Mul = "star sign (\"*\")",
    Div = "slash (\"/\")",
    BwAnd = "AND sign (\"&\")",
    Shl = "SHL operator (\"<<\")",
    Shr = "SHR operator (\">>\")",
    Mod = "percent sign (\"%\")",
    Not = "exclamation sign (\"!\")",
    BwNot = "tilde (\"~\")",
    Assign = "equal sign (\"=\")",
    AgnAdd = "compound assignment operator (\"+=\")",
    AgnSub = "compound assignment operator (\"-=\")",
    AgnOr = "compound assignment operator (\"|=\")",
    AgnXor = "compound assignment operator (\"^=\")",
    AgnMul = "compound assignment operator (\"*=\")",
    AgnDiv = "compound assignment operator (\"/=\")",
    AgnAnd = "compound assignment operator (\"&=\")",
    AgnShl = "compound assignment operator (\"<<=\")",
    AgnShr = "compound assignment operator (\">>=\")",
    AgnMod = "compound assignment operator (\"%=\")",
    Inc = "increment operator (\"++\")",
    Dec = "decrement operator (\"--\")",
    OpenParen = "opening parenthesis (\"(\")",
    OpenBracket = "opening bracket (\"[\")",
    OpenBrace = "opening brace (\"{\")",
    CloseParen = "closing parenthesis (\")\")",
    CloseBracket = "closing bracket (\"]\")",
    CloseBrace = "closing brace (\"}\")",
    Period = "period (\".\")",
    Comma = "comma (\",\")",
    Colon = "colon (\":\")",
    Semicolon = "semicolon (\";\")",
    Question = "question sign (\"?\")",
    Ptr = "call-context-of operator (\"@\")",
}

impl Tok {
    /// The binary operator of an assignment. `Some(None)` for `=`, `None` if this is not an assignment.
    pub(crate) fn assign_operator(self) -> Option<Option<Tok>> {
        if self == Tok::Assign {
            return Some(None);
        }
        (Tok::AgnAdd..=Tok::AgnMod)
            .contains(&self)
            .then(|| Some(Tok::ALL[self as usize - Tok::AgnAdd as usize + Tok::Add as usize]))
    }
}

pub(crate) const EXPRESSION_START: &[Tok] = &[
    Tok::OpenParen,
    Tok::Ident,
    Tok::Number,
    Tok::Str,
    Tok::Not,
    Tok::BwNot,
    Tok::Add,
    Tok::Subtract,
    Tok::Inc,
    Tok::Dec,
    Tok::Ptr,
];

pub(crate) struct Tokenizer {
    text: Rc<[u16]>,
    escapes: bool,
    /// Offset added to the columns of errors. With `None`, no position is recorded.
    offset: Option<usize>,
    pos: usize,
    token: Tok,
    ident: String,
    peeked: Option<(Tok, String, usize)>,
    stored: usize,
}

fn is_blank(c: u16) -> bool {
    (1..=32).contains(&c)
}

impl Tokenizer {
    pub(crate) fn new(text: Rc<[u16]>, escapes: bool, offset: Option<usize>) -> Self {
        Tokenizer {
            text,
            escapes,
            offset,
            pos: 0,
            token: Tok::Eof,
            ident: String::new(),
            peeked: None,
            stored: 0,
        }
    }

    pub(crate) fn token(&self) -> Tok {
        self.token
    }

    pub(crate) fn token_string(&self) -> &str {
        &self.ident
    }

    /// The current position, in UTF-16 units. With a peeked token, it is still before that token.
    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    /// The remaining text, from the current position to the first NUL or the end.
    pub(crate) fn rest(&self) -> String {
        let r = &self.text[self.pos.min(self.text.len())..];
        from_utf16(r.split(|&c| c == 0).next().unwrap_or(r))
    }

    /// The character at `pos + i`; 0 past the end, as with a `PChar`.
    pub(crate) fn at(&self, i: usize) -> u16 {
        self.text.get(self.pos + i).copied().unwrap_or(0)
    }

    fn at_is(&self, i: usize, c: char) -> bool {
        self.at(i) == c as u16
    }

    pub(crate) fn skip_controls(&mut self) {
        while is_blank(self.at(0)) {
            self.pos += 1;
        }
    }

    pub(crate) fn error<T>(&self, msg: impl Into<String>) -> Result<T> {
        let pos = self.offset.map_or(0, |o| (o + self.pos + 1) as u32);
        Err(Exc::Parse {
            msg: msg.into(),
            pos,
        })
    }

    fn skip_blanks(&mut self) -> Result<()> {
        loop {
            self.skip_controls();
            if !(self.at_is(0, '/') && self.at_is(1, '*')) {
                return Ok(());
            }
            self.pos += 2;
            while !(self.at_is(0, '*') && self.at_is(1, '/')) {
                if self.at(0) == 0 {
                    return self.error("Unterminated comment");
                }
                self.pos += 1;
            }
            self.pos += 2;
        }
    }

    fn unterminated(&self) -> Result<()> {
        if self.at(0) == 0 {
            self.error("Unterminated string")
        } else {
            Ok(())
        }
    }

    fn escaped_string(&mut self, quote: u16) -> Result<Vec<u16>> {
        let mut out = Vec::new();
        loop {
            self.pos += 1;
            loop {
                while !(self.at(0) == 0 || self.at_is(0, '\\') || self.at(0) == quote) {
                    out.push(self.at(0));
                    self.pos += 1;
                }
                self.unterminated()?;
                if self.at(0) == quote {
                    self.pos += 1;
                    break;
                }
                self.pos += 1;
                self.unterminated()?;
                let c = self.at(0);
                let numeric = match u8::try_from(c) {
                    Ok(b'0'..=b'7') => Some((8, 3)),
                    Ok(b'x') => {
                        self.pos += 1;
                        Some((16, 2))
                    }
                    _ => None,
                };
                if let Some((radix, max)) = numeric {
                    let mut v = 0u8;
                    for _ in 0..max {
                        let digit =
                            char::from_u32(self.at(0).into()).and_then(|c| c.to_digit(radix));
                        let Some(d) = digit else { break };
                        v = v.wrapping_mul(radix as u8).wrapping_add(d as u8);
                        self.pos += 1;
                        self.unterminated()?;
                    }
                    out.push(v.into());
                    // If the text ends right after "\x", the original reports it as unterminated in the next round
                    continue;
                }
                out.push(match u8::try_from(c) {
                    Ok(b'a') => 7,
                    Ok(b'b') => 8,
                    Ok(b'f') => 12,
                    Ok(b'n') => 10,
                    Ok(b'r') => 13,
                    Ok(b't') => 9,
                    Ok(b'v') => 11,
                    _ => c,
                });
                self.pos += 1;
            }
            // Adjacent strings with the same kind of quotes are concatenated
            self.skip_blanks()?;
            if self.at(0) != quote {
                return Ok(out);
            }
        }
    }

    fn pascal_string(&mut self, quote: u16) -> Result<Vec<u16>> {
        let mut out = Vec::new();
        self.pos += 1;
        loop {
            while self.at(0) != 0 && self.at(0) != quote {
                out.push(self.at(0));
                self.pos += 1;
            }
            self.unterminated()?;
            self.pos += 1;
            if self.at(0) != quote {
                return Ok(out);
            }
            out.push(quote);
            self.pos += 1;
        }
    }

    fn take_while(&mut self, f: impl Fn(u8) -> bool) -> String {
        let start = self.pos;
        while u8::try_from(self.at(0)).is_ok_and(|b| b != 0 && f(b)) {
            self.pos += 1;
        }
        from_utf16(&self.text[start..self.pos])
    }

    fn scan(&mut self) -> Result<(Tok, String)> {
        self.skip_blanks()?;
        let code = self.at(0);
        let c = char::from_u32(code.into())
            .filter(char::is_ascii)
            .unwrap_or('\u{FFFD}');
        match c {
            '\0' => return Ok((Tok::Eof, self.ident.clone())),
            'A'..='Z' | 'a'..='z' | '_' => {
                return Ok((
                    Tok::Ident,
                    self.take_while(|b| b.is_ascii_alphanumeric() || b == b'_'),
                ));
            }
            '0'..='9' => {
                let s = self.take_while(|b| b.is_ascii_hexdigit() || matches!(b, b'x' | b'X'));
                self.take_while(|b| matches!(b, b'l' | b'L' | b'u' | b'U'));
                return Ok((Tok::Number, s));
            }
            '"' | '\'' => {
                let s = if self.escapes {
                    self.escaped_string(code)?
                } else {
                    self.pascal_string(code)?
                };
                return Ok((Tok::Str, from_utf16(&s)));
            }
            _ => {}
        }
        const SYMBOLS: &[(&str, Tok)] = &[
            ("<<=", Tok::AgnShl),
            (">>=", Tok::AgnShr),
            ("!=", Tok::NotEqual),
            ("&&", Tok::And),
            ("&=", Tok::AgnAnd),
            ("||", Tok::Or),
            ("|=", Tok::AgnOr),
            ("^=", Tok::AgnXor),
            ("==", Tok::Equal),
            (">>", Tok::Shr),
            (">=", Tok::GreaterEqual),
            ("<<", Tok::Shl),
            ("<=", Tok::LessEqual),
            ("+=", Tok::AgnAdd),
            ("++", Tok::Inc),
            ("-=", Tok::AgnSub),
            ("--", Tok::Dec),
            ("/=", Tok::AgnDiv),
            ("%=", Tok::AgnMod),
            ("*=", Tok::AgnMul),
            ("!", Tok::Not),
            ("&", Tok::BwAnd),
            ("|", Tok::BwOr),
            ("^", Tok::Xor),
            ("=", Tok::Assign),
            (">", Tok::Greater),
            ("<", Tok::Less),
            ("+", Tok::Add),
            ("-", Tok::Subtract),
            ("/", Tok::Div),
            ("%", Tok::Mod),
            ("*", Tok::Mul),
            ("?", Tok::Question),
            (":", Tok::Colon),
            (";", Tok::Semicolon),
            (",", Tok::Comma),
            (".", Tok::Period),
            ("~", Tok::BwNot),
            ("(", Tok::OpenParen),
            ("[", Tok::OpenBracket),
            ("{", Tok::OpenBrace),
            (")", Tok::CloseParen),
            ("]", Tok::CloseBracket),
            ("}", Tok::CloseBrace),
            ("@", Tok::Ptr),
        ];
        for (s, tok) in SYMBOLS {
            if s.bytes().enumerate().all(|(i, b)| self.at(i) == b.into()) {
                self.pos += s.len();
                return Ok((*tok, self.ident.clone()));
            }
        }
        // Show a surrogate pair as its character, and anything else as a single code unit like the original
        let pair = [code, self.at(1)];
        let shown = String::from_utf16(&pair[..1])
            .or_else(|_| String::from_utf16(&pair))
            .unwrap_or_else(|_| '\u{FFFD}'.into());
        self.error(format!(
            "Illegal character in input file: '{shown}' (0x{code:02X})"
        ))
    }

    pub(crate) fn peek(&mut self) -> Result<Tok> {
        if let Some((t, ..)) = &self.peeked {
            return Ok(*t);
        }
        let start = self.pos;
        let (tok, ident) = self.scan()?;
        self.peeked = Some((tok, ident, self.pos));
        self.pos = start;
        Ok(tok)
    }

    pub(crate) fn next(&mut self) -> Result<Tok> {
        self.peek()?;
        if let Some((tok, ident, pos)) = self.peeked.take() {
            self.token = tok;
            self.ident = ident;
            self.pos = pos;
        }
        Ok(self.token)
    }

    pub(crate) fn token_int(&self) -> Result<i64> {
        match parse_i64(&self.ident) {
            Some(v) => Ok(v),
            None => self.error("Cannot convert to integer"),
        }
    }

    pub(crate) fn store(&mut self) {
        self.stored = self.pos;
    }

    pub(crate) fn restore(&mut self) {
        self.set_pos(self.stored);
    }

    pub(crate) fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
        self.peeked = None;
    }

    pub(crate) fn expect(&mut self, expected: &[Tok]) -> Result<Tok> {
        let tok = self.next()?;
        if expected.contains(&tok) {
            return Ok(tok);
        }
        let mut names = Vec::new();
        let any_expr = EXPRESSION_START.iter().all(|t| expected.contains(t));
        if any_expr {
            names.push("expression");
        }
        names.extend(
            Tok::ALL
                .iter()
                .filter(|t| expected.contains(t) && !(any_expr && EXPRESSION_START.contains(t)))
                .map(|t| t.description()),
        );
        let list = match names.as_slice() {
            [a, b] => format!("{a} or {b}"),
            [head @ .., last] if head.len() > 1 => format!("{}, or {last}", head.join(", ")),
            other => other.concat(),
        };
        let found = match tok {
            Tok::Ident => format!("identifier \"{}\"", self.ident),
            Tok::Number => {
                let v = self.token_int()?;
                format!("number {v} (0x{v:02X})")
            }
            t => t.description().to_owned(),
        };
        let text = msg!(EXPECTED_BUT_FOUND, list, found);
        let mut c = text.chars();
        let first = c.next().map(|c| c.to_ascii_uppercase());
        self.error(first.into_iter().chain(c).collect::<String>())
    }

    pub(crate) fn end_of_expr(&mut self) -> Result<()> {
        self.expect(&[Tok::Eof, Tok::Semicolon]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    //! The cases are ported from `ISPP.CTokenizer.Test.pas`.
    use super::*;

    fn new(s: &str, escapes: bool) -> Tokenizer {
        Tokenizer::new(s.encode_utf16().collect(), escapes, Some(0))
    }

    fn all(s: &str) -> Vec<Tok> {
        let mut t = new(s, true);
        std::iter::from_fn(|| Some(t.next().unwrap()).filter(|t| *t != Tok::Eof)).collect()
    }

    fn strings(s: &str, escapes: bool) -> Vec<String> {
        let mut t = new(s, escapes);
        let mut out = Vec::new();
        while t.next().unwrap() != Tok::Eof {
            out.push(t.token_string().to_owned());
        }
        out
    }

    fn error_at(s: &str, escapes: bool) -> (u32, String) {
        let mut t = new(s, escapes);
        loop {
            match t.next() {
                Ok(Tok::Eof) => panic!("no error in {s}"),
                Ok(_) => {}
                Err(Exc::Parse { msg, pos }) => return (pos, msg),
                Err(e) => panic!("{e:?}"),
            }
        }
    }

    #[test]
    fn single_tokens() {
        assert!(all("").is_empty() && all("   \t\r\n").is_empty());
        use Tok::*;
        for (s, t) in [
            ("(", OpenParen),
            ("[", OpenBracket),
            ("{", OpenBrace),
            (")", CloseParen),
            ("]", CloseBracket),
            ("}", CloseBrace),
            (".", Period),
            (",", Comma),
            (":", Colon),
            (";", Semicolon),
            ("?", Question),
            ("@", Ptr),
            ("~", BwNot),
            ("+", Add),
            ("++", Inc),
            ("+=", AgnAdd),
            ("-", Subtract),
            ("--", Dec),
            ("-=", AgnSub),
            ("*", Mul),
            ("*=", AgnMul),
            ("/", Div),
            ("/=", AgnDiv),
            ("%", Mod),
            ("%=", AgnMod),
            ("&", BwAnd),
            ("&&", And),
            ("&=", AgnAnd),
            ("|", BwOr),
            ("||", Or),
            ("|=", AgnOr),
            ("^", Xor),
            ("^=", AgnXor),
            ("!", Not),
            ("!=", NotEqual),
            ("=", Assign),
            ("==", Equal),
            ("<", Less),
            ("<=", LessEqual),
            ("<<", Shl),
            ("<<=", AgnShl),
            (">", Greater),
            (">=", GreaterEqual),
            (">>", Shr),
            (">>=", AgnShr),
        ] {
            assert_eq!(all(s), [t], "{s}");
        }
        assert_eq!(
            all("foo(1, 2) + bar.baz[3]; ?:"),
            [
                Ident,
                OpenParen,
                Number,
                Comma,
                Number,
                CloseParen,
                Add,
                Ident,
                Period,
                Ident,
                OpenBracket,
                Number,
                CloseBracket,
                Semicolon,
                Question,
                Colon
            ]
        );
    }

    #[test]
    fn compound_assignment_mapping() {
        use Tok::*;
        for (a, b) in [
            (AgnAdd, Add),
            (AgnSub, Subtract),
            (AgnOr, BwOr),
            (AgnXor, Xor),
            (AgnMul, Mul),
            (AgnDiv, Div),
            (AgnAnd, BwAnd),
            (AgnShl, Shl),
            (AgnShr, Shr),
            (AgnMod, Mod),
        ] {
            assert_eq!(a.assign_operator(), Some(Some(b)));
        }
        assert_eq!(Assign.assign_operator(), Some(None));
        assert_eq!(Equal.assign_operator(), None);
    }

    #[test]
    fn values() {
        assert_eq!(strings("_foo123 BAR_baz", true), ["_foo123", "BAR_baz"]);
        assert_eq!(
            strings("123 0x1A 0XFFul 42L", true),
            ["123", "0x1A", "0XFF", "42"]
        );
        assert_eq!(strings(r#""abc"  "def""#, true), ["abcdef"]);
        assert_eq!(
            strings(r#""hello" 'single-quoted' "a""b"  "a""""#, false),
            ["hello", "single-quoted", "a\"b", "a\""]
        );
        assert_eq!(strings(r#""a\nb""#, true), ["a\nb"]);
        assert_eq!(
            strings(r#""\a\b\f\n\r\t\v""#, true),
            ["\x07\x08\x0C\n\r\t\x0B"]
        );
        assert_eq!(strings(r#""\x41\x42\x4a""#, true), ["ABJ"]);
        assert_eq!(strings(r#""\101\102""#, true), ["AB"]);
        assert_eq!(strings(r#""\\\"\'""#, true), ["\\\"'"]);
        assert_eq!(strings(r#""""#, true), [""]);
        assert_eq!(strings("a/* a * b **/b", true), ["a", "b"]);
        // Octal overflows at a byte
        assert_eq!(strings(r#""\501""#, true), ["A"]);
    }

    #[test]
    fn expect_and_int() {
        let mut t = new("alpha 123", true);
        assert_eq!(t.expect(&[Tok::Ident]).unwrap(), Tok::Ident);
        assert_eq!(t.expect(&[Tok::Number]).unwrap(), Tok::Number);
        assert_eq!(t.token_int().unwrap(), 123);
        assert_eq!(t.expect(&[Tok::Eof]).unwrap(), Tok::Eof);
        let mut t = new("4294967296 12AB", true);
        t.next().unwrap();
        assert_eq!(t.token_int().unwrap(), 4294967296);
        t.next().unwrap();
        assert!(t.token_int().is_err());
        let mut t = new("foo;", true);
        t.next().unwrap();
        t.end_of_expr().unwrap();
        assert_eq!(t.token(), Tok::Semicolon);
    }

    #[test]
    fn error_positions() {
        for (s, escapes, pos) in [
            ("$", true, 1),
            ("a$", true, 2),
            ("  $", true, 3),
            ("\"abc", true, 5),
            ("'abc", true, 5),
            ("\"\\", true, 3),
            ("\"\\x", true, 4),
            ("\"abc", false, 5),
            ("\"a\"\"", false, 5),
            ("/* abc", true, 7),
        ] {
            assert_eq!(error_at(s, escapes).0, pos, "{s}");
        }
        assert_eq!(
            error_at("$", true).1,
            "Illegal character in input file: '$' (0x24)"
        );
        assert_eq!(
            error_at("中", true).1,
            "Illegal character in input file: '中' (0x4E2D)"
        );
    }

    #[test]
    fn expected_messages() {
        let err = |s: &str, e: &[Tok]| match new(s, true).expect(e) {
            Err(Exc::Parse { msg, .. }) => msg,
            r => panic!("{r:?}"),
        };
        assert_eq!(
            err("5", &[Tok::Ident]),
            "Identifier expected but number 5 (0x05) found"
        );
        assert_eq!(
            err("abc", &[Tok::Comma, Tok::CloseParen]),
            "Closing parenthesis (\")\") or comma (\",\") expected but identifier \"abc\" found"
        );
        assert_eq!(
            err(")", EXPRESSION_START),
            "Expression expected but closing parenthesis (\")\") found"
        );
        assert_eq!(
            err("(", &[Tok::Eof, Tok::Subtract, Tok::Semicolon]),
            "End of expression, minus sign (\"-\"), or semicolon (\";\") expected but opening parenthesis (\"(\") found"
        );
    }

    #[test]
    fn peek_store_restore() {
        let mut t = new("foo bar", true);
        assert_eq!(t.peek().unwrap(), Tok::Ident);
        assert_eq!(t.pos(), 0);
        t.next().unwrap();
        assert_eq!(t.token_string(), "foo");
        let mut t = new("a b c", true);
        t.next().unwrap();
        t.store();
        t.next().unwrap();
        t.peek().unwrap();
        t.restore();
        t.next().unwrap();
        assert_eq!(t.token_string(), "b");
        t.next().unwrap();
        t.peek().unwrap();
        t.set_pos(2);
        t.next().unwrap();
        assert_eq!(t.token_string(), "b");
    }
}
