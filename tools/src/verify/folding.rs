//! Finds the constants a rewrite computes: `LIMIT - 1` is a number it uses as much as one it writes out.

use super::c_text::{Kind, Token, closing, number};
use super::clocks::{accumulators, is_type_word};

const KEYWORDS: &str = " auto break case char const continue default do double else enum extern float for goto if \
    inline int long register restrict return short signed sizeof static struct switch typedef union unsigned \
    void volatile while _Bool asm typeof typeof_unqual ";

pub struct Folded<'t, 'a> {
    pub value: u32,
    /// What a cast narrowed to `value`.
    pub before_cast: Option<u32>,
    /// Where its first token is.
    pub start: usize,
    pub tokens: &'t [Token<'a>],
    /// It is all that a statement adds to a count of clocks.
    pub counts_clocks: bool,
}

pub fn folded<'t, 'a>(tokens: &'t [Token<'a>]) -> Vec<Folded<'t, 'a>> {
    let accumulators = accumulators(tokens);
    let mut found = Vec::new();
    for statement in Parser(tokens).statements() {
        let mut records = Vec::new();
        statement.constants(&mut records);
        let counted = statement.counted(tokens, |name| accumulators.contains(name));
        found.extend(records.into_iter().map(|record| {
            let Constant {
                start,
                end,
                value,
                before_cast,
            } = record;
            Folded {
                value,
                before_cast,
                start,
                tokens: &tokens[start..end],
                counts_clocks: counted.contains(&(start, end)),
            }
        }));
    }
    found
}

struct Constant {
    start: usize,
    end: usize,
    value: u32,
    before_cast: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Name,
    Cast,
    Dereference,
    Binary,
    Assignment,
    Conditional,
    Other,
}

struct Node<'a> {
    shape: Shape,
    operator: &'a str,
    start: usize,
    end: usize,
    value: Option<u32>,
    /// More than one literal.
    compound: bool,
    children: Vec<Node<'a>>,
}

impl<'a> Node<'a> {
    fn new(shape: Shape, start: usize, end: usize, children: Vec<Node<'a>>) -> Node<'a> {
        Node {
            shape,
            operator: "",
            start,
            end,
            value: None,
            compound: false,
            children,
        }
    }

    fn valued(self, value: Option<u32>, compound: bool) -> Node<'a> {
        Node {
            value,
            compound,
            ..self
        }
    }

    fn with(self, operator: &'a str) -> Node<'a> {
        Node { operator, ..self }
    }

    fn constants(&self, found: &mut Vec<Constant>) {
        if let Some(value) = self.value {
            if self.compound {
                let mut inner = self;
                while inner.shape == Shape::Cast {
                    inner = &inner.children[0];
                }
                found.push(Constant {
                    start: self.start,
                    end: self.end,
                    value,
                    before_cast: inner.value.filter(|_| self.shape == Shape::Cast),
                });
            }
            return;
        }
        let family = match self.operator {
            "+" | "-" if self.shape == Shape::Binary => "+",
            "*" | "&" | "|" | "^" if self.shape == Shape::Binary => self.operator,
            _ => {
                self.children
                    .iter()
                    .for_each(|child| child.constants(found));
                return;
            }
        };
        let mut operands = Vec::new();
        self.operands(family, false, &mut operands);
        for run in
            operands.chunk_by(|(left, _), (right, _)| left.value.is_some() && right.value.is_some())
        {
            let (first, last) = (run[0].0, run[run.len() - 1].0);
            if run.len() == 1 {
                first.constants(found);
                continue;
            }
            let values = run.iter().filter_map(|(operand, negated)| {
                let value = operand.value?;
                Some(if *negated {
                    value.wrapping_neg()
                } else {
                    value
                })
            });
            if let Some(value) = values.reduce(|left, right| match family {
                "+" => left.wrapping_add(right),
                "*" => left.wrapping_mul(right),
                "&" => left & right,
                "|" => left | right,
                _ => left ^ right,
            }) {
                found.push(Constant {
                    start: first.start,
                    end: last.end,
                    value,
                    before_cast: None,
                });
            }
        }
    }

    /// The operands of `a + b - c`, each with whether it is subtracted; the same for other operators.
    fn operands<'n>(&'n self, family: &str, negated: bool, found: &mut Vec<(&'n Node<'a>, bool)>) {
        let joins = self.operator == family || (family == "+" && self.operator == "-");
        if self.shape == Shape::Binary && joins {
            self.children[0].operands(family, negated, found);
            self.children[1].operands(family, negated != (self.operator == "-"), found);
        } else {
            found.push((self, negated));
        }
    }

    /// What a statement sets or adds to an accumulator, or either half of a choice between two amounts.
    fn counted(
        &self,
        tokens: &[Token],
        is_accumulator: impl Fn(&str) -> bool,
    ) -> Vec<(usize, usize)> {
        let before = self.start.checked_sub(1).map(|index| tokens[index].text);
        let starts_statement = matches!(before, Some(";" | "{" | "}" | ")" | "else" | "do"));
        let ends_statement = tokens.get(self.end).is_some_and(|token| token.text == ";");
        if self.shape != Shape::Assignment
            || !matches!(self.operator, "=" | "+=")
            || !starts_statement
            || !ends_statement
        {
            return Vec::new();
        }
        let (mut place, amount) = (&self.children[0], &self.children[1]);
        if place.shape == Shape::Dereference {
            place = &place.children[0];
        }
        if place.shape != Shape::Name || !is_accumulator(tokens[place.start].text) {
            return Vec::new();
        }
        let halves = if amount.shape == Shape::Conditional {
            &amount.children[1..]
        } else {
            std::slice::from_ref(amount)
        };
        halves.iter().map(|half| (half.start, half.end)).collect()
    }
}

struct Parser<'t, 'a>(&'t [Token<'a>]);

const CONDITIONAL: u8 = 3;
const ASSIGNMENT: u8 = 2;

fn precedence(operator: &str) -> Option<u8> {
    Some(match operator {
        "||" => 4,
        "&&" => 5,
        "|" => 6,
        "^" => 7,
        "&" => 8,
        "==" | "!=" => 9,
        "<" | "<=" | ">" | ">=" => 10,
        "<<" | ">>" => 11,
        "+" | "-" => 12,
        "*" | "/" | "%" => 13,
        _ => return None,
    })
}

fn is_assignment(operator: &str) -> bool {
    let changed = operator.strip_suffix('=');
    changed.is_some_and(|changed| !matches!(changed, "=" | "!" | "<" | ">"))
}

fn apply(operator: &str, left: u32, right: u32) -> Option<u32> {
    Some(match operator {
        "+" => left.wrapping_add(right),
        "-" => left.wrapping_sub(right),
        "*" => left.wrapping_mul(right),
        "/" => left.checked_div(right)?,
        "%" => left.checked_rem(right)?,
        "<<" => left.checked_shl(right)?,
        ">>" => left.checked_shr(right)?,
        "&" => left & right,
        "|" => left | right,
        "^" => left ^ right,
        "==" => u32::from(left == right),
        "!=" => u32::from(left != right),
        "<" => u32::from(left < right),
        "<=" => u32::from(left <= right),
        ">" => u32::from(left > right),
        ">=" => u32::from(left >= right),
        "&&" => u32::from(left != 0 && right != 0),
        "||" => u32::from(left != 0 || right != 0),
        _ => return None,
    })
}

fn cast(words: &[&str], value: u32) -> u32 {
    let is_any = |names: &[&str]| words.iter().any(|word| names.contains(word));
    let unsigned = words
        .iter()
        .any(|word| word.starts_with('u') || *word == "size_t");
    match (
        is_any(&["char", "int8_t", "uint8_t", "i8", "u8"]),
        is_any(&["short", "int16_t", "uint16_t", "i16", "u16"]),
    ) {
        (true, _) if unsigned => value & 0xFF,
        (true, _) => value as i8 as u32,
        (_, true) if unsigned => value & 0xFFFF,
        (_, true) => value as i16 as u32,
        _ => value,
    }
}

impl<'a> Parser<'_, 'a> {
    fn text(&self, at: usize) -> &'a str {
        self.0.get(at).map_or("", |token| token.text)
    }

    /// Every expression, also those between brackets after `if` and the like.
    fn statements(&self) -> Vec<Node<'a>> {
        let mut found = Vec::new();
        let mut at = 0;
        let mut heads_end = 0;
        while at < self.0.len() {
            if matches!(self.text(at), "if" | "while" | "switch" | "for") {
                heads_end = closing(self.0, at + 1).unwrap_or(at);
                at += 2;
                continue;
            }
            match self.expression(at, 0) {
                Some(node) => {
                    at = node.end;
                    found.push(node);
                }
                None => at += 1,
            }
            // Past the bracket, `(a) *b` would read as a product.
            if at == heads_end {
                at += 1;
            }
        }
        found
    }

    fn expression(&self, at: usize, lowest: u8) -> Option<Node<'a>> {
        let mut left = self.converted(self.unary(at)?);
        loop {
            let operator = self.text(left.end);
            let after = left.end + 1;
            if is_assignment(operator) && lowest <= ASSIGNMENT {
                let Some(right) = self.expression(after, ASSIGNMENT) else {
                    return Some(left);
                };
                let (start, end) = (left.start, right.end);
                left = Node::new(Shape::Assignment, start, end, vec![left, right]).with(operator);
            } else if operator == "?" && lowest <= CONDITIONAL {
                let first = self.expression(after, 0);
                let Some(first) = first.filter(|first| self.text(first.end) == ":") else {
                    return Some(left);
                };
                let Some(second) = self.expression(first.end + 1, CONDITIONAL) else {
                    return Some(left);
                };
                let value = match (left.value, first.value, second.value) {
                    (Some(0), Some(_), second) => second,
                    (Some(_), first, Some(_)) => first,
                    _ => None,
                };
                let (start, end) = (left.start, second.end);
                left = Node::new(Shape::Conditional, start, end, vec![left, first, second])
                    .valued(value, true);
            } else {
                let binding = precedence(operator).filter(|binding| *binding >= lowest);
                let right = binding.and_then(|binding| self.expression(after, binding + 1));
                let Some(right) = right else {
                    return Some(left);
                };
                let values = left.value.zip(right.value);
                let value = values.and_then(|(left, right)| apply(operator, left, right));
                let (start, end) = (left.start, right.end);
                left = Node::new(Shape::Binary, start, end, vec![left, right])
                    .with(operator)
                    .valued(value, true);
            }
        }
    }

    /// Rust's `value as type`.
    fn converted(&self, mut node: Node<'a>) -> Node<'a> {
        while self.text(node.end) == "as" {
            let value = node
                .value
                .map(|value| cast(&[self.text(node.end + 1)], value));
            let (start, end, compound) = (node.start, node.end + 2, node.compound);
            node = Node::new(Shape::Cast, start, end, vec![node]).valued(value, compound);
        }
        node
    }

    /// Rust's `left.wrapping_add(right)` and the like, as the operator they stand for.
    fn wrapping(&self, left: &Node<'a>) -> Option<(&'a str, Node<'a>)> {
        let operator = match self.text(left.end + 1) {
            "wrapping_add" => "+",
            "wrapping_sub" => "-",
            "wrapping_mul" => "*",
            _ => return None,
        };
        let right = self.expression(left.end + 3, 0)?;
        (self.text(right.end) == ")").then_some((operator, right))
    }

    fn unary(&self, at: usize) -> Option<Node<'a>> {
        let operator = self.text(at);
        match operator {
            "sizeof" if self.text(at + 1) == "(" => {
                let close = closing(self.0, at + 1)?;
                Some(Node::new(Shape::Other, at, close + 1, Vec::new()))
            }
            "sizeof" => {
                let operand = self.unary(at + 1)?;
                Some(Node::new(Shape::Other, at, operand.end, vec![operand]))
            }
            "+" | "-" | "~" | "!" | "*" | "&" | "++" | "--" => {
                let operand = self.unary(at + 1)?;
                let value = operand.value.and_then(|value| match operator {
                    "+" => Some(value),
                    "-" => Some(value.wrapping_neg()),
                    "~" => Some(!value),
                    "!" => Some(u32::from(value == 0)),
                    _ => None,
                });
                let shape = match operator {
                    "*" => Shape::Dereference,
                    _ => Shape::Other,
                };
                // `!BIT` is judged as BIT: its value depends on how wide BIT is.
                let compound = operator != "~" || operand.compound;
                Some(Node::new(shape, at, operand.end, vec![operand]).valued(value, compound))
            }
            _ => match self.cast_words(at) {
                Some((words, close)) => {
                    let operand = self.unary(close + 1)?;
                    let kept = operand.value.filter(|_| !words.contains(&"*"));
                    let value = kept.map(|value| cast(&words, value));
                    // A cast of one literal is that literal at another width, so it is judged as written.
                    let compound = operand.compound;
                    let node = Node::new(Shape::Cast, at, operand.end, vec![operand]);
                    Some(node.valued(value, compound))
                }
                None => Some(self.postfix(self.primary(at)?)),
            },
        }
    }

    fn cast_words(&self, at: usize) -> Option<(Vec<&'a str>, usize)> {
        let mut words = Vec::new();
        if self.text(at) != "(" {
            return None;
        }
        for (index, token) in self.0.iter().enumerate().skip(at + 1) {
            let names_struct = words.last() == Some(&"struct") && token.kind == Kind::Word;
            match token.text {
                ")" if words.is_empty() || words == ["struct"] => return None,
                ")" => return Some((words, index)),
                "*" | "struct" => words.push(token.text),
                word if is_type_word(word) || names_struct => words.push(word),
                _ => return None,
            }
        }
        None
    }

    fn primary(&self, at: usize) -> Option<Node<'a>> {
        let token = self.0.get(at)?;
        match token.kind {
            Kind::Number => {
                let node = Node::new(Shape::Other, at, at + 1, Vec::new());
                Some(node.valued(number(token.text), false))
            }
            Kind::Word if KEYWORDS.contains(&format!(" {} ", token.text)) => None,
            Kind::Word => Some(Node::new(Shape::Name, at, at + 1, Vec::new())),
            Kind::Literal => Some(Node::new(Shape::Other, at, at + 1, Vec::new())),
            Kind::Mark if token.text == "(" => {
                let inner = self.expression(at + 1, 0)?;
                if self.text(inner.end) != ")" {
                    return None;
                }
                let (value, compound) = (inner.value, inner.compound);
                let node = Node::new(Shape::Other, at, inner.end + 1, vec![inner]);
                Some(node.valued(value, compound))
            }
            Kind::Mark => None,
        }
    }

    fn postfix(&self, mut node: Node<'a>) -> Node<'a> {
        loop {
            let start = node.start;
            if let Some((operator, right)) = self.wrapping(&node) {
                let values = node.value.zip(right.value);
                let value = values.and_then(|(left, right)| apply(operator, left, right));
                let end = right.end + 1;
                node = Node::new(Shape::Binary, start, end, vec![node, right])
                    .with(operator)
                    .valued(value, true);
                continue;
            }
            node = match self.text(node.end) {
                "(" | "[" => {
                    let Some(close) = closing(self.0, node.end) else {
                        return node;
                    };
                    let mut at = node.end + 1;
                    let mut children = vec![node];
                    while let Some(argument) = self.expression(at, ASSIGNMENT) {
                        at = argument.end + 1;
                        let goes_on = self.text(argument.end) == ",";
                        children.push(argument);
                        if !goes_on {
                            break;
                        }
                    }
                    Node::new(Shape::Other, start, close + 1, children)
                }
                "." | "->" => Node::new(Shape::Other, start, node.end + 2, vec![node]),
                "++" | "--" => Node::new(Shape::Other, start, node.end + 1, vec![node]),
                _ => return node,
            };
        }
    }
}
