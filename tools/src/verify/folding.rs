//! Finds the constants a rewrite computes: `LIMIT - 1` is a number it uses as much as one it writes out.

use super::text::{Kind, Token, closing, is_type, number};

const KEYWORDS: &str =
    " break const continue else fn for if in let loop match mut pub return while ";

pub struct Folded<'t, 'a> {
    pub value: u32,
    /// What a cast narrowed to `value`.
    pub before_cast: Option<u32>,
    /// Where its first token is.
    pub start: usize,
    pub tokens: &'t [Token<'a>],
}

pub fn folded<'t, 'a>(tokens: &'t [Token<'a>]) -> Vec<Folded<'t, 'a>> {
    let mut found = Vec::new();
    for statement in Parser(tokens).statements() {
        statement.constants(&mut found);
    }
    let folded = found.into_iter().map(|constant| Folded {
        value: constant.value,
        before_cast: constant.before_cast,
        start: constant.start,
        tokens: &tokens[constant.start..constant.end],
    });
    folded.collect()
}

struct Constant {
    start: usize,
    end: usize,
    value: u32,
    before_cast: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Cast,
    Binary,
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
}

struct Parser<'t, 'a>(&'t [Token<'a>]);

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
    changed.is_some_and(|changed| !matches!(changed, "=" | "!" | "<" | ">" | ".."))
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

fn cast(kind: &str, value: u32) -> u32 {
    match kind {
        "u8" => value & 0xFF,
        "i8" => value as i8 as u32,
        "u16" => value & 0xFFFF,
        "i16" => value as i16 as u32,
        _ => value,
    }
}

impl<'a> Parser<'_, 'a> {
    fn text(&self, at: usize) -> &'a str {
        self.0.get(at).map_or("", |token| token.text)
    }

    fn statements(&self) -> Vec<Node<'a>> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < self.0.len() {
            match self.expression(at, 0) {
                Some(node) => {
                    at = node.end;
                    found.push(node);
                }
                None => at += 1,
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
                left = Node::new(Shape::Other, start, end, vec![left, right]);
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

    /// `value as type`.
    fn converted(&self, mut node: Node<'a>) -> Node<'a> {
        while self.text(node.end) == "as" {
            let value = node.value.map(|value| cast(self.text(node.end + 1), value));
            let (start, end, compound) = (node.start, node.end + 2, node.compound);
            node = Node::new(Shape::Cast, start, end, vec![node]).valued(value, compound);
        }
        node
    }

    /// `left.wrapping_add(right)` and the like, as the operator they stand for.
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
        if !matches!(operator, "-" | "!" | "*" | "&") {
            return Some(self.postfix(self.primary(at)?));
        }
        let operand = self.unary(at + 1)?;
        let value = operand.value.and_then(|value| match operator {
            "-" => Some(value.wrapping_neg()),
            "!" => Some(!value),
            _ => None,
        });
        // `!BIT` is judged as BIT: its value depends on how wide BIT is.
        let compound = operator != "!" || operand.compound;
        Some(Node::new(Shape::Other, at, operand.end, vec![operand]).valued(value, compound))
    }

    /// `type::from(value)`.
    fn conversion(&self, at: usize) -> Option<Node<'a>> {
        let is_conversion = is_type(self.text(at))
            && self.text(at + 1) == "::"
            && self.text(at + 2) == "from"
            && self.text(at + 3) == "(";
        let operand = is_conversion.then(|| self.primary(at + 3))??;
        // One literal at another width is judged as written.
        let (value, compound) = (operand.value, operand.compound);
        let value = value.map(|value| cast(self.text(at), value));
        let node = Node::new(Shape::Cast, at, operand.end, vec![operand]);
        Some(node.valued(value, compound))
    }

    fn primary(&self, at: usize) -> Option<Node<'a>> {
        let token = self.0.get(at)?;
        match token.kind {
            Kind::Number => {
                let node = Node::new(Shape::Other, at, at + 1, Vec::new());
                Some(node.valued(number(token.text), false))
            }
            Kind::Word if KEYWORDS.contains(&format!(" {} ", token.text)) => None,
            Kind::Word => {
                let is_path = self.text(at + 1) == "::";
                let end = if is_path { at + 3 } else { at + 1 };
                let name = Node::new(Shape::Other, at, end, Vec::new());
                self.conversion(at).or(Some(name))
            }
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
                "." => Node::new(Shape::Other, start, node.end + 2, vec![node]),
                _ => return node,
            };
        }
    }
}
