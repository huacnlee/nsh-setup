// Portions ported from Inno Setup (ISPP.Consts.pas, Compiler.Messages.pas), and altered. See
// THIRD_PARTY_NOTICES.md.
//
// Inno Setup Preprocessor
// Copyright (C) 2001-2002 Alex Yackimoff
//
// Inno Setup
// Copyright (C) 1997-2026 Jordan Russell
// Portions by Martijn Laan

//! Texts of errors, warnings and status messages.

/// Fills the `%s` and `%d` placeholders with the arguments in order (for internal messages only).
macro_rules! msg {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {
        $crate::consts::fill($fmt, &[$(&$arg as &dyn std::fmt::Display),*])
    };
}
pub(crate) use msg;

pub(crate) fn fill(fmt: &str, args: &[&dyn std::fmt::Display]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(fmt.len() + 32);
    let mut rest = fmt;
    let mut args = args.iter();
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        match rest.as_bytes().get(i + 1) {
            Some(b's' | b'd') => {
                if let Some(a) = args.next() {
                    let _ = write!(out, "{a}");
                }
                rest = &rest[i + 2..];
            }
            _ => {
                out.push('%');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// Parsing of directives
pub(crate) const BY_REF_NO_DEFAULT: &str = "By-reference parameter cannot have a default value";
pub(crate) const DIRECTIVE_CANNOT_BE_INLINE: &str = "Directive '%s' cannot be inline";
pub(crate) const DOUBLE_ELSE: &str = "'else' was already specified";
pub(crate) const ELIF_AFTER_ELSE: &str = "'elif' after 'else'";
pub(crate) const ELSE_WITHOUT_IF: &str = "'else' without 'if'";
pub(crate) const ENDIF_EXPECTED: &str = "'endif' expected";
pub(crate) const ENDIF_WITHOUT_IF: &str = "'endif' without 'if'";
pub(crate) const FILE_ONLY_INLINE: &str = "'file' directive can be only inline";
pub(crate) const FILE_ALREADY_INCLUDED: &str = "File %s is already being included";
pub(crate) const FILE_NOT_FOUND: &str = "File not found: %s";
pub(crate) const FUNC_ARRAY_NO_DEFAULT: &str =
    "Function or array parameter cannot have a default value";
pub(crate) const INSERT_LINE_NO_TOO_BIG: &str = "Line number %d is out of current translation";
pub(crate) const INVALID_OPTION_NAME: &str = "Invalid option name";
pub(crate) const INVALID_TYPE_ID: &str = "Invalid type identifier: %s";
pub(crate) const MACRO_EXPRESSION_EXPECTED: &str = "Macro expression expected";
pub(crate) const NON_EMPTY_STRING_EXPECTED: &str = "Non empty string expected";
pub(crate) const TOO_MANY_FORMAL_PARAMS: &str = "Too many formal parameters";
pub(crate) const UNKNOWN_DIRECTIVE: &str = "Unknown preprocessor directive";
pub(crate) const UNTERMINATED_DIRECTIVE: &str = "Unterminated preprocessor directive";

// Warnings
pub(crate) const FAILED_TO_PARSE_PRAGMA: &str = "Failed to parse 'pragma' directive";
pub(crate) const FUNC_IDENT_FOR_IFDEF: &str =
    "Function identifier passed to 'ifdef'/'ifndef' directive";
pub(crate) const SPEC_FUNC_IDENT_FOR_IFDEF: &str =
    "Special function identifier passed to 'ifdef'/'ifndef' directive, result is undefined";
pub(crate) const CONDITION_VOID: &str = "Specified condition evaluated to void, to test variable for existence use \"defined\" function";

// Status messages
pub(crate) const INCLUDING_FILE: &str = "Including file: %s";
pub(crate) const PROCESSING_EXTERNAL_FILE: &str = "Processing file: %s";

// Verbose messages
pub(crate) const CHANGED_VERBOSE_LEVEL: &str = "Changed level of verbosity: %d";
pub(crate) const CHANGING_INSERTION_POINT: &str = "Changing insertion point to line %d";
pub(crate) const FINISHED_CONDITIONAL: &str = "Finished conditional inclusion ('endif')";
pub(crate) const LINE_EMITTED: &str = "Emitted line: %s";
pub(crate) const RESETTING_INSERTION_POINT: &str = "Resetting insertion point";
pub(crate) const STARTING_CONDITIONAL: &str = "Starting conditional inclusion ('if')";
pub(crate) const TEMP_FILE_CREATED: &str = "Created temporary file: %s";
pub(crate) const UPDATING_CONDITIONAL_ELIF: &str = "Updating conditional inclusion ('elif')";
pub(crate) const UPDATING_CONDITIONAL_ELSE: &str = "Updating conditional inclusion ('else')";

// Identifiers
pub(crate) const ALLOCATING_LOCAL: &str = "Allocating macro %s Local array up to element %d";
pub(crate) const ARRAY_DECLARED: &str = "%s array declared: %s";
pub(crate) const ARRAY_REDIMMED: &str = "%s array redimensioned: %s";
pub(crate) const MACRO_UNEXPECTED: &str = "Error executing macro %s: %s";
pub(crate) const FUNCS_NO_NAMED_PARAMS: &str = "Functions do not support named parameters";
pub(crate) const NOT_AN_ARRAY: &str = "Identifier is not an array: %s";
pub(crate) const INDEX_OUT_OF_ARRAY: &str = "Index %d is out of array %s size";
pub(crate) const INDEX_NOT_SPECIFIED: &str = "Index not specified for array %s";
pub(crate) const INSUFFICIENT_PARAMS: &str = "Insufficient parameters";
pub(crate) const LOCAL_INDEX_ERROR: &str = "Local arrays can have up to 16 elements (0 to 15)";
pub(crate) const LVALUE_REQUIRED_FOR_BY_REF: &str =
    "L-value required for by-reference parameter %s";
pub(crate) const MACRO_DEFINED: &str = "%s macro defined: %s";
pub(crate) const PARAMETERLESS_VARIABLE: &str = "Variable does not expect any parameters";
pub(crate) const PARAM_SPECIFIED_TWICE: &str = "Parameter %s specified twice";
pub(crate) const REDECLARED_IDENTIFIER: &str = "Identifier redeclared: %s";
pub(crate) const REQUIRED_PARAM_MISSING: &str = "Required parameter %s missing";
pub(crate) const CALLED_FUNCTION: &str = "Successfully called function %s";
pub(crate) const CALLED_MACRO: &str = "Successfully called macro %s";
pub(crate) const TOO_MANY_ACTUAL_PARAMS: &str = "Too many actual parameters";
pub(crate) const UNDEFINED: &str = "%s %s undefined: %s";
pub(crate) const UNKNOWN_PARAM: &str = "Unknown parameter: %s";
pub(crate) const VARIABLE_DEFINED: &str = "%s variable defined: %s";
pub(crate) const WRONG_PARAM_TYPE: &str = "Actual parameter %s is not of the declared type";
pub(crate) const BAD_LENGTH: &str = "Bad dimension";

// Parsing of expressions
pub(crate) const ACTUAL_PARAMS_NAMING_CONFLICT: &str =
    "All actual parameters must appear either in order of their declaration, or by names";
pub(crate) const CANNOT_CONVERT_TO_INTEGER: &str = "Cannot convert \"%s\" to integer";
pub(crate) const EXPECTED_BUT_FOUND: &str = "%s expected but %s found";
pub(crate) const INTEGER_EXPECTED: &str = "Integer expression expected";
pub(crate) const LVALUE_REQUIRED: &str =
    "Left side cannot be assigned to (expression is not an l-value)";
pub(crate) const OPERATOR_NOT_APPLICABLE: &str = "Operator not applicable to this operand type";
pub(crate) const STRING_EXPECTED: &str = "String expression expected";
pub(crate) const UNDECLARED_IDENTIFIER: &str = "Undeclared identifier: %s";
pub(crate) const WRONG_UNARY_OPERATOR: &str = "Wrong unary operator";
pub(crate) const RANGE_CHECK_ERROR: &str = "Range check error";

// The compiler's side (Compiler.Messages.pas)
pub(crate) const UNKNOWN_FILENAME_PREFIX: &str = "Unknown filename prefix \"%s\"";
pub(crate) const ERROR_OPENING_INCLUDE_FILE: &str = "Couldn't open include file \"%s\": %s";
pub(crate) const RECURSIVE_INCLUDE: &str = "Recursive include of \"%s\"";
pub(crate) const ILLEGAL_NULL_CHAR: &str = "Illegal null character on line %d";
pub(crate) const DIRECTIVES_NOT_ALLOWED: &str =
    "Compiler directives are not allowed in message files";
pub(crate) const INVALID_DIRECTIVE: &str = "Invalid compiler directive\r\n\r\nTo be able to use compiler directives other than '#include', you need Inno Setup Preprocessor (ISPP) which is currently not installed.\r\n\r\nTo install ISPP, reinstall Inno Setup and enable the ISPP option.";

#[cfg(test)]
mod tests {
    #[test]
    fn fill_placeholders() {
        assert_eq!(msg!("%s at %d%", "a%s", 3), "a%s at 3%");
    }
}
