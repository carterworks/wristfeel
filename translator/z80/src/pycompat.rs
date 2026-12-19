//! The Python built-in behaviours the translators' output and messages depend
//! on: `%X` with a sign, `repr`, `str.split`/`strip`/`splitlines`, `int(text,
//! base)`, `os.path.join`, and the shape of an uncaught exception.

use thiserror::Error;

/// A Python exception the reference tool does not catch, so it dies with a
/// traceback; the Rust tools reproduce its first and last lines.
///
/// Displays as the traceback's last line, `"<kind>: <message>"`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{}", self.last_line())]
pub struct Uncaught {
    kind: String,
    message: String,
}

impl Uncaught {
    /// Makes the exception `kind` (a Python class name such as `"ValueError"`)
    /// carrying `message` (the exception's `str`).
    pub fn new(kind: &str, message: String) -> Uncaught {
        Uncaught {
            kind: kind.to_string(),
            message,
        }
    }

    /// The Python class name, for example `"FileNotFoundError"`.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// The exception's `str`, which is what a caught `OSError` prints.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The last line of the traceback: `"<kind>: <message>"`, or the kind
    /// alone when the message is empty.
    pub fn last_line(&self) -> String {
        if self.message.is_empty() {
            self.kind.clone()
        } else {
            format!("{}: {}", self.kind, self.message)
        }
    }

    /// The traceback as the Rust tools print it: the header line and the last
    /// line.  The frames are left out because they name Python files.
    pub fn traceback(&self) -> String {
        format!("Traceback (most recent call last):\n{}\n", self.last_line())
    }
}

/// Whether `c` is whitespace to `str.split()` and `str.strip()`.
///
/// Python counts the ASCII separators U+001C..U+001F as whitespace; Rust's
/// `char::is_whitespace` does not.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `text.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text.split()`: the words between runs of whitespace.
pub fn split(text: &str) -> Vec<&str> {
    text.split(is_space)
        .filter(|part| !part.is_empty())
        .collect()
}

/// `text.split(None, maxsplit)`: at most `maxsplit` splits, the remainder
/// (trailing whitespace kept) as the last element.
pub fn split_max(text: &str, maxsplit: usize) -> Vec<&str> {
    let mut parts = Vec::with_capacity(maxsplit + 1);
    let mut rest = text.trim_start_matches(is_space);
    while !rest.is_empty() {
        if parts.len() == maxsplit {
            parts.push(rest);
            break;
        }
        let end = rest.find(is_space).unwrap_or(rest.len());
        parts.push(&rest[..end]);
        rest = rest[end..].trim_start_matches(is_space);
    }
    parts
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// `text.splitlines()`: every Unicode line boundary, `\r\n` counting as one.
pub fn splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        if !is_line_break(c) {
            continue;
        }
        lines.push(&text[start..index]);
        start = index + c.len_utf8();
        if c == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some() {
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// The lines a text-mode Python file iterates over, without their endings.
///
/// Only universal newlines (`\n`, `\r`, `\r\n`) end a line here, unlike
/// [`splitlines`].
pub fn universal_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut bytes = text.bytes().enumerate().peekable();
    while let Some((index, byte)) = bytes.next() {
        if byte != b'\n' && byte != b'\r' {
            continue;
        }
        lines.push(&text[start..index]);
        start = index + 1;
        if byte == b'\r' && bytes.next_if(|&(_, next)| next == b'\n').is_some() {
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// `int(text, base)` for `base` 10 or 16: surrounding whitespace, a sign, a
/// `0x` prefix for base 16 and single underscores between digits.
///
/// # Errors
///
/// `ValueError` with Python's message when `text` is not such a number (digits
/// other than ASCII ones included, which Python would accept), and
/// `OverflowError` when the value does not fit in an `i128` (Python's ints are
/// unbounded; no database value comes near).
pub fn parse_int(text: &str, base: u32) -> Result<i128, Uncaught> {
    let invalid = || {
        let shown: String = repr_str(text).chars().take(200).collect();
        Uncaught::new(
            "ValueError",
            format!("invalid literal for int() with base {base}: {shown}"),
        )
    };
    let mut rest = strip(text);
    let negative = rest.starts_with('-');
    if negative || rest.starts_with('+') {
        rest = &rest[1..];
    }
    if base == 16
        && let Some(after) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X"))
    {
        rest = after.strip_prefix('_').unwrap_or(after);
    }
    if rest.is_empty() || rest.starts_with('_') || rest.ends_with('_') || rest.contains("__") {
        return Err(invalid());
    }
    let overflow = || {
        Uncaught::new(
            "OverflowError",
            format!("{} does not fit in 128 bits", repr_str(text)),
        )
    };
    let mut value: i128 = 0;
    for c in rest.chars().filter(|&c| c != '_') {
        let digit = c.to_digit(base).ok_or_else(invalid)?;
        value = value
            .checked_mul(i128::from(base))
            .and_then(|scaled| scaled.checked_add(i128::from(digit)))
            .ok_or_else(overflow)?;
    }
    Ok(if negative { -value } else { value })
}

/// `"%0<width>X" % value`: upper-case hex, zero-padded to `width` characters
/// with the minus sign counted in the width, as Python counts it.
pub fn hex(value: i128, width: usize) -> String {
    let digits = format!("{:X}", value.unsigned_abs());
    let sign = if value < 0 { "-" } else { "" };
    let pad = width.saturating_sub(sign.len() + digits.len());
    format!("{sign}{}{digits}", "0".repeat(pad))
}

/// Whether `repr` shows `c` as itself.  Python decides by Unicode category;
/// this covers the controls, separators, format and private-use characters a
/// database line or argument could plausibly contain.
fn printable(c: char) -> bool {
    let code = u32::from(c);
    if code < 0x80 {
        return (0x20..0x7f).contains(&code);
    }
    !(code <= 0xa0
        || code == 0xad
        || c.is_whitespace()
        || (0x200b..=0x200f).contains(&code)
        || (0x202a..=0x202e).contains(&code)
        || (0x2060..=0x206f).contains(&code)
        || code == 0xfeff
        || (0xd800..=0xf8ff).contains(&code)
        || (0xfff9..=0xfffb).contains(&code)
        || code >= 0xf0000)
}

/// `repr(text)` for a `str`.
pub fn repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ if c == quote => {
                out.push('\\');
                out.push(c);
            }
            _ if printable(c) => out.push(c),
            _ if u32::from(c) <= 0xff => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            _ if u32::from(c) <= 0xffff => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            _ => out.push_str(&format!("\\U{:08x}", u32::from(c))),
        }
    }
    out.push(quote);
    out
}

/// `repr(data)` for a `bytes`.
pub fn repr_bytes(data: &[u8]) -> String {
    let quote = if data.contains(&b'\'') && !data.contains(&b'"') {
        b'"'
    } else {
        b'\''
    };
    let mut out = String::with_capacity(data.len() * 4 + 3);
    out.push('b');
    out.push(char::from(quote));
    for &byte in data {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            _ if byte == quote => {
                out.push('\\');
                out.push(char::from(byte));
            }
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out.push(char::from(quote));
    out
}

/// `os.path.join(first, second)` on POSIX.
pub fn path_join(first: &str, second: &str) -> String {
    if second.starts_with('/') || first.is_empty() {
        second.to_string()
    } else if first.ends_with('/') {
        format!("{first}{second}")
    } else {
        format!("{first}/{second}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncaught_formats_like_a_traceback() {
        let error = Uncaught::new("KeyError", "'sp'".to_string());
        assert_eq!(error.kind(), "KeyError");
        assert_eq!(error.message(), "'sp'");
        assert_eq!(error.to_string(), "KeyError: 'sp'");
        assert_eq!(
            error.traceback(),
            "Traceback (most recent call last):\nKeyError: 'sp'\n"
        );
        assert_eq!(
            Uncaught::new("MemoryError", String::new()).last_line(),
            "MemoryError"
        );
    }

    #[test]
    fn whitespace_includes_ascii_separators() {
        assert!(is_space('\u{1c}'));
        assert!(is_space('\u{a0}'));
        assert!(!is_space('\u{200b}'));
        assert!(!is_space('x'));
    }

    #[test]
    fn strip_and_split_follow_python() {
        assert_eq!(strip("\t a b \u{2028}"), "a b");
        assert_eq!(split("\u{1c}a\tb "), vec!["a", "b"]);
        assert_eq!(split("   "), Vec::<&str>::new());
        assert_eq!(split_max("  a  b c  ", 1), vec!["a", "b c  "]);
        assert_eq!(split_max("a b c", 2), vec!["a", "b", "c"]);
        assert_eq!(split_max("a  ", 1), vec!["a"]);
    }

    #[test]
    fn line_splitting_follows_python() {
        assert_eq!(splitlines("a\r\nb\x0bc\n"), vec!["a", "b", "c"]);
        assert_eq!(splitlines("a\r\rb"), vec!["a", "", "b"]);
        assert_eq!(universal_lines("a\rb\x0bc\r\n"), vec!["a", "b\x0bc"]);
        assert_eq!(universal_lines("x\n\ny"), vec!["x", "", "y"]);
    }

    #[test]
    fn parse_int_follows_python() {
        assert_eq!(parse_int(" 0x_1F ", 16), Ok(31));
        assert_eq!(parse_int("-a", 16), Ok(-10));
        assert_eq!(parse_int("+1_0", 10), Ok(10));
        for bad in ["1__0", "_1", "1_", "0x", "", "1A"] {
            assert!(parse_int(bad, 10).is_err(), "{bad}");
        }
        assert_eq!(
            parse_int("zz", 16).unwrap_err().last_line(),
            "ValueError: invalid literal for int() with base 16: 'zz'"
        );
        assert_eq!(
            parse_int(&"F".repeat(40), 16).unwrap_err().kind(),
            "OverflowError"
        );
    }

    #[test]
    fn hex_pads_after_the_sign() {
        assert_eq!(hex(-5, 4), "-005");
        assert_eq!(hex(0x1a, 4), "001A");
        assert_eq!(hex(0x12345, 4), "12345");
        assert_eq!(hex(0, 0), "0");
    }

    #[test]
    fn repr_follows_python() {
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a\u{7f}\n\u{a0}é"), "'a\\x7f\\n\\xa0é'");
        assert_eq!(repr_str("'\""), "'\\'\"'");
        assert_eq!(repr_str("\u{2028}"), "'\\u2028'");
        assert_eq!(repr_bytes(&[0xdd, b'a', b'\'']), "b\"\\xdda'\"");
        assert_eq!(repr_bytes(b""), "b''");
    }

    #[test]
    fn path_join_follows_posixpath() {
        assert_eq!(path_join("a", "b"), "a/b");
        assert_eq!(path_join("a/", "b"), "a/b");
        assert_eq!(path_join("", "b"), "b");
        assert_eq!(path_join("a", "/b"), "/b");
    }
}
