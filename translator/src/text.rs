use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct Error(String);

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
}

pub fn hex(value: i64, width: usize) -> String {
    format!("{value:0width$X}")
}

pub fn hex06(value: i64) -> String {
    hex(value, 6)
}

pub fn parse_hex(text: &str) -> Result<i64, Error> {
    i64::from_str_radix(text, 16).map_err(|_| Error::new(format!("'{text}' is not hexadecimal")))
}

pub fn parse_decimal(text: &str) -> Result<i64, Error> {
    text.parse()
        .map_err(|_| Error::new(format!("'{text}' is not decimal")))
}

/// The numbered lines of a database file, without blank lines and `#` comments.
pub fn content_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}
