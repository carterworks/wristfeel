//! Reads a rewrite in Rust as the C that says the same, so that both languages answer to the same rules.

use std::collections::BTreeMap;

use anyhow::{Result, ensure};
use regex::Regex;

use super::c_text::{Constant, Kind, Token, calls, lone_number, rust_tokens};
use super::clocks::is_type_word;

/// What a method of `cpu` is called in C, and whether C passes it the processor first.
const METHODS: [(&str, &str, bool); 10] = [
    ("sync", "SYNC", false),
    ("charge", "CHARGE", false),
    ("refresh_skip", "m68k_refresh_skip", false),
    ("rts", "m68k_rts", false),
    ("jump", "m68k_jump_to", true),
    ("divide_by_zero", "m68k_divide_by_zero", true),
    ("flags_move", "m68k_flags_move", false),
    ("flags_add", "m68k_flags_add", false),
    ("flags_sub", "m68k_flags_sub", false),
    ("flags_cmp", "m68k_flags_cmp", false),
];

pub struct RustText<'a> {
    pub source: Vec<Token<'a>>,
    /// With the value of each constant in its place, and of each jump only a target that is computed.
    pub expanded: Vec<Token<'a>>,
    pub constants: Vec<Constant<'a>>,
}

impl<'a> RustText<'a> {
    pub fn read(text: &'a str, names: &'a str) -> Result<RustText<'a>> {
        let tokens = rust_tokens(text)?;
        let mut constants = Vec::new();
        let mut code = Vec::new();
        for item in tokens.chunk_by(|left, _| left.text != ";") {
            let start = item.iter().position(|token| token.text == "const");
            let Some(start) = start else {
                code.extend_from_slice(item);
                continue;
            };
            code.extend_from_slice(&item[..start]);
            let equals = item.iter().position(|token| token.text == "=");
            let [name, value @ .., _] = &item[start + 1..] else {
                continue;
            };
            ensure!(
                equals.is_some(),
                "line {}: a const without a value",
                name.line
            );
            constants.push(Constant {
                name: name.text,
                line: name.line,
                value: value[equals.unwrap_or(0) - start - 1..].to_vec(),
            });
        }
        let values = Values {
            constants: &constants,
            names: named(names)?,
        };
        let expanded = without_jumps(&as_c(&values.expanded(&code)));
        Ok(RustText {
            source: as_c(&tokens),
            expanded,
            constants,
        })
    }
}

/// The numbers in names.h, by the names they have there.
fn named(names: &str) -> Result<BTreeMap<&str, &str>> {
    let number = Regex::new(r"(?m)^#define (\w+) (0x\w+|\d\w*)$")?;
    let numbers = number.captures_iter(names);
    Ok(numbers
        .filter_map(|found| Some((found.get(1)?.as_str(), found.get(2)?.as_str())))
        .collect())
}

struct Values<'t, 'a> {
    constants: &'t [Constant<'a>],
    names: BTreeMap<&'a str, &'a str>,
}

impl<'a> Values<'_, 'a> {
    fn expanded(&self, tokens: &[Token<'a>]) -> Vec<Token<'a>> {
        let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
        let mut expanded = Vec::new();
        let mut at = 0;
        while let Some(token) = tokens.get(at) {
            let is_path = text(at + 1) == "::";
            let last = if is_path { at + 2 } else { at };
            let is_place = text(last + 1) == "." && matches!(text(last + 2), "address" | "offset");
            let is_method = text(last + 1) == "." && !is_place;
            let own = self.constants.iter().find(|own| own.name == token.text);
            if let Some(own) = own.filter(|_| !is_path) {
                let value = self.expanded(&own.value);
                let inner = [mark("(")].into_iter().chain(value).chain([mark(")")]);
                expanded.extend(inner.map(|inner| Token {
                    line: token.line,
                    ..inner
                }));
                at += 1;
            } else if let Some(number) = self.number(token.text, is_path.then(|| text(last)))
                && !is_method
            {
                expanded.push(Token {
                    kind: Kind::Number,
                    text: number,
                    line: token.line,
                });
                at = last + if is_place { 3 } else { 1 };
            } else {
                expanded.push(*token);
                at += 1;
            }
        }
        expanded
    }

    fn number(&self, first: &str, field: Option<&str>) -> Option<&'a str> {
        let name = field.map_or(first.to_string(), |field| format!("{first}_{field}"));
        let is_constant = field
            .unwrap_or(first)
            .chars()
            .all(|letter| !letter.is_lowercase());
        let name = name.to_lowercase();
        let number = self.names.get(name.as_str());
        let number = number.or_else(|| self.names.get(format!("{name}_addr").as_str()));
        number.copied().filter(|_| is_constant)
    }
}

const fn mark(text: &str) -> Token<'_> {
    Token {
        kind: Kind::Mark,
        text,
        line: 0,
    }
}

fn as_c<'a>(tokens: &[Token<'a>]) -> Vec<Token<'a>> {
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    let mut c = Vec::new();
    let mut heads = Vec::new();
    let mut at = 0;
    while let Some(&token) = tokens.get(at) {
        let mut add = |text, kind| {
            c.push(Token {
                kind,
                text,
                line: token.line,
            });
        };
        if heads.last() == Some(&at) {
            heads.pop();
            add(")", Kind::Mark);
        }
        let method = METHODS.iter().find(|(name, ..)| *name == text(at + 2));
        at += 1;
        match token.text {
            "if" | "while" | "match" | "for" => {
                add(
                    if token.text == "match" {
                        "switch"
                    } else {
                        token.text
                    },
                    Kind::Word,
                );
                add("(", Kind::Mark);
                heads.push(head_end(tokens, at));
            }
            "in" | ".." | "..=" => add(";", Kind::Mark),
            "let" => add("int", Kind::Word),
            "!" => add("~", Kind::Mark),
            "mut" | "?" => {}
            "cpu" if text(at) == "." && text(at + 2) == "(" && method.is_some() => {
                let Some((_, name, takes_cpu)) = method else {
                    continue;
                };
                add(name, Kind::Word);
                add("(", Kind::Mark);
                if *takes_cpu {
                    add("cpu", Kind::Word);
                    add(",", Kind::Mark);
                }
                at += 3;
            }
            word if is_type_word(word) && text(at) == "::" && text(at + 1) == "from" => {
                add("(", Kind::Mark);
                add(word, Kind::Word);
                add(")", Kind::Mark);
                at += 2;
            }
            _ if text(at) == "::" => at += 1,
            word => add(word, token.kind),
        }
    }
    c
}

/// Where the block begins that follows a condition.
fn head_end(tokens: &[Token], start: usize) -> usize {
    let brace = tokens[start..].iter().position(|token| token.text == "{");
    brace.map_or(tokens.len(), |length| start + length)
}

fn without_jumps<'a>(tokens: &[Token<'a>]) -> Vec<Token<'a>> {
    let mut kept = tokens.to_vec();
    for jump in calls(tokens, |name| name == "m68k_jump_to").iter().rev() {
        let target = jump.arguments.get(1).cloned().unwrap_or_default();
        let target = &tokens[target];
        let target = if lone_number(target).is_some() || target.len() == 1 {
            &[]
        } else {
            target
        };
        let end = jump.arguments.last().map_or(jump.name, |last| last.end);
        kept.splice(jump.name..=end, target.iter().copied());
    }
    kept
}
