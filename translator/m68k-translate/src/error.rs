//! The one error type of the crate: the Python exception `tools/translate.py`
//! raises for the same input, by class name and message.

use std::fmt;

use m68k_core::{CostError, CostErrorKind, ImageError};
use m68k_emit::EmitError;
use thiserror::Error;

/// The Python exception class a [`TranslateError`] stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// `ValueError`: a malformed replacement line, segment or database line.
    ValueError,
    /// `translate.SyncListError`: a replacement's sync list breaks a rule.
    SyncListError,
    /// `RuntimeError`: an instruction block falls through to the wrong place.
    RuntimeError,
    /// `TypeError`: arithmetic on a missing value.
    TypeError,
    /// `AttributeError`: an operand or field that is missing.
    AttributeError,
    /// `KeyError`: a missing dictionary key.
    KeyError,
    /// `IndexError`: a function without instructions.
    IndexError,
    /// `indirect_db.DbError`.
    DbError,
    /// `deferral.DeferralError`.
    DeferralError,
    /// `json.JSONDecodeError`.
    JSONDecodeError,
    /// `UnicodeDecodeError`: an input file that is not UTF-8.
    UnicodeDecodeError,
    /// `FileNotFoundError`.
    FileNotFoundError,
    /// `FileExistsError`.
    FileExistsError,
    /// `IsADirectoryError`.
    IsADirectoryError,
    /// `NotADirectoryError`.
    NotADirectoryError,
    /// `PermissionError`.
    PermissionError,
    /// `OSError`: any other operating-system error.
    OSError,
}

impl ErrorKind {
    /// The Python class name, as `type(error).__name__` gives it.
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::ValueError => "ValueError",
            ErrorKind::SyncListError => "SyncListError",
            ErrorKind::RuntimeError => "RuntimeError",
            ErrorKind::TypeError => "TypeError",
            ErrorKind::AttributeError => "AttributeError",
            ErrorKind::KeyError => "KeyError",
            ErrorKind::IndexError => "IndexError",
            ErrorKind::DbError => "DbError",
            ErrorKind::DeferralError => "DeferralError",
            ErrorKind::JSONDecodeError => "JSONDecodeError",
            ErrorKind::UnicodeDecodeError => "UnicodeDecodeError",
            ErrorKind::FileNotFoundError => "FileNotFoundError",
            ErrorKind::FileExistsError => "FileExistsError",
            ErrorKind::IsADirectoryError => "IsADirectoryError",
            ErrorKind::NotADirectoryError => "NotADirectoryError",
            ErrorKind::PermissionError => "PermissionError",
            ErrorKind::OSError => "OSError",
        }
    }

    /// The kind of an exception the file-reading helpers raise, by Python
    /// class `name`: an `OSError` subclass or `UnicodeDecodeError`; any other
    /// name is `OSError`, the base of every class an operating-system call
    /// raises.
    pub fn from_uncaught_name(name: &str) -> ErrorKind {
        match name {
            "FileNotFoundError" => ErrorKind::FileNotFoundError,
            "FileExistsError" => ErrorKind::FileExistsError,
            "IsADirectoryError" => ErrorKind::IsADirectoryError,
            "NotADirectoryError" => ErrorKind::NotADirectoryError,
            "PermissionError" => ErrorKind::PermissionError,
            "UnicodeDecodeError" => ErrorKind::UnicodeDecodeError,
            _ => ErrorKind::OSError,
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// A failure of the translation, reported as the Python reports it.
///
/// `message` is Python's `str(error)`; `Display` prints `Kind: message`, the
/// text `tools/translate.py` prints after `FAIL: translate `.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{kind}: {message}")]
pub struct TranslateError {
    kind: ErrorKind,
    message: String,
}

impl TranslateError {
    /// An error of `kind` with Python's `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> TranslateError {
        TranslateError {
            kind,
            message: message.into(),
        }
    }

    /// A `ValueError` with `message`.
    pub fn value(message: impl Into<String>) -> TranslateError {
        TranslateError::new(ErrorKind::ValueError, message)
    }

    /// A `SyncListError` with `message`.
    pub fn sync_list(message: impl Into<String>) -> TranslateError {
        TranslateError::new(ErrorKind::SyncListError, message)
    }

    /// The Python exception class.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Python's `str(error)`.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The line `tools/translate.py` prints for this error:
    /// `FAIL: translate <Kind>: <message>`.
    pub fn fail_line(&self) -> String {
        format!("FAIL: translate {self}")
    }
}

impl From<m68k_analysis::Error> for TranslateError {
    fn from(error: m68k_analysis::Error) -> TranslateError {
        let kind = match error.kind {
            m68k_analysis::ErrorKind::ValueError => ErrorKind::ValueError,
            m68k_analysis::ErrorKind::DbError => ErrorKind::DbError,
            m68k_analysis::ErrorKind::DeferralError => ErrorKind::DeferralError,
            m68k_analysis::ErrorKind::JSONDecodeError => ErrorKind::JSONDecodeError,
            m68k_analysis::ErrorKind::AttributeError => ErrorKind::AttributeError,
            m68k_analysis::ErrorKind::TypeError => ErrorKind::TypeError,
            m68k_analysis::ErrorKind::KeyError => ErrorKind::KeyError,
        };
        TranslateError::new(kind, error.message)
    }
}

impl From<ImageError> for TranslateError {
    fn from(error: ImageError) -> TranslateError {
        TranslateError::value(error.message)
    }
}

impl From<CostError> for TranslateError {
    fn from(error: CostError) -> TranslateError {
        let kind = match error.kind {
            CostErrorKind::AttributeError => ErrorKind::AttributeError,
            CostErrorKind::KeyError => ErrorKind::KeyError,
        };
        TranslateError::new(kind, error.message)
    }
}

impl From<z80::pycompat::Uncaught> for TranslateError {
    fn from(error: z80::pycompat::Uncaught) -> TranslateError {
        TranslateError::new(ErrorKind::from_uncaught_name(error.kind()), error.message())
    }
}

impl From<EmitError> for TranslateError {
    /// Only [`EmitError::Malformed`] reaches here (the translator turns
    /// `Unsupported` into a trap), and the decoder never produces such an
    /// instruction; Python would fail with an `AttributeError` on it.
    fn from(error: EmitError) -> TranslateError {
        TranslateError::new(ErrorKind::AttributeError, error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_line_carries_kind_and_message() {
        let error = TranslateError::sync_list("function 000200: x");

        let line = error.fail_line();

        assert_eq!(line, "FAIL: translate SyncListError: function 000200: x");
    }

    #[test]
    fn analysis_errors_keep_their_class() {
        let analysis = m68k_analysis::Error::new(m68k_analysis::ErrorKind::DbError, "bad");

        let error = TranslateError::from(analysis);

        assert_eq!(error.kind(), ErrorKind::DbError);
        assert_eq!(error.message(), "bad");
    }

    #[test]
    fn os_names_map_to_kinds() {
        assert_eq!(
            ErrorKind::from_uncaught_name("IsADirectoryError"),
            ErrorKind::IsADirectoryError
        );
        assert_eq!(
            ErrorKind::from_uncaught_name("BlockingIOError"),
            ErrorKind::OSError
        );
        assert_eq!(ErrorKind::UnicodeDecodeError.name(), "UnicodeDecodeError");
    }
}
