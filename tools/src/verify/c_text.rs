//! Reads C and Rust as tokens, for the checks of a rewrite's text.

use std::ops::Range;

use anyhow::{Result, bail, ensure};
use regex::Regex;

// A digraph or trigraph is `odd`: another way to write a mark, which the checks would not see.
const TOKEN: &str = r#"(?xs)
    (?<blank>\s+|//[^\n]*|/\*.*?\*/)
    |(?<word>[A-Za-z_][A-Za-z0-9_]*)
    |(?<number>\.?[0-9](?:[eEpP][+-]|[A-Za-z0-9_.])*)
    |(?<literal>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')
    |(?<odd>\?\?|<:|:>|<%|%>|%:)
    |(?<mark>\.\.\.|<<=|>>=|->|\+\+|--|<<|>>|&&|\|\||\#\#|[-+*/%&^|<>=!]=|[-\[\](){}.&*+~!/%<>^|?:;=,\#])"#;

// No literal but numbers: ast-grep refuses the others in a function in Rust.
const RUST_TOKEN: &str = r"(?xs)
    (?<blank>\s+|//[^\n]*)
    |(?<word>[A-Za-z_][A-Za-z0-9_]*)
    |(?<number>[0-9][A-Za-z0-9_]*)
    |(?<odd>\#)
    |(?<mark>\.\.=|<<=|>>=|::|->|=>|\.\.|<<|>>|&&|\|\||[-+*/%&^|<>=!]=|[-\[\](){}.&*+!/%<>^|?:;=,])";

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Word,
    Number,
    Literal,
    Mark,
}

#[derive(Clone, Copy)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub line: usize,
}

/// A constant that a rewrite defines.
pub struct Constant<'a> {
    pub name: &'a str,
    pub line: usize,
    pub value: Vec<Token<'a>>,
}

pub fn tokens(text: &str) -> Result<Vec<Token<'_>>> {
    split(text, TOKEN)
}

pub fn rust_tokens(text: &str) -> Result<Vec<Token<'_>>> {
    split(text, RUST_TOKEN)
}

fn split<'a>(text: &'a str, token: &str) -> Result<Vec<Token<'a>>> {
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut end = 0;
    for found in Regex::new(token)?.captures_iter(text) {
        let whole = found.get_match();
        ensure!(whole.start() == end, "line {line}: unexpected character");
        end = whole.end();
        let kinds = [
            ("word", Kind::Word),
            ("number", Kind::Number),
            ("literal", Kind::Literal),
            ("mark", Kind::Mark),
        ];
        let kind = kinds
            .iter()
            .find(|(name, _)| found.name(name).is_some())
            .map(|(_, kind)| *kind);
        let text = whole.as_str();
        match kind {
            Some(kind) => tokens.push(Token { kind, text, line }),
            None if found.name("odd").is_some() => bail!("line {line}: unexpected {text}"),
            None => {}
        }
        line += text.matches('\n').count();
    }
    ensure!(end == text.len(), "line {line}: unexpected character");
    Ok(tokens)
}

/// The tokens with a space between each two.
pub fn spaced(tokens: &[Token]) -> String {
    let texts: Vec<_> = tokens.iter().map(|token| token.text).collect();
    texts.join(" ")
}

const RUST_TYPES: [&str; 8] = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"];

/// The value of an integer literal, as 32 bits.
pub fn number(text: &str) -> Option<u32> {
    let text = text.replace('_', "");
    let mut types = RUST_TYPES.iter();
    let digits = types
        .find_map(|name| text.strip_suffix(name))
        .unwrap_or(&text);
    let digits = digits.trim_end_matches(['u', 'U', 'l', 'L']);
    if let Some(bits) = digits.strip_prefix("0b") {
        return u32::from_str_radix(bits, 2).ok();
    }
    let hex = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"));
    let value = match hex {
        Some(hex) => u64::from_str_radix(hex, 16),
        None if digits.len() > 1 && digits.starts_with('0') => u64::from_str_radix(digits, 8),
        None => digits.parse(),
    };
    value.ok().map(|value| value as u32)
}

/// The number that is all there is besides brackets.
pub fn lone_number(tokens: &[Token]) -> Option<u32> {
    let mut rest = tokens
        .iter()
        .filter(|token| !matches!(token.text, "(" | ")"));
    let only = rest.next().filter(|_| rest.next().is_none())?;
    number(only.text)
}

/// The bracket that closes the one at `open`.
pub fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match token.text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(index);
        }
    }
    None
}

pub struct Call {
    /// Where the function's name is.
    pub name: usize,
    pub arguments: Vec<Range<usize>>,
}

/// The calls, and declarations, of the functions and macros `is_wanted` picks.
pub fn calls(tokens: &[Token], is_wanted: impl Fn(&str) -> bool) -> Vec<Call> {
    let mut calls = Vec::new();
    for (name, pair) in tokens.windows(2).enumerate() {
        if pair[0].kind != Kind::Word || pair[1].text != "(" || !is_wanted(pair[0].text) {
            continue;
        }
        let Some(close) = closing(tokens, name + 1) else {
            continue;
        };
        let mut arguments = Vec::new();
        let mut start = name + 2;
        let mut depth = 0;
        for (index, token) in tokens.iter().enumerate().take(close).skip(start) {
            match token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                "," if depth == 0 => {
                    arguments.push(start..index);
                    start = index + 1;
                }
                _ => {}
            }
        }
        arguments.push(start..close);
        calls.push(Call { name, arguments });
    }
    calls
}
