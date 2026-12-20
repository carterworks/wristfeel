//! The pieces of Python's text and integer semantics the analysis database
//! readers depend on: `str.split()`, `str.splitlines()`, `str.strip()`,
//! `repr(str)`, `int(text, base)` and `"%06X"`.

use std::cmp::Ordering;

use thiserror::Error;

use crate::unicode_tables::{DECIMAL_ZEROS, NON_PRINTABLE};

const MAX_STR_DIGITS: usize = 4300;

/// Whether `character` is whitespace for Python's `str.isspace()`.
///
/// Python counts the ASCII separators U+001C..U+001F as whitespace, which
/// Rust's `char::is_whitespace` does not.
pub fn is_space(character: char) -> bool {
    matches!(character, '\t'..='\r' | '\x1c'..='\x1f' | ' ' | '\u{85}' | '\u{a0}')
        || (u32::from(character) > 0xFF && character.is_whitespace())
}

/// Splits `text` on runs of whitespace like Python's `text.split()`.
///
/// Returns the non-empty fields in order.
pub fn split_whitespace(text: &str) -> Vec<&str> {
    text.split(is_space)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Splits `text` once on whitespace like Python's `text.split(None, 1)`.
///
/// Returns at most two fields: the first word and, when anything follows it,
/// the rest with its leading whitespace removed and its trailing whitespace
/// kept.
pub fn split_whitespace_once(text: &str) -> Vec<&str> {
    let text = text.trim_start_matches(is_space);
    if text.is_empty() {
        return Vec::new();
    }
    let Some(end) = text.find(is_space) else {
        return vec![text];
    };
    let rest = text[end..].trim_start_matches(is_space);
    if rest.is_empty() {
        vec![&text[..end]]
    } else {
        vec![&text[..end], rest]
    }
}

/// Removes leading and trailing whitespace like Python's `text.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn is_line_boundary(character: char) -> bool {
    matches!(
        character,
        '\n' | '\r'
            | '\x0b'
            | '\x0c'
            | '\x1c'
            | '\x1d'
            | '\x1e'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// Splits `text` into lines like Python's `text.splitlines()`.
///
/// Every Python line boundary ends a line, `"\r\n"` counts as one boundary,
/// and a final boundary does not start an empty last line.
pub fn splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if !is_line_boundary(character) {
            continue;
        }
        lines.push(&text[start..index]);
        start = index + character.len_utf8();
        if character == '\r' && matches!(characters.peek(), Some((_, '\n'))) {
            characters.next();
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn is_printable(character: char) -> bool {
    let code = u32::from(character);
    NON_PRINTABLE
        .binary_search_by(|&(low, high)| {
            if high < code {
                Ordering::Less
            } else if low > code {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_err()
}

/// Formats `text` the way Python's `repr(text)` does.
///
/// The quote is `'` unless the text holds a `'` and no `"`; backslashes,
/// the quote, `\n`, `\r`, `\t` and every character Python does not consider
/// printable are escaped.
pub fn repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for character in text.chars() {
        let code = u32::from(character);
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if character == quote => {
                out.push('\\');
                out.push(character);
            }
            _ if code < 0x20 || code == 0x7F => out.push_str(&format!("\\x{code:02x}")),
            _ if code < 0x7F || is_printable(character) => out.push(character),
            _ if code <= 0xFF => out.push_str(&format!("\\x{code:02x}")),
            _ if code <= 0xFFFF => out.push_str(&format!("\\u{code:04x}")),
            _ => out.push_str(&format!("\\U{code:08x}")),
        }
    }
    out.push(quote);
    out
}

/// Formats `value` like Python's `"%0*X" % (width, value)`: upper-case hex,
/// zero-padded to `width` characters, a minus sign counting toward the width.
pub fn hex_width(value: i64, width: usize) -> String {
    if value < 0 {
        format!(
            "-{:0width$X}",
            value.unsigned_abs(),
            width = width.saturating_sub(1)
        )
    } else {
        format!("{value:0width$X}")
    }
}

/// Formats `value` like Python's `"%06X" % value`.
pub fn hex06(value: i64) -> String {
    hex_width(value, 6)
}

/// Formats `value` like Python's `"%02X" % value`.
pub fn hex02(value: i64) -> String {
    hex_width(value, 2)
}

/// An integer parsed by [`parse_int`], exact however long the text was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyInt {
    negative: bool,
    base: u32,
    digits: Vec<u8>,
}

impl PyInt {
    fn low_bits(&self) -> u128 {
        self.digits.iter().fold(0u128, |value, &digit| {
            value
                .wrapping_mul(u128::from(self.base))
                .wrapping_add(u128::from(digit))
        })
    }

    fn fits_i64(&self) -> Option<i64> {
        let mut magnitude: i128 = 0;
        for &digit in &self.digits {
            magnitude = magnitude
                .checked_mul(i128::from(self.base))?
                .checked_add(i128::from(digit))?;
            if magnitude > i128::from(i64::MAX) + 1 {
                return None;
            }
        }
        let value = if self.negative { -magnitude } else { magnitude };
        i64::try_from(value).ok()
    }

    /// The value masked to 24 bits like Python's `value & 0xFFFFFF`, which
    /// for a negative value takes the two's complement.
    pub fn mask(&self) -> i64 {
        let low = self.low_bits();
        let low = if self.negative {
            low.wrapping_neg()
        } else {
            low
        };
        (low & 0xFF_FFFF) as i64
    }

    /// The value clamped to the `i64` range; only database fields that no
    /// real input sets beyond 64 bits are read this way.
    pub fn saturating_i64(&self) -> i64 {
        match self.fits_i64() {
            Some(value) => value,
            None if self.negative => i64::MIN,
            None => i64::MAX,
        }
    }

    /// The value in decimal like Python's `str(value)`, exact at any size.
    pub fn decimal(&self) -> String {
        const LIMB: u64 = 1_000_000_000;
        let mut limbs: Vec<u64> = vec![0];
        for &digit in &self.digits {
            let mut carry = u64::from(digit);
            for limb in &mut limbs {
                let value = *limb * u64::from(self.base) + carry;
                *limb = value % LIMB;
                carry = value / LIMB;
            }
            while carry > 0 {
                limbs.push(carry % LIMB);
                carry /= LIMB;
            }
        }
        let mut text = String::new();
        let negative = self.negative && limbs.iter().any(|&limb| limb != 0);
        if negative {
            text.push('-');
        }
        let mut iterator = limbs.iter().rev();
        if let Some(first) = iterator.next() {
            text.push_str(&first.to_string());
        }
        for limb in iterator {
            text.push_str(&format!("{limb:09}"));
        }
        text
    }
}

/// The `ValueError` Python's `int(text, base)` raises.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct IntError {
    /// Python's exact message, `invalid literal for int() ...` or the
    /// digit-limit message.
    pub message: String,
}

fn decimal_value(character: char) -> Option<u8> {
    let code = u32::from(character);
    let index = DECIMAL_ZEROS.partition_point(|&zero| zero <= code);
    let zero = DECIMAL_ZEROS.get(index.checked_sub(1)?)?;
    u8::try_from(code - zero).ok().filter(|&digit| digit < 10)
}

fn is_int_space(character: char) -> bool {
    is_space(character) && !matches!(character, '\x1c'..='\x1f')
}

fn is_c_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C)
}

/// The message Python gives when a decimal integer has more than 4300
/// digits, or `None` when `digits` is within the limit.
pub fn str_digits_error(digits: usize) -> Option<String> {
    (digits > MAX_STR_DIGITS).then(|| {
        format!(
            "Exceeds the limit ({MAX_STR_DIGITS} digits) for integer string conversion: \
             value has {digits} digits; use sys.set_int_max_str_digits() to increase the limit"
        )
    })
}

/// Parses `text` like Python's `int(text, base)` for base 10 or 16.
///
/// Accepts surrounding Unicode whitespace, a sign, a `0x` prefix in base 16,
/// single underscores between digits and Unicode decimal digits.
///
/// # Errors
///
/// [`IntError`] with Python's message: the repr of `text` cut to 200
/// characters for an invalid literal, or the digit-limit message for a
/// decimal of more than 4300 digits.
pub fn parse_int(text: &str, base: u32) -> Result<PyInt, IntError> {
    let invalid = || IntError {
        message: format!(
            "invalid literal for int() with base {base}: {}",
            repr_str(text).chars().take(200).collect::<String>()
        ),
    };
    let ascii: Vec<u8> = text
        .chars()
        .map(|character| {
            if is_int_space(character) {
                b' '
            } else if let Some(digit) = decimal_value(character) {
                b'0' + digit
            } else {
                u8::try_from(character)
                    .ok()
                    .filter(u8::is_ascii)
                    .unwrap_or(0xFF)
            }
        })
        .collect();
    let mut position = ascii.iter().take_while(|&&byte| is_c_space(byte)).count();
    let mut negative = false;
    if let Some(&sign @ (b'+' | b'-')) = ascii.get(position) {
        negative = sign == b'-';
        position += 1;
    }
    if base == 16
        && ascii.get(position) == Some(&b'0')
        && matches!(ascii.get(position + 1), Some(b'x' | b'X'))
    {
        position += 2;
        if ascii.get(position) == Some(&b'_') {
            position += 1;
        }
    }
    let digit_of = |byte: u8| {
        char::from(byte)
            .to_digit(base)
            .and_then(|d| u8::try_from(d).ok())
    };
    if ascii.get(position).copied().and_then(digit_of).is_none() {
        return Err(invalid());
    }
    let mut digits = Vec::new();
    let mut previous_underscore = false;
    while let Some(&byte) = ascii.get(position) {
        if byte == b'_' {
            if previous_underscore {
                return Err(invalid());
            }
            previous_underscore = true;
        } else if let Some(digit) = digit_of(byte) {
            previous_underscore = false;
            digits.push(digit);
        } else {
            break;
        }
        position += 1;
    }
    if previous_underscore {
        return Err(invalid());
    }
    position += ascii[position..]
        .iter()
        .take_while(|&&byte| is_c_space(byte))
        .count();
    if position != ascii.len() {
        return Err(invalid());
    }
    if base == 10
        && let Some(message) = str_digits_error(digits.len())
    {
        return Err(IntError { message });
    }
    Ok(PyInt {
        negative,
        base,
        digits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str, base: u32) -> Option<i64> {
        parse_int(text, base)
            .ok()
            .map(|value| value.saturating_i64())
    }

    #[test]
    fn whitespace_follows_python_isspace() {
        assert!(is_space('\x1c') && is_space('\u{3000}') && is_space('\u{85}'));
        assert!(!is_space('\u{200b}') && !is_space('x'));
    }

    #[test]
    fn split_whitespace_drops_empty_fields() {
        assert_eq!(split_whitespace(" a\u{a0}b\x1cc  "), vec!["a", "b", "c"]);
        assert!(split_whitespace(" \t").is_empty());
    }

    #[test]
    fn split_whitespace_once_keeps_trailing_space_of_the_rest() {
        assert_eq!(split_whitespace_once("  a  b c  "), vec!["a", "b c  "]);
        assert_eq!(split_whitespace_once("a   "), vec!["a"]);
        assert!(split_whitespace_once("   ").is_empty());
    }

    #[test]
    fn strip_removes_python_whitespace() {
        assert_eq!(strip("\u{85} a b\x1f"), "a b");
    }

    #[test]
    fn splitlines_knows_every_python_boundary() {
        assert_eq!(splitlines("a\r\nb\rc\x0bd\n"), vec!["a", "b", "c", "d"]);
        assert_eq!(splitlines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(splitlines("a\x1cb\u{2029}c"), vec!["a", "b", "c"]);
        assert!(splitlines("").is_empty());
    }

    #[test]
    fn repr_str_escapes_like_python() {
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a\"b'c"), "'a\"b\\'c'");
        assert_eq!(
            repr_str("\u{a0}\u{e9}\u{200b}\u{e0000}"),
            "'\\xa0\u{e9}\\u200b\\U000e0000'"
        );
        assert_eq!(repr_str("\x00\x7f\\"), "'\\x00\\x7f\\\\'");
    }

    #[test]
    fn hex_formats_pad_like_python() {
        assert_eq!(hex06(-5), "-00005");
        assert_eq!(hex06(0xABC), "000ABC");
        assert_eq!(hex02(-4), "-4");
        assert_eq!(hex_width(0x1_0000_0000, 6), "100000000");
    }

    #[test]
    fn int_accepts_what_python_accepts() {
        assert_eq!(value(" 0x_1_0 ", 16), Some(16));
        assert_eq!(value("-0X1f", 16), Some(-31));
        assert_eq!(value("\u{a0}10\u{3000}", 16), Some(16));
        assert_eq!(value("\u{661}\u{660}", 16), Some(16));
        assert_eq!(value("5\u{85}", 10), Some(5));
        assert_eq!(value("+00", 10), Some(0));
    }

    #[test]
    fn int_rejects_what_python_rejects() {
        for bad in [
            "0x",
            "_1",
            "1_",
            "1__0",
            "+ 1",
            "\x1c5",
            "0x10 z",
            "",
            "0\u{ff58}1",
        ] {
            assert_eq!(value(bad, 16), None, "{bad:?}");
        }
        assert_eq!(value("0x10", 10), None);
    }

    #[test]
    fn int_errors_match_python() {
        let message = parse_int(&"x".repeat(300), 16).unwrap_err().message;
        assert_eq!(message.chars().count(), 240);
        assert_eq!(
            parse_int("1_", 16).unwrap_err().message,
            "invalid literal for int() with base 16: '1_'"
        );
        let digits = "1".repeat(4301);
        assert!(
            parse_int(&digits, 10)
                .unwrap_err()
                .message
                .contains("value has 4301 digits")
        );
        assert!(
            parse_int(&(digits + "z"), 10)
                .unwrap_err()
                .message
                .starts_with("invalid literal for int() with base 10: '111")
        );
        assert!(str_digits_error(4300).is_none());
    }

    #[test]
    fn values_are_exact_at_any_size() {
        let huge = parse_int("123456789ABCDEF0123456789ABCDEF012345", 16).unwrap();
        assert_eq!(huge.mask(), 0x012345);
        assert_eq!(huge.saturating_i64(), i64::MAX);
        assert_eq!(
            huge.decimal(),
            "25373292314772619777585517869667395766920005"
        );
        assert_eq!(parse_int("-1", 16).unwrap().mask(), 0xFF_FFFF);
        assert_eq!(parse_int("-0", 10).unwrap().decimal(), "0");
        assert_eq!(
            parse_int("-8000000000000000", 16).unwrap().saturating_i64(),
            i64::MIN
        );
        assert_eq!(parse_int("-10", 10).unwrap().decimal(), "-10");
    }
}
