// Portions ported from UniPs, the version of RemObjects Pascal Script in Inno Setup, and altered.
// See THIRD_PARTY_NOTICES.md.
// Copyright (C) 2000-2014 by Carlo Kok and RemObjects Software, LLC

//! The scanner, after `TPSPascalParser` in `uPSUtils.pas`.

use super::messages::{Error, Position};

macro_rules! tokens {
    (keywords { $($kw:ident $text:literal)* } others { $($other:ident)* }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Token { $($kw,)* $($other,)* }

        fn keyword(s: &str) -> Option<Token> {
            Some(match s { $($text => Token::$kw,)* _ => return None })
        }
    };
}

tokens! {
    keywords {
        And "AND" Array "ARRAY" As "AS" Begin "BEGIN" Case "CASE" Chr "CHR" Class "CLASS"
        Const "CONST" Constructor "CONSTRUCTOR" Destructor "DESTRUCTOR" IntDiv "DIV" Do "DO"
        DownTo "DOWNTO" Else "ELSE" End "END" Except "EXCEPT" Exit "EXIT" Export "EXPORT"
        External "EXTERNAL" Finalization "FINALIZATION" Finally "FINALLY" For "FOR"
        Forward "FORWARD" Function "FUNCTION" Goto "GOTO" If "IF"
        Implementation "IMPLEMENTATION" In "IN" Inherited "INHERITED"
        Initialization "INITIALIZATION" Interface "INTERFACE" Is "IS" Label "LABEL" Mod "MOD"
        Nil "NIL" Not "NOT" Of "OF" Or "OR" Ord "ORD" Out "OUT" Override "OVERRIDE"
        Private "PRIVATE" Procedure "PROCEDURE" Program "PROGRAM" Property "PROPERTY"
        Protected "PROTECTED" Public "PUBLIC" Published "PUBLISHED" Record "RECORD"
        Repeat "REPEAT" Set "SET" Shl "SHL" Shr "SHR" Then "THEN" To "TO" Try "TRY" Type "TYPE"
        Unit "UNIT" Until "UNTIL" Uses "USES" Var "VAR" Virtual "VIRTUAL" While "WHILE"
        With "WITH" Xor "XOR"
    }
    others {
        Eof Identifier Integer HexInt Real String Char
        Equal Greater GreaterEqual Less LessEqual NotEqual
        OpenRound CloseRound OpenBlock CloseBlock Comma Period TwoDots AddressOf Dereference
        Semicolon Colon Assignment Plus Minus Multiply Divide
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Lexer {
    src: Vec<u8>,
    pos: usize,
    len: usize,
    row: u32,
    last_enter: usize,
    pub token: Token,
    /// The text in capitals for an identifier, as it is for a literal, else
    /// empty.
    pub text: String,
    /// The text as it stands in the source, for identifiers and literals.
    pub original: String,
}

enum Scan {
    Token(Token),
    Skip,
    Error(Error),
}

impl Lexer {
    /// Nothing is read yet: call `next` for the first token. A NUL ends the
    /// source.
    pub(crate) fn new(src: &[u8]) -> Self {
        let end = src.iter().position(|&b| b == 0).unwrap_or(src.len());
        Lexer {
            src: src[..end].to_vec(),
            pos: 0,
            len: 0,
            row: 1,
            last_enter: 0,
            token: Token::Eof,
            text: String::new(),
            original: String::new(),
        }
    }

    pub(crate) fn position(&self) -> Position {
        Position {
            offset: self.pos as u32,
            row: self.row,
            col: (self.pos as u32)
                .wrapping_sub(self.last_enter as u32)
                .wrapping_add(1),
        }
    }

    fn at(&self, i: usize) -> u8 {
        self.src.get(i).copied().unwrap_or(0)
    }

    /// The bytes of the current token.
    pub(crate) fn raw(&self) -> &[u8] {
        &self.src[self.pos.min(self.src.len())..(self.pos + self.len).min(self.src.len())]
    }

    /// Goes to the next token. After an error the token is `Eof`.
    pub(crate) fn next(&mut self) -> Result<(), Error> {
        self.text.clear();
        self.original.clear();
        loop {
            self.pos += self.len;
            let start = self.pos;
            let mut ci = start;
            let scan = self.scan(&mut ci);
            self.len = ci - start;
            match scan {
                Scan::Skip => {}
                Scan::Error(e) => {
                    self.len = 0;
                    self.token = Token::Eof;
                    return Err(e);
                }
                Scan::Token(token) => {
                    self.token = token;
                    if matches!(
                        token,
                        Token::Identifier
                            | Token::Integer
                            | Token::HexInt
                            | Token::Real
                            | Token::String
                            | Token::Char
                    ) {
                        self.original = String::from_utf8_lossy(self.raw()).into_owned();
                        self.text = if token == Token::Identifier {
                            self.original.to_ascii_uppercase()
                        } else {
                            self.original.clone()
                        };
                    }
                    return Ok(());
                }
            }
        }
    }

    /// Counts a line end at `ci`, which stays on the last byte of it.
    fn line_end(&mut self, ci: &mut usize) {
        match self.at(*ci) {
            b'\r' => {
                self.row += 1;
                if self.at(*ci + 1) == b'\n' {
                    *ci += 1;
                }
                self.last_enter = *ci + 1;
            }
            b'\n' => {
                self.row += 1;
                self.last_enter = *ci + 1;
            }
            _ => {}
        }
    }

    fn scan(&mut self, ci: &mut usize) -> Scan {
        use Token::*;
        let one = |ci: &mut usize, t| {
            *ci += 1;
            Scan::Token(t)
        };
        let two = |ci: &mut usize, t| {
            *ci += 2;
            Scan::Token(t)
        };
        let next = self.at(*ci + 1);
        match self.at(*ci) {
            0 => Scan::Token(Eof),
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = *ci;
                while self.at(*ci).is_ascii_alphanumeric() || self.at(*ci) == b'_' {
                    *ci += 1;
                }
                let s = std::string::String::from_utf8_lossy(&self.src[start..*ci])
                    .to_ascii_uppercase();
                Scan::Token(keyword(&s).unwrap_or(Identifier))
            }
            b'$' => {
                *ci += 1;
                while self.at(*ci).is_ascii_hexdigit() {
                    *ci += 1;
                }
                Scan::Token(HexInt)
            }
            b'0'..=b'9' => {
                let mut real = false;
                while self.at(*ci).is_ascii_digit() {
                    *ci += 1;
                    if self.at(*ci) == b'.' && !real {
                        if self.at(*ci + 1) == b'.' {
                            break;
                        }
                        real = true;
                        *ci += 1;
                    }
                }
                let sign = matches!(self.at(*ci + 1), b'+' | b'-');
                if matches!(self.at(*ci), b'E' | b'e')
                    && self.at(*ci + 1 + sign as usize).is_ascii_digit()
                {
                    real = true;
                    *ci += 1 + sign as usize;
                    while self.at(*ci).is_ascii_digit() {
                        *ci += 1;
                    }
                }
                Scan::Token(if real { Real } else { Integer })
            }
            b'\'' => {
                *ci += 1;
                loop {
                    match self.at(*ci) {
                        0 | b'\r' | b'\n' => return Scan::Error(Error::String),
                        b'\'' if self.at(*ci + 1) == b'\'' => *ci += 1,
                        b'\'' => break,
                        _ => {}
                    }
                    *ci += 1;
                }
                *ci += 1;
                Scan::Token(String)
            }
            b'#' => {
                *ci += 1;
                let hex = next == b'$';
                *ci += hex as usize;
                let start = *ci;
                while if hex {
                    self.at(*ci).is_ascii_hexdigit()
                } else {
                    self.at(*ci).is_ascii_digit()
                } {
                    *ci += 1;
                }
                let follow = self.at(*ci);
                if *ci == start || !hex && (follow.is_ascii_alphabetic() || follow == b'_') {
                    return Scan::Error(Error::Char);
                }
                Scan::Token(Char)
            }
            b'=' => one(ci, Equal),
            b'>' if next == b'=' => two(ci, GreaterEqual),
            b'>' => one(ci, Greater),
            b'<' if next == b'=' => two(ci, LessEqual),
            b'<' if next == b'>' => two(ci, NotEqual),
            b'<' => one(ci, Less),
            b')' => one(ci, CloseRound),
            b'(' if next == b'*' => {
                *ci += 1;
                while self.at(*ci) != 0 && !(self.at(*ci) == b'*' && self.at(*ci + 1) == b')') {
                    self.line_end(ci);
                    *ci += 1;
                }
                if self.at(*ci) == 0 {
                    return Scan::Error(Error::Comment);
                }
                *ci += 2;
                Scan::Skip
            }
            b'(' => one(ci, OpenRound),
            b'[' => one(ci, OpenBlock),
            b']' => one(ci, CloseBlock),
            b',' => one(ci, Comma),
            b'.' if next == b'.' => two(ci, TwoDots),
            b'.' => one(ci, Period),
            b'@' => one(ci, AddressOf),
            b'^' => one(ci, Dereference),
            b';' => one(ci, Semicolon),
            b':' if next == b'=' => two(ci, Assignment),
            b':' => one(ci, Colon),
            b'+' => one(ci, Plus),
            b'-' => one(ci, Minus),
            b'*' => one(ci, Multiply),
            b'/' if next == b'/' => {
                while !matches!(self.at(*ci), 0 | b'\r' | b'\n') {
                    *ci += 1;
                }
                Scan::Skip
            }
            b'/' => one(ci, Divide),
            b' ' | b'\t' | b'\r' | b'\n' => {
                while matches!(self.at(*ci), b' ' | b'\t' | b'\r' | b'\n') {
                    self.line_end(ci);
                    *ci += 1;
                }
                Scan::Skip
            }
            b'{' => {
                *ci += 1;
                while !matches!(self.at(*ci), 0 | b'}') {
                    self.line_end(ci);
                    *ci += 1;
                }
                if self.at(*ci) == 0 {
                    return Scan::Error(Error::Comment);
                }
                *ci += 1;
                Scan::Skip
            }
            _ => Scan::Error(Error::Syntax),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(src: &str) -> Vec<(Token, std::string::String)> {
        let mut lexer = Lexer::new(src.as_bytes());
        let mut out = vec![];
        loop {
            lexer.next().unwrap();
            if lexer.token == Token::Eof {
                return out;
            }
            out.push((lexer.token, lexer.text.clone()));
        }
    }

    #[test]
    fn scans_numbers_and_ranges() {
        let t: Vec<_> = all("1..2 1.5 1e3 1e 1.5E-2 $Ff 3.")
            .into_iter()
            .map(|t| t.0)
            .collect();
        use Token::*;
        assert_eq!(
            t,
            [
                Integer, TwoDots, Integer, Real, Real, Integer, Identifier, Real, HexInt, Real
            ]
        );
    }

    #[test]
    fn scans_strings_chars_and_comments() {
        let t = all("'it''s'#13#$0A { x } (* y\n *) // z\n Begin aB");
        assert_eq!(t[0], (Token::String, "'it''s'".into()));
        assert_eq!(t[2], (Token::Char, "#$0A".into()));
        assert_eq!(t[3].0, Token::Begin);
        assert_eq!(t[4], (Token::Identifier, "AB".into()));
    }

    #[test]
    fn counts_rows_and_columns() {
        let mut lexer = Lexer::new(b"a\r\n  b\n\n c");
        for expected in [(1, 1), (2, 3), (4, 2)] {
            lexer.next().unwrap();
            assert_eq!((lexer.position().row, lexer.position().col), expected);
        }
    }

    #[test]
    fn reports_errors() {
        for (src, e) in [
            ("'abc", Error::String),
            ("#x", Error::Char),
            ("#65a", Error::Char),
            ("{ x", Error::Comment),
            ("(* x", Error::Comment),
            ("?", Error::Syntax),
        ] {
            assert_eq!(Lexer::new(src.as_bytes()).next(), Err(e), "{src}");
        }
    }
}
