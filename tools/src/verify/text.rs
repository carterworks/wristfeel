//! Reads a rewrite, and the original in C, as tokens for the checks of a rewrite's text.

use std::collections::BTreeMap;
use std::ops::Range;

use anyhow::{Result, bail, ensure};
use regex::Regex;

// ast-grep refuses text in quotes in a rewrite, and an attribute, which is `odd` here too.
const TOKEN: &str = r#"(?xs)
    (?<blank>\s+|//[^\n]*|/\*.*?\*/)
    |(?<word>[A-Za-z_][A-Za-z0-9_]*)
    |(?<number>[0-9][A-Za-z0-9_]*)
    |(?<literal>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')
    |(?<odd>\#)
    |(?<mark>\.\.=|<<=|>>=|::|->|=>|\.\.|<<|>>|&&|\|\||[-+*/%&^|<>=!]=|[-\[\](){}.&*+~!/%<>^|?:;=,])"#;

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

pub fn tokens(text: &str) -> Result<Vec<Token<'_>>> {
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut end = 0;
    for found in Regex::new(TOKEN)?.captures_iter(text) {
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

const TYPES: [&str; 8] = ["u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"];

pub fn is_type(word: &str) -> bool {
    TYPES.contains(&word)
}

/// The value of an integer literal, as 32 bits.
pub fn number(text: &str) -> Option<u32> {
    let text = text.replace('_', "");
    let mut suffixes = TYPES.iter().chain(&["u"]);
    let digits = suffixes
        .find_map(|suffix| text.strip_suffix(suffix))
        .unwrap_or(&text);
    let value = if let Some(bits) = digits.strip_prefix("0b") {
        u64::from_str_radix(bits, 2)
    } else if let Some(hex) = digits.strip_prefix("0x") {
        u64::from_str_radix(hex, 16)
    } else {
        digits.parse()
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

/// The calls of the functions and macros `is_wanted` picks.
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

/// The calls of the processor's methods that `is_wanted` picks.
pub fn steps(tokens: &[Token], is_wanted: impl Fn(&str) -> bool) -> Vec<Call> {
    let mut steps = calls(tokens, is_wanted);
    steps.retain(|step| {
        let before = step.name.checked_sub(2).map(|start| &tokens[start..]);
        matches!(before, Some([cpu, dot, ..]) if cpu.text == "cpu" && dot.text == ".")
    });
    steps
}

/// A constant that a rewrite defines.
pub struct Constant<'a> {
    pub name: &'a str,
    pub line: usize,
    pub value: Vec<Token<'a>>,
}

/// The numbers in names.rs, by name or `module::NAME`.
pub type Names<'a> = BTreeMap<String, &'a str>;

pub fn names(text: &str) -> Result<Names<'_>> {
    let line = Regex::new(r"(?m)^(?:pub mod (\w+) \{|pub const (\w+): .* = .*?\b(\w+)\)?;|\}())$")?;
    let mut module = "";
    let mut names = Names::new();
    for found in line.captures_iter(text) {
        if let Some((name, value)) = found.get(2).zip(found.get(3)) {
            let name = name.as_str();
            let path = if module.is_empty() {
                name.to_string()
            } else {
                format!("{module}::{name}")
            };
            names.insert(path, value.as_str());
        } else {
            module = found.get(1).map_or("", |name| name.as_str());
        }
    }
    Ok(names)
}

pub struct Rewrite<'a> {
    pub source: Vec<Token<'a>>,
    /// With the value of each constant in its place, and of each jump only a target that is computed.
    pub expanded: Vec<Token<'a>>,
    pub constants: Vec<Constant<'a>>,
}

impl<'a> Rewrite<'a> {
    pub fn read(text: &'a str, names: &Names<'a>) -> Result<Rewrite<'a>> {
        let source = tokens(text)?;
        let mut constants = Vec::new();
        let mut code = Vec::new();
        for item in source.chunk_by(|left, _| left.text != ";") {
            let start = item.iter().position(|token| token.text == "const");
            let Some(start) = start else {
                code.extend_from_slice(item);
                continue;
            };
            code.extend_from_slice(&item[..start]);
            let Some(name) = item.get(start + 1) else {
                continue;
            };
            let equals = item.iter().position(|token| token.text == "=");
            let Some(equals) = equals.filter(|equals| *equals > start) else {
                bail!("line {}: a const without a value", name.line);
            };
            constants.push(Constant {
                name: name.text,
                line: name.line,
                value: item[equals + 1..item.len() - 1].to_vec(),
            });
        }
        let expanded = without_jumps(&expanded(&code, &constants, names));
        Ok(Rewrite {
            source,
            expanded,
            constants,
        })
    }
}

fn expanded<'a>(
    tokens: &[Token<'a>],
    constants: &[Constant<'a>],
    names: &Names<'a>,
) -> Vec<Token<'a>> {
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    let mut result = Vec::new();
    let mut at = 0;
    while let Some(&token) = tokens.get(at) {
        let is_path = text(at + 1) == "::";
        let last = if is_path { at + 2 } else { at };
        let is_place = text(last + 1) == "." && matches!(text(last + 2), "address" | "offset");
        let is_method = text(last + 1) == "." && !is_place;
        let own = constants.iter().find(|own| own.name == token.text);
        let number = if is_path {
            names.get(&format!("{}::{}", token.text, text(last)))
        } else {
            names.get(token.text)
        };
        if let Some(own) = own.filter(|_| !is_path) {
            let mark = |text| Token {
                kind: Kind::Mark,
                text,
                line: token.line,
            };
            result.push(mark("("));
            let value = expanded(&own.value, constants, names).into_iter();
            result.extend(value.map(|inner| Token {
                line: token.line,
                ..inner
            }));
            result.push(mark(")"));
            at += 1;
        } else if let Some(text) = number.filter(|_| !is_method) {
            result.push(Token {
                kind: Kind::Number,
                text,
                line: token.line,
            });
            at = last + if is_place { 3 } else { 1 };
        } else {
            result.push(token);
            at += 1;
        }
    }
    result
}

fn without_jumps<'a>(tokens: &[Token<'a>]) -> Vec<Token<'a>> {
    let mut kept = tokens.to_vec();
    for jump in steps(tokens, |name| name == "jump").iter().rev() {
        let target = &tokens[jump.arguments[0].clone()];
        let is_named = lone_number(target).is_some() || target.len() == 1;
        let target = if is_named { &[] } else { target };
        let end = jump.arguments.last().map_or(jump.name, |last| last.end);
        kept.splice(jump.name - 2..=end, target.iter().copied());
    }
    kept
}
