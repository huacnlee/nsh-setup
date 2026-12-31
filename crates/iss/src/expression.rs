// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Boolean expressions, as in `Check: IsWin64 and not Portable('x')` and `Components: a or b`.
//!
//! ```text
//! expression = term ('or' term)*
//! term       = factor ('and' factor)*
//! factor     = '(' expression ')' | 'not' factor | identifier [ '(' parameters ')' ]
//! parameters = [ value (',' value)* ]
//! ```

use std::fmt;

use crate::number::str_to_int;

/// An expression that could not be evaluated. Its text is part of the compiler's error message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpressionError(pub String);

impl fmt::Display for ExpressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExpressionError {}

/// A value passed to a function in an expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    /// A string in single quotes, or the result of `ExpandConstant`.
    String(String),
    /// A decimal integer.
    Integer(i32),
    /// `True` or `False`.
    Boolean(bool),
}

/// What an expression refers to.
pub trait Scope {
    /// Returns the value of an identifier, or of a function called with parameters.
    ///
    /// # Errors
    ///
    /// Returns a message when the identifier is not known or its function fails.
    fn eval(&mut self, name: &str, parameters: &[Value]) -> Result<bool, ExpressionError>;

    /// Expands the constants in the argument of `ExpandConstant`. The compiler leaves them as they are.
    ///
    /// # Errors
    ///
    /// Returns a message when the text has a constant that cannot be expanded.
    fn expand_constant(&mut self, text: &str) -> Result<String, ExpressionError> {
        Ok(text.to_owned())
    }
}

impl<F: FnMut(&str, &[Value]) -> Result<bool, ExpressionError>> Scope for F {
    fn eval(&mut self, name: &str, parameters: &[Value]) -> Result<bool, ExpressionError> {
        self(name, parameters)
    }
}

/// How expressions are read and evaluated.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct Options {
    /// Skips identifiers whose value cannot change the result. Without it, every identifier is evaluated.
    pub lazy: bool,
    /// Allows parameters after an identifier.
    pub parameters: bool,
    /// Accepts one identifier only, without operators.
    pub single_identifier: bool,
    /// Reads two identifiers in a row as if `or` were between them.
    pub silent_or: bool,
}

impl Options {
    /// Sets [`lazy`](Self::lazy).
    #[must_use]
    pub fn lazy(mut self, lazy: bool) -> Self {
        self.lazy = lazy;
        self
    }

    /// Sets [`parameters`](Self::parameters).
    #[must_use]
    pub fn parameters(mut self, parameters: bool) -> Self {
        self.parameters = parameters;
        self
    }

    /// Sets [`single_identifier`](Self::single_identifier).
    #[must_use]
    pub fn single_identifier(mut self, single_identifier: bool) -> Self {
        self.single_identifier = single_identifier;
        self
    }

    /// Sets [`silent_or`](Self::silent_or).
    #[must_use]
    pub fn silent_or(mut self, silent_or: bool) -> Self {
        self.silent_or = silent_or;
        self
    }
}

/// Evaluates an expression.
///
/// # Errors
///
/// Returns an error when the expression is malformed, or when `scope` does.
pub fn evaluate(
    text: &str,
    options: Options,
    scope: &mut dyn Scope,
) -> Result<bool, ExpressionError> {
    let mut parser = Parser {
        rest: text,
        kind: Kind::End,
        token: String::new(),
        options,
        scope,
    };
    parser.next()?;
    let result = if options.single_identifier {
        if parser.kind != Kind::Identifier {
            return Err(parser.invalid_token());
        }
        parser.identifier(false)?
    } else {
        parser.expression(false)?
    };
    if parser.kind != Kind::End {
        return Err(parser.invalid_token());
    }
    Ok(result)
}

const MAX_PARAMETERS: usize = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    End,
    Open,
    Close,
    Comma,
    Not,
    And,
    Or,
    Identifier,
    String,
    Integer,
    Boolean,
}

struct Parser<'a> {
    rest: &'a str,
    kind: Kind,
    token: String,
    options: Options,
    scope: &'a mut dyn Scope,
}

impl Parser<'_> {
    fn invalid_token(&self) -> ExpressionError {
        ExpressionError(format!("Invalid token '{}' found", self.token))
    }

    fn take(&mut self, len: usize, kind: Kind) {
        self.token = self.rest[..len].to_owned();
        self.rest = &self.rest[len..];
        self.kind = kind;
    }

    fn next(&mut self) -> Result<(), ExpressionError> {
        self.rest = self.rest.trim_start_matches(crate::text::is_space);
        let Some(first) = self.rest.chars().next() else {
            self.token.clear();
            self.kind = Kind::End;
            return Ok(());
        };
        match first {
            '(' => self.take(1, Kind::Open),
            ')' => self.take(1, Kind::Close),
            ',' => self.take(1, Kind::Comma),
            'A'..='Z' | 'a'..='z' | '_' => {
                let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '\\';
                let len = self.rest.find(|c| !is_part(c)).unwrap_or(self.rest.len());
                let kind = match self.rest[..len].to_ascii_lowercase().as_str() {
                    "not" => Kind::Not,
                    "and" => Kind::And,
                    "or" => Kind::Or,
                    "true" | "false" => Kind::Boolean,
                    _ => Kind::Identifier,
                };
                self.take(len, kind);
            }
            '0'..='9' => {
                let len = self
                    .rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(self.rest.len());
                self.take(len, Kind::Integer);
            }
            '\'' => self.string()?,
            other => return Err(ExpressionError(format!("Invalid symbol '{other}' found"))),
        }
        Ok(())
    }

    fn string(&mut self) -> Result<(), ExpressionError> {
        let mut value = String::new();
        let mut chars = self.rest[1..].char_indices().peekable();
        loop {
            match chars.next() {
                None => {
                    return Err(ExpressionError(
                        "Unexpected end of expression while reading string constant".to_owned(),
                    ));
                }
                Some((_, '\r' | '\n')) => {
                    return Err(ExpressionError("Unterminated string".to_owned()));
                }
                Some((at, '\'')) => {
                    if chars.next_if(|&(_, c)| c == '\'').is_none() {
                        self.rest = &self.rest[at + 2..];
                        break;
                    }
                    value.push('\'');
                }
                Some((_, c)) => value.push(c),
            }
        }
        self.token = value;
        self.kind = Kind::String;
        Ok(())
    }

    fn expression(&mut self, skip: bool) -> Result<bool, ExpressionError> {
        let mut result = self.term(skip)?;
        while self.kind == Kind::Or || (self.options.silent_or && self.kind == Kind::Identifier) {
            if self.kind == Kind::Or {
                self.next()?;
            }
            // The rest is still parsed when the result is known.
            let known = result;
            result = self.term(skip || known)? || known;
        }
        Ok(result)
    }

    fn term(&mut self, skip: bool) -> Result<bool, ExpressionError> {
        let mut result = self.factor(skip)?;
        while self.kind == Kind::And {
            self.next()?;
            let known = !result;
            result = self.factor(skip || known)? && !known;
        }
        Ok(result)
    }

    fn factor(&mut self, skip: bool) -> Result<bool, ExpressionError> {
        match self.kind {
            Kind::Open => {
                self.next()?;
                let result = self.expression(skip)?;
                if self.kind != Kind::Close {
                    return Err(self.invalid_token());
                }
                self.next()?;
                Ok(result)
            }
            Kind::Not => {
                self.next()?;
                Ok(!self.factor(skip)?)
            }
            Kind::Identifier => self.identifier(skip),
            _ => Err(self.invalid_token()),
        }
    }

    fn identifier(&mut self, skip: bool) -> Result<bool, ExpressionError> {
        let name = std::mem::take(&mut self.token);
        self.next()?;
        let mut parameters = Vec::new();
        if self.options.parameters && self.kind == Kind::Open {
            self.next()?;
            parameters = self.parameters()?;
            if self.kind != Kind::Close {
                return Err(self.invalid_token());
            }
            self.next()?;
        }
        if self.options.lazy && skip {
            return Ok(true);
        }
        self.scope.eval(&name, &parameters)
    }

    fn at_parameter(&self) -> bool {
        matches!(
            self.kind,
            Kind::Identifier | Kind::String | Kind::Integer | Kind::Boolean
        )
    }

    fn parameters(&mut self) -> Result<Vec<Value>, ExpressionError> {
        let mut values = Vec::new();
        while self.at_parameter() {
            if values.len() == MAX_PARAMETERS {
                return Err(ExpressionError(
                    "Maximum number of parameters exceeded".to_owned(),
                ));
            }
            values.push(self.parameter()?);
            self.next()?;
            if self.kind != Kind::Comma {
                break;
            }
            self.next()?;
            if !self.at_parameter() {
                return Err(self.invalid_token());
            }
        }
        Ok(values)
    }

    /// Reads a value, leaving its last token as the current one.
    fn parameter(&mut self) -> Result<Value, ExpressionError> {
        match self.kind {
            Kind::Identifier => {
                if !self.token.eq_ignore_ascii_case("ExpandConstant") {
                    return Err(ExpressionError(
                        "Can only call function \"ExpandConstant\" within parameter lists"
                            .to_owned(),
                    ));
                }
                self.next()?;
                self.expect(Kind::Open)?;
                self.next()?;
                self.expect(Kind::String)?;
                let value = self.scope.expand_constant(&self.token)?;
                self.next()?;
                self.expect(Kind::Close)?;
                Ok(Value::String(value))
            }
            Kind::Integer => str_to_int(&self.token).map(Value::Integer).ok_or_else(|| {
                ExpressionError(format!("'{}' is not a valid integer value", self.token))
            }),
            Kind::Boolean => Ok(Value::Boolean(self.token.eq_ignore_ascii_case("true"))),
            _ => Ok(Value::String(self.token.clone())),
        }
    }

    fn expect(&self, kind: Kind) -> Result<(), ExpressionError> {
        if self.kind == kind {
            Ok(())
        } else {
            Err(self.invalid_token())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str, options: Options) -> (Result<bool, String>, Vec<String>) {
        let mut seen = Vec::new();
        let mut scope = |name: &str, _: &[Value]| {
            seen.push(name.to_owned());
            Ok(name.starts_with('t'))
        };
        let result = evaluate(text, options, &mut scope).map_err(|e| e.0);
        (result, seen)
    }

    #[test]
    fn follows_precedence() {
        let options = Options::default().silent_or(true);
        for (text, expected) in [
            ("t", true),
            ("f or t", true),
            ("t or t and f", true),
            ("(t or t) and f", false),
            ("not f and t", true),
            ("not (f or t)", false),
            ("f t", true),
            ("f\\a t\\b", true),
            ("f f", false),
        ] {
            assert_eq!(eval(text, options).0, Ok(expected), "{text}");
        }
    }

    #[test]
    fn lazy_evaluation_skips_what_cannot_matter() {
        let lazy = Options::default().lazy(true);
        assert_eq!(eval("t or f and t2", lazy).1, ["t"]);
        assert_eq!(eval("f and not t", lazy), (Ok(false), vec!["f".to_owned()]));
        assert_eq!(
            eval("t or f and t2", Options::default()).1,
            ["t", "f", "t2"]
        );
    }

    #[test]
    fn passes_parameters() {
        let mut seen = Vec::new();
        let mut scope = |_: &str, p: &[Value]| {
            seen = p.to_vec();
            Ok(true)
        };
        let text = "F('it''s', 12, True, ExpandConstant('{app}'))";
        evaluate(text, Options::default().parameters(true), &mut scope).unwrap();
        assert_eq!(
            seen,
            [
                Value::String("it's".to_owned()),
                Value::Integer(12),
                Value::Boolean(true),
                Value::String("{app}".to_owned()),
            ]
        );
    }

    #[test]
    fn reports_errors_as_the_original_does() {
        let options = Options::default().parameters(true);
        for (text, error) in [
            ("", "Invalid token '' found"),
            ("a b", "Invalid token 'b' found"),
            ("a and", "Invalid token '' found"),
            ("(a", "Invalid token '' found"),
            ("a & b", "Invalid symbol '&' found"),
            ("true", "Invalid token 'true' found"),
            (
                "a('x",
                "Unexpected end of expression while reading string constant",
            ),
            ("a(1,)", "Invalid token ')' found"),
            (
                "a(b)",
                "Can only call function \"ExpandConstant\" within parameter lists",
            ),
            (
                "a(1,2,3,4,5,6,7,8,9,10,11)",
                "Maximum number of parameters exceeded",
            ),
            (
                "a(99999999999)",
                "'99999999999' is not a valid integer value",
            ),
        ] {
            assert_eq!(eval(text, options).0, Err(error.to_owned()), "{text}");
        }
        assert_eq!(
            eval("a('x')", Options::default()).0,
            Err("Invalid token '(' found".to_owned())
        );
        let single = Options::default().single_identifier(true);
        assert_eq!(
            eval("a or b", single).0,
            Err("Invalid token 'or' found".to_owned())
        );
    }
}
