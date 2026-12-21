//! The error type of the crate.

use std::fmt;

/// What went wrong, by stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The text is not a sequence of C tokens (an unterminated comment or literal, a stray
    /// character).
    Lex,
    /// A preprocessor directive or macro use outside the supported set.
    Preprocess,
    /// A construct outside the C subset the translator emits.
    Unsupported,
    /// A construct inside the subset that is used in a way C does not allow (an undeclared
    /// name, a type mismatch, a goto to a missing label).
    Invalid,
    /// The translation units do not link: conflicting definitions or declarations.
    Link,
    /// The emitted module failed validation.
    Validation,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ErrorKind::Lex => "lexical error",
            ErrorKind::Preprocess => "preprocessor error",
            ErrorKind::Unsupported => "refused",
            ErrorKind::Invalid => "invalid C",
            ErrorKind::Link => "link error",
            ErrorKind::Validation => "invalid module",
        };
        f.write_str(name)
    }
}

/// An error with the place in the C sources it refers to.
///
/// The display form is `file:line: in function: kind: message`, with the parts that are
/// unknown left out, so a refusal names the function and line the way a compiler does.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct Error {
    kind: ErrorKind,
    file: Option<String>,
    line: u32,
    function: Option<String>,
    message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}:{}: ", self.line)?;
        }
        if let Some(function) = &self.function {
            write!(f, "in {function}: ")?;
        }
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl Error {
    /// Creates an error at a place in a source file.
    ///
    /// `file` is the source file name, `line` its 1-based line, `message` what went wrong.
    pub(crate) fn at(kind: ErrorKind, file: &str, line: u32, message: impl Into<String>) -> Self {
        Error {
            kind,
            file: Some(file.to_owned()),
            line,
            function: None,
            message: message.into(),
        }
    }

    /// Creates an error that has no place in the sources (a link or validation error).
    pub(crate) fn general(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error {
            kind,
            file: None,
            line: 0,
            function: None,
            message: message.into(),
        }
    }

    /// Returns the error with the enclosing function's name attached.
    pub(crate) fn in_function(mut self, function: &str) -> Self {
        self.function = Some(function.to_owned());
        self
    }

    /// The stage that failed.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The source file the error refers to, if any.
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }

    /// The 1-based line in [`Error::file`]; 0 when there is no file.
    pub fn line(&self) -> u32 {
        self.line
    }

    /// The C function the error occurred in, if it occurred inside one.
    pub fn function(&self) -> Option<&str> {
        self.function.as_deref()
    }

    /// The description of the problem, without the location.
    pub fn message(&self) -> &str {
        &self.message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_file_line_and_function() {
        let error = Error::at(ErrorKind::Unsupported, "gen_001.c", 12, "switch statement")
            .in_function("fn_000200");

        let text = error.to_string();

        assert_eq!(
            text,
            "gen_001.c:12: in fn_000200: refused: switch statement"
        );
        assert_eq!(error.function(), Some("fn_000200"));
        assert_eq!(error.line(), 12);
    }

    #[test]
    fn display_without_location() {
        let error = Error::general(ErrorKind::Link, "fn_000200 is defined twice");

        assert_eq!(error.to_string(), "link error: fn_000200 is defined twice");
        assert_eq!(error.file(), None);
        assert_eq!(error.kind(), ErrorKind::Link);
        assert_eq!(error.message(), "fn_000200 is defined twice");
    }
}
