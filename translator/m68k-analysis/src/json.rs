//! JSON as Python's `json` module reads and writes it.
//!
//! This is hand-written rather than `serde_json` because the contract is
//! Python's behaviour, not JSON's: `json.loads` error messages and positions
//! (`Expecting ',' delimiter: line 1 column 7 (char 6)`), `NaN`/`Infinity`,
//! integers of any size, duplicate keys keeping their first position, and
//! `json.dumps` output with `ensure_ascii` and Python's float `repr`.

use crate::error::{Error, ErrorKind};
use crate::ordered::IndexMap;
use crate::python::str_digits_error;

/// A JSON value as Python's `json.loads` returns it.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`, Python's `None`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An integer in canonical decimal (no leading zeros, no `-0`), exact at
    /// any size like a Python `int`.
    Int(String),
    /// A float, including the `NaN`, `Infinity` and `-Infinity` Python accepts.
    Float(f64),
    /// A string.
    Str(String),
    /// An array, Python's `list`.
    Array(Vec<Json>),
    /// An object in key insertion order, Python's `dict`.
    Object(IndexMap<String, Json>),
}

impl Json {
    /// The integer `value`.
    pub fn int(value: i64) -> Json {
        Json::Int(value.to_string())
    }

    /// The string `text`.
    pub fn str(text: impl Into<String>) -> Json {
        Json::Str(text.into())
    }

    /// An array of the integers `values`.
    pub fn ints(values: impl IntoIterator<Item = i64>) -> Json {
        Json::Array(values.into_iter().map(Json::int).collect())
    }

    /// An object with `pairs` in order.
    pub fn object(pairs: Vec<(&str, Json)>) -> Json {
        Json::Object(
            pairs
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// The value as an `i64`, when it is an integer in range.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(text) => text.parse().ok(),
            Json::Null
            | Json::Bool(_)
            | Json::Float(_)
            | Json::Str(_)
            | Json::Array(_)
            | Json::Object(_) => None,
        }
    }

    /// The value as text, when it is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(text) => Some(text),
            Json::Null
            | Json::Bool(_)
            | Json::Int(_)
            | Json::Float(_)
            | Json::Array(_)
            | Json::Object(_) => None,
        }
    }

    /// The items, when the value is an array.
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            Json::Null
            | Json::Bool(_)
            | Json::Int(_)
            | Json::Float(_)
            | Json::Str(_)
            | Json::Object(_) => None,
        }
    }

    /// The map, when the value is an object.
    pub fn as_object(&self) -> Option<&IndexMap<String, Json>> {
        match self {
            Json::Object(map) => Some(map),
            Json::Null
            | Json::Bool(_)
            | Json::Int(_)
            | Json::Float(_)
            | Json::Str(_)
            | Json::Array(_) => None,
        }
    }

    /// The value of `key`, when the value is an object that has it.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?.get(&key.to_string())
    }

    /// Python's truth value of the decoded value (`bool(value)`).
    pub fn truthy(&self) -> bool {
        match self {
            Json::Null => false,
            Json::Bool(value) => *value,
            Json::Int(text) => text != "0",
            Json::Float(value) => *value != 0.0,
            Json::Str(text) => !text.is_empty(),
            Json::Array(items) => !items.is_empty(),
            Json::Object(map) => !map.is_empty(),
        }
    }

    /// The Python class name of the decoded value (`type(value).__name__`).
    pub fn type_name(&self) -> &'static str {
        match self {
            Json::Null => "NoneType",
            Json::Bool(_) => "bool",
            Json::Int(_) => "int",
            Json::Float(_) => "float",
            Json::Str(_) => "str",
            Json::Array(_) => "list",
            Json::Object(_) => "dict",
        }
    }

    /// The text of `json.dumps(value, separators=(",", ":"))`.
    ///
    /// ```
    /// use m68k_analysis::json::{loads, Json};
    /// let value = loads("{\"a\": [1.0, \"\u{e9}\"]}").expect("valid JSON");
    /// assert_eq!(value.dumps(), "{\"a\":[1.0,\"\\u00e9\"]}");
    /// ```
    pub fn dumps(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }

    fn write_compact(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(text) => out.push_str(text),
            Json::Float(value) => out.push_str(&float_json(*value)),
            Json::Str(text) => write_string(text, out),
            Json::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_compact(out);
                }
                out.push(']');
            }
            Json::Object(map) => {
                out.push('{');
                for (index, (key, value)) in map.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_string(key, out);
                    out.push(':');
                    value.write_compact(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            ' '..='~' => out.push(character),
            _ => {
                let mut units = [0u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out.push('"');
}

/// Formats `value` like Python's `repr(float)`: the shortest text that reads
/// back the same, fixed notation for exponents from -4 to 15, otherwise
/// `d.ddde+XX`.
pub fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("{:e} always writes an exponent");
    let exponent: i32 = exponent.parse().expect("{:e} writes a decimal exponent");
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    if (-4..16).contains(&exponent) {
        let point = exponent + 1;
        let text = match usize::try_from(point) {
            Err(_) | Ok(0) => {
                let zeros = "0".repeat(point.unsigned_abs() as usize);
                format!("0.{zeros}{digits}")
            }
            Ok(point) if point >= digits.len() => {
                format!("{digits}{}.0", "0".repeat(point - digits.len()))
            }
            Ok(point) => format!("{}.{}", &digits[..point], &digits[point..]),
        };
        format!("{sign}{text}")
    } else {
        let mantissa = if digits.len() == 1 {
            digits
        } else {
            format!("{}.{}", &digits[..1], &digits[1..])
        };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{mantissa}e{exponent_sign}{:02}", exponent.abs())
    }
}

fn float_json(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
    } else {
        float_repr(value)
    }
}

enum Scan {
    Stop(usize),
    Fail(Error),
}

impl From<Error> for Scan {
    fn from(error: Error) -> Scan {
        Scan::Fail(error)
    }
}

struct Decoder {
    text: Vec<char>,
}

fn is_json_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r')
}

impl Decoder {
    fn error(&self, message: &str, position: usize) -> Error {
        let before = &self.text[..position.min(self.text.len())];
        let line = before.iter().filter(|&&c| c == '\n').count() + 1;
        let column = match before.iter().rposition(|&c| c == '\n') {
            Some(newline) => position - newline,
            None => position + 1,
        };
        Error::new(
            ErrorKind::JSONDecodeError,
            format!("{message}: line {line} column {column} (char {position})"),
        )
    }

    fn at(&self, index: usize) -> Option<char> {
        self.text.get(index).copied()
    }

    fn skip_space(&self, index: usize) -> usize {
        index
            + self.text[index.min(self.text.len())..]
                .iter()
                .take_while(|&&c| is_json_space(c))
                .count()
    }

    fn matches(&self, index: usize, word: &str) -> bool {
        word.chars()
            .enumerate()
            .all(|(offset, character)| self.at(index + offset) == Some(character))
    }

    fn scan_once(&self, index: usize) -> Result<(Json, usize), Scan> {
        let Some(character) = self.at(index) else {
            return Err(Scan::Stop(index));
        };
        // A word that does not match falls through to the number scanner,
        // which then reports the position, as CPython's scanner does.
        match character {
            '"' => {
                let (text, end) = self.scan_string(index + 1)?;
                return Ok((Json::Str(text), end));
            }
            '{' => return self.parse_object(index + 1),
            '[' => return self.parse_array(index + 1),
            'n' if self.matches(index, "null") => return Ok((Json::Null, index + 4)),
            't' if self.matches(index, "true") => return Ok((Json::Bool(true), index + 4)),
            'f' if self.matches(index, "false") => return Ok((Json::Bool(false), index + 5)),
            'N' if self.matches(index, "NaN") => return Ok((Json::Float(f64::NAN), index + 3)),
            'I' if self.matches(index, "Infinity") => {
                return Ok((Json::Float(f64::INFINITY), index + 8));
            }
            '-' if self.matches(index, "-Infinity") => {
                return Ok((Json::Float(f64::NEG_INFINITY), index + 9));
            }
            _ => {}
        }
        self.scan_number(index)
    }

    fn count_digits(&self, start: usize) -> usize {
        self.text[start.min(self.text.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    }

    fn scan_number(&self, start: usize) -> Result<(Json, usize), Scan> {
        let mut index = start + usize::from(self.at(start) == Some('-'));
        match self.at(index) {
            Some('1'..='9') => index += 1 + self.count_digits(index + 1),
            Some('0') => index += 1,
            _ => return Err(Scan::Stop(start)),
        }
        let mut is_float = false;
        if self.at(index) == Some('.') && self.count_digits(index + 1) > 0 {
            is_float = true;
            index += 1 + self.count_digits(index + 1);
        }
        if matches!(self.at(index), Some('e' | 'E')) {
            let sign = usize::from(matches!(self.at(index + 1), Some('+' | '-')));
            let digits = self.count_digits(index + 1 + sign);
            if digits > 0 {
                is_float = true;
                index += 1 + sign + digits;
            }
        }
        let text: String = self.text[start..index].iter().collect();
        if is_float {
            let value = text
                .parse::<f64>()
                .expect("the scanner only accepts valid float syntax");
            return Ok((Json::Float(value), index));
        }
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.as_str()),
        };
        if let Some(message) = str_digits_error(digits.len()) {
            return Err(Scan::Fail(Error::value(message)));
        }
        let canonical = if negative && digits != "0" {
            format!("-{digits}")
        } else {
            digits.to_string()
        };
        Ok((Json::Int(canonical), index))
    }

    fn hex_digits(&self, start: usize) -> Option<u32> {
        (start..start + 4).try_fold(0, |value, index| {
            Some((value << 4) | self.at(index)?.to_digit(16)?)
        })
    }

    fn scan_string(&self, mut end: usize) -> Result<(String, usize), Error> {
        let begin = end - 1;
        let length = self.text.len();
        let mut out = String::new();
        loop {
            let mut next = end;
            let mut terminator = None;
            while let Some(&character) = self.text.get(next) {
                if character == '"' || character == '\\' {
                    terminator = Some(character);
                    break;
                }
                if u32::from(character) <= 0x1F {
                    return Err(self.error("Invalid control character at", next));
                }
                next += 1;
            }
            let Some(terminator) = terminator else {
                return Err(self.error("Unterminated string starting at", begin));
            };
            out.extend(&self.text[end..next]);
            next += 1;
            if terminator == '"' {
                return Ok((out, next));
            }
            let Some(escape) = self.at(next) else {
                return Err(self.error("Unterminated string starting at", begin));
            };
            if escape != 'u' {
                end = next + 1;
                let decoded = match escape {
                    '"' => '"',
                    '\\' => '\\',
                    '/' => '/',
                    'b' => '\x08',
                    'f' => '\x0c',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    _ => return Err(self.error("Invalid \\escape", end - 2)),
                };
                out.push(decoded);
                continue;
            }
            next += 1;
            end = next + 4;
            if end >= length {
                return Err(self.error("Invalid \\uXXXX escape", next - 1));
            }
            let Some(mut code) = self.hex_digits(next) else {
                return Err(self.error("Invalid \\uXXXX escape", end - 5));
            };
            if (0xD800..=0xDBFF).contains(&code)
                && self.at(end) == Some('\\')
                && self.at(end + 1) == Some('u')
            {
                let Some(low) = self.hex_digits(end + 2) else {
                    return Err(self.error("Invalid \\uXXXX escape", end + 1));
                };
                if (0xDC00..=0xDFFF).contains(&low) {
                    code = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                    end += 6;
                }
            }
            // Python keeps a lone surrogate in its str; a Rust String cannot
            // hold one, so such text is refused rather than altered.
            let character = char::from_u32(code).ok_or_else(|| {
                Error::value("a lone surrogate escape in JSON text is not supported")
            })?;
            out.push(character);
        }
    }

    fn parse_object(&self, start: usize) -> Result<(Json, usize), Scan> {
        let mut map = IndexMap::new();
        let mut index = self.skip_space(start);
        if self.at(index) != Some('}') {
            loop {
                if self.at(index) != Some('"') {
                    return Err(self
                        .error("Expecting property name enclosed in double quotes", index)
                        .into());
                }
                let (key, next) = self.scan_string(index + 1)?;
                index = self.skip_space(next);
                if self.at(index) != Some(':') {
                    return Err(self.error("Expecting ':' delimiter", index).into());
                }
                index = self.skip_space(index + 1);
                let (value, next) = self.scan_once(index)?;
                map.insert(key, value);
                index = self.skip_space(next);
                if self.at(index) == Some('}') {
                    break;
                }
                if self.at(index) != Some(',') {
                    return Err(self.error("Expecting ',' delimiter", index).into());
                }
                let comma = index;
                index = self.skip_space(index + 1);
                if self.at(index) == Some('}') {
                    return Err(self
                        .error("Illegal trailing comma before end of object", comma)
                        .into());
                }
            }
        }
        Ok((Json::Object(map), index + 1))
    }

    fn parse_array(&self, start: usize) -> Result<(Json, usize), Scan> {
        let mut items = Vec::new();
        let mut index = self.skip_space(start);
        if self.at(index) != Some(']') {
            loop {
                let (value, next) = self.scan_once(index)?;
                items.push(value);
                index = self.skip_space(next);
                if self.at(index) == Some(']') {
                    break;
                }
                if self.at(index) != Some(',') {
                    return Err(self.error("Expecting ',' delimiter", index).into());
                }
                let comma = index;
                index = self.skip_space(index + 1);
                if self.at(index) == Some(']') {
                    return Err(self
                        .error("Illegal trailing comma before end of array", comma)
                        .into());
                }
            }
        }
        Ok((Json::Array(items), index + 1))
    }
}

/// Parses `text` like Python's `json.loads(text)`.
///
/// # Errors
///
/// A `JSONDecodeError` [`Error`] with Python's message and position for
/// malformed text (a leading byte-order mark included), a `ValueError` for an
/// integer of more than 4300 digits, and a `ValueError` for a `\uD800`-style
/// lone surrogate, which Python would keep in its string.
pub fn loads(text: &str) -> Result<Json, Error> {
    let decoder = Decoder {
        text: text.chars().collect(),
    };
    if decoder.at(0) == Some('\u{feff}') {
        return Err(decoder.error("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    let start = decoder.skip_space(0);
    let (value, end) = match decoder.scan_once(start) {
        Ok(result) => result,
        Err(Scan::Stop(position)) => return Err(decoder.error("Expecting value", position)),
        Err(Scan::Fail(error)) => return Err(error),
    };
    let end = decoder.skip_space(end);
    if end != decoder.text.len() {
        return Err(decoder.error("Extra data", end));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        loads(text).unwrap_err().message
    }

    #[test]
    fn decoder_errors_match_python() {
        assert_eq!(error(""), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(
            error("{\"a\":1,}"),
            "Illegal trailing comma before end of object: line 1 column 7 (char 6)"
        );
        assert_eq!(
            error("[1,]"),
            "Illegal trailing comma before end of array: line 1 column 3 (char 2)"
        );
        assert_eq!(
            error("{\"a\" 1}"),
            "Expecting ':' delimiter: line 1 column 6 (char 5)"
        );
        assert_eq!(
            error("{1:2}"),
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"
        );
        assert_eq!(
            error("[1 2]"),
            "Expecting ',' delimiter: line 1 column 4 (char 3)"
        );
        assert_eq!(
            error("\"a\\q\""),
            "Invalid \\escape: line 1 column 3 (char 2)"
        );
        assert_eq!(
            error("\"a\x01\""),
            "Invalid control character at: line 1 column 3 (char 2)"
        );
        assert_eq!(
            error("\"abc"),
            "Unterminated string starting at: line 1 column 1 (char 0)"
        );
        assert_eq!(
            error("\"\\ud800\\u12\""),
            "Invalid \\uXXXX escape: line 1 column 9 (char 8)"
        );
        assert_eq!(
            error("\n\n  {\"x\":[1,2,\n x]}"),
            "Expecting value: line 4 column 2 (char 16)"
        );
        assert_eq!(error("1."), "Extra data: line 1 column 2 (char 1)");
        assert_eq!(
            error("\u{feff}{}"),
            "Unexpected UTF-8 BOM (decode using utf-8-sig): line 1 column 1 (char 0)"
        );
        assert!(error(&"1".repeat(4301)).starts_with("Exceeds the limit (4300 digits)"));
    }

    #[test]
    fn lone_surrogates_are_refused() {
        assert_eq!(
            loads("\"\\ud83dx\"").unwrap_err().kind,
            ErrorKind::ValueError
        );
    }

    #[test]
    fn dumps_matches_python_compact_output() {
        let value =
            loads("{\"b\": [1.0, -0], \"a\": \"\\u00e9\\ud83d\\ude00\\u007f\", \"b\": null}")
                .unwrap();
        assert_eq!(
            value.dumps(),
            "{\"b\":null,\"a\":\"\\u00e9\\ud83d\\ude00\\u007f\"}"
        );
        let numbers = loads(
            "[1e400, -1e-400, 123456789012345678901234567890, 1e16, 1e-5, 0.0001, 1.5e300, NaN, -Infinity]",
        )
        .unwrap();
        assert_eq!(
            numbers.dumps(),
            "[Infinity,-0.0,123456789012345678901234567890,1e+16,1e-05,0.0001,1.5e+300,NaN,-Infinity]"
        );
    }

    #[test]
    fn float_repr_matches_python() {
        assert_eq!(float_repr(1500.0), "1500.0");
        assert_eq!(float_repr(123.456), "123.456");
        assert_eq!(float_repr(1e15), "1000000000000000.0");
        assert_eq!(float_repr(-2.5e-7), "-2.5e-07");
        assert_eq!(float_repr(f64::NAN), "nan");
        assert_eq!(float_repr(f64::NEG_INFINITY), "-inf");
    }

    #[test]
    fn accessors_and_python_truth() {
        let value = loads("{\"a\": 5, \"s\": \"x\", \"l\": [], \"o\": {}}").unwrap();
        assert_eq!(value.get("a").and_then(Json::as_i64), Some(5));
        assert_eq!(value.get("s").and_then(Json::as_str), Some("x"));
        assert_eq!(
            value.get("l").and_then(Json::as_array).map(<[Json]>::len),
            Some(0)
        );
        assert!(value.get("o").and_then(Json::as_object).is_some());
        assert!(value.get("missing").is_none() && value.truthy());
        assert!(!Json::Int("0".to_string()).truthy() && !Json::Null.truthy());
        assert_eq!(Json::Float(0.5).type_name(), "float");
        assert_eq!(Json::ints([1, 2]).dumps(), "[1,2]");
        assert_eq!(
            Json::object(vec![("k", Json::str("v"))]).dumps(),
            "{\"k\":\"v\"}"
        );
        assert_eq!(Json::int(-3).as_i64(), Some(-3));
    }
}
