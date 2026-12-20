//! Text formatting that reproduces Python's, so messages and listings match byte for byte.

/// Returns Python's `repr()` of a `str`: single quotes unless the text has a single quote and
/// no double quote, with backslashes, the chosen quote and ASCII control characters escaped.
///
/// Non-ASCII characters are kept as they are; Python would also escape the non-printable ones,
/// which no segment or database name contains.
pub(crate) fn repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if character == quote => {
                out.push('\\');
                out.push(character);
            }
            _ if character.is_ascii_control() => {
                out.push_str(&format!("\\x{:02x}", u32::from(character)));
            }
            _ => out.push(character),
        }
    }
    out.push(quote);
    out
}

/// Formats `value` like Python's `format(value, f"0{width}X")`: upper-case hex, zero-padded,
/// with a leading `-` that counts towards `width` for negative values.
pub(crate) fn hex_upper(value: i64, width: usize) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_str_picks_quotes_like_python() {
        assert_eq!(repr_str("rom"), "'rom'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("a\"b'c"), "'a\"b\\'c'");
    }

    #[test]
    fn repr_str_escapes_like_python() {
        assert_eq!(
            repr_str("x\\y\u{1}\u{7f}\u{e9}\n\r\t"),
            "'x\\\\y\\x01\\x7f\u{e9}\\n\\r\\t'"
        );
    }

    #[test]
    fn hex_upper_pads_like_python() {
        assert_eq!(hex_upper(-5, 8), "-0000005");
        assert_eq!(hex_upper(0xABC, 8), "00000ABC");
        assert_eq!(hex_upper(0x1_0000_0000, 8), "100000000");
    }
}
