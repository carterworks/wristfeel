//! The one error type of the crate: the Python exception the reference tools
//! raise for the same input, by class name and message.

use std::fmt;

use thiserror::Error;

/// The Python exception class an [`Error`](struct@Error) stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// `ValueError`: an invalid integer or database line.
    ValueError,
    /// `indirect_db.DbError`, a `ValueError` raised for `indirect_sites.txt`.
    DbError,
    /// `deferral.DeferralError`, a `ValueError` raised for a deferral set.
    DeferralError,
    /// `json.JSONDecodeError`, a `ValueError` raised for malformed JSON.
    JSONDecodeError,
    /// `AttributeError`: a JSON value of the wrong type, or no operand.
    AttributeError,
    /// `TypeError`: a table or script read that leaves the image.
    TypeError,
    /// `KeyError`: a missing field in `functions.json`.
    KeyError,
}

impl ErrorKind {
    /// The Python class name, as `type(error).__name__` gives it.
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::ValueError => "ValueError",
            ErrorKind::DbError => "DbError",
            ErrorKind::DeferralError => "DeferralError",
            ErrorKind::JSONDecodeError => "JSONDecodeError",
            ErrorKind::AttributeError => "AttributeError",
            ErrorKind::TypeError => "TypeError",
            ErrorKind::KeyError => "KeyError",
        }
    }

    /// Whether Python's `except ValueError` catches this kind.
    pub fn is_value_error(self) -> bool {
        match self {
            ErrorKind::ValueError
            | ErrorKind::DbError
            | ErrorKind::DeferralError
            | ErrorKind::JSONDecodeError => true,
            ErrorKind::AttributeError | ErrorKind::TypeError | ErrorKind::KeyError => false,
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// A failure of the analysis, reported exactly as the Python tools report it.
///
/// `message` is Python's `str(error)`; `Display` prints `Kind: message`, the
/// form the tools print after `FAIL:`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{kind}: {message}")]
pub struct Error {
    /// The Python exception class.
    pub kind: ErrorKind,
    /// Python's `str(error)`.
    pub message: String,
}

impl Error {
    /// An error of `kind` with Python's `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            kind,
            message: message.into(),
        }
    }

    /// A `ValueError` with `message`.
    pub fn value(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::ValueError, message)
    }

    /// A `TypeError` with `message`.
    pub fn type_error(message: impl Into<String>) -> Error {
        Error::new(ErrorKind::TypeError, message)
    }

    /// The `TypeError` Python raises when an image read returned `None` and
    /// the code applied `operator` to it; `none_first` puts `None` on the
    /// left of the operator.
    pub fn none_operand(operator: char, none_first: bool) -> Error {
        let (left, right) = if none_first {
            ("NoneType", "int")
        } else {
            ("int", "NoneType")
        };
        Error::type_error(format!(
            "unsupported operand type(s) for {operator}: '{left}' and '{right}'"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_carry_python_class_names() {
        assert_eq!(ErrorKind::JSONDecodeError.name(), "JSONDecodeError");
        assert_eq!(ErrorKind::KeyError.to_string(), "KeyError");
        assert!(ErrorKind::DbError.is_value_error());
        assert!(!ErrorKind::TypeError.is_value_error());
    }

    #[test]
    fn errors_display_kind_and_message() {
        let error = Error::value("db/entries.txt:3: invalid entry line");
        assert_eq!(
            error.to_string(),
            "ValueError: db/entries.txt:3: invalid entry line"
        );
        assert_eq!(Error::type_error("x").kind, ErrorKind::TypeError);
        assert_eq!(Error::new(ErrorKind::KeyError, "'a'").message, "'a'");
    }

    #[test]
    fn none_operand_matches_python_wording() {
        assert_eq!(
            Error::none_operand('&', true).message,
            "unsupported operand type(s) for &: 'NoneType' and 'int'"
        );
        assert_eq!(
            Error::none_operand('+', false).message,
            "unsupported operand type(s) for +: 'int' and 'NoneType'"
        );
    }
}
