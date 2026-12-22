use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Lex,
    Preprocess,
    Unsupported,
    Invalid,
    Link,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ErrorKind::Lex => "lexical error",
            ErrorKind::Preprocess => "preprocessor error",
            ErrorKind::Unsupported => "refused",
            ErrorKind::Invalid => "invalid C",
            ErrorKind::Link => "link error",
        };
        f.write_str(name)
    }
}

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
    pub(crate) fn at(kind: ErrorKind, file: &str, line: u32, message: impl Into<String>) -> Self {
        Error {
            kind,
            file: Some(file.to_owned()),
            line,
            function: None,
            message: message.into(),
        }
    }

    pub(crate) fn general(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error {
            kind,
            file: None,
            line: 0,
            function: None,
            message: message.into(),
        }
    }

    pub(crate) fn in_function(mut self, function: &str) -> Self {
        self.function = Some(function.to_owned());
        self
    }
}
