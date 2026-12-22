//! Finds the variables that only count clocks: a sum of instruction costs is no number to explain.

use std::collections::BTreeSet;

use super::c_text::{Kind, Token, calls};

const TYPE_WORDS: &str = " int unsigned signed long short char const int8_t int16_t int32_t int64_t uint8_t uint16_t \
    uint32_t uint64_t intptr_t uintptr_t size_t u8 u16 u32 u64 i8 i16 i32 i64 ";

pub fn is_type_word(word: &str) -> bool {
    TYPE_WORDS.contains(&format!(" {word} "))
}

/// The variables of type int that are only set, added to, charged, or passed by address to a function of the file that
/// does no more with them.
pub fn accumulators<'a>(tokens: &[Token<'a>]) -> BTreeSet<&'a str> {
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    let mut counting = BTreeSet::new();
    let mut pointers = BTreeSet::new();
    let mut settled = BTreeSet::new();
    for at in (1..tokens.len()).filter(|&at| tokens[at].kind == Kind::Word) {
        let is_pointer = at > 1 && text(at - 1) == "*" && text(at - 2) == "int";
        if is_pointer || (text(at - 1) == "int" && text(at + 1) != "(") {
            counting.insert(text(at));
            settled.insert(at);
        }
        if is_pointer {
            pointers.insert(text(at));
        }
        if matches!(text(at + 1), "=" | "+=") {
            settled.insert(at);
        }
    }
    for call in calls(tokens, |name| matches!(name, "CHARGE" | "m68k_charge")) {
        let amount = call.arguments.last().cloned().into_iter().flatten();
        let mut names =
            amount.filter(|&at| !matches!(text(at), "(" | ")") && !is_type_word(text(at)));
        if let (Some(only), None) = (names.next(), names.next()) {
            settled.insert(only);
        }
    }

    let passed = passed(tokens);
    settled.extend(passed.iter().filter_map(|passing| passing.at));
    let is_unsettled = |at: &usize| !settled.contains(at);
    for at in (0..tokens.len()).filter(is_unsettled) {
        counting.remove(text(at));
    }
    counting.retain(|name| {
        !pointers.contains(name) || passed.iter().any(|passing| passing.parameter == *name)
    });
    loop {
        let before = counting.len();
        for passing in &passed {
            let argument = passing.at.map_or("", text);
            if !counting.contains(argument) || !counting.contains(passing.parameter) {
                counting.remove(argument);
                counting.remove(passing.parameter);
            }
        }
        if counting.len() == before {
            return counting;
        }
    }
}

struct Passing<'a> {
    /// The argument's name, when it is `name` or `&name`.
    at: Option<usize>,
    parameter: &'a str,
}

/// What each call of a function of the file passes for its pointers to int.
fn passed<'a>(tokens: &[Token<'a>]) -> Vec<Passing<'a>> {
    let all = calls(tokens, |_| true);
    let (declared, called): (Vec<_>, Vec<_>) = all.iter().partition(|call| {
        let end = call.arguments.last().map_or(0, |last| last.end);
        tokens.get(end + 1).is_some_and(|token| token.text == "{")
            && is_type_before(tokens, call.name)
    });
    let mut passed = Vec::new();
    for function in declared {
        let name = tokens[function.name].text;
        for (index, parameter) in function.arguments.iter().enumerate() {
            let [.., int, star, parameter] = &tokens[parameter.clone()] else {
                continue;
            };
            if int.text != "int" || star.text != "*" {
                continue;
            }
            for call in called.iter().filter(|call| tokens[call.name].text == name) {
                let argument = call.arguments.get(index).cloned().unwrap_or_default();
                let at = match &tokens[argument.clone()] {
                    [name] if name.kind == Kind::Word => Some(argument.start),
                    [and, name] if and.text == "&" && name.kind == Kind::Word => {
                        Some(argument.start + 1)
                    }
                    _ => None,
                };
                passed.push(Passing {
                    at,
                    parameter: parameter.text,
                });
            }
        }
    }
    passed
}

/// Tells `int name(...) {` from `if (...) {`.
fn is_type_before(tokens: &[Token], name: usize) -> bool {
    let before = name.checked_sub(1).map(|index| tokens[index]);
    before
        .is_some_and(|token| token.text == "*" || token.text == "void" || is_type_word(token.text))
}
