use std::collections::{BTreeMap, HashMap};

use crate::wasm_emit::error::{Error, ErrorKind};
use crate::wasm_emit::lex::{Token, TokenKind, lex};

const SYSTEM_HEADERS: [&str; 3] = ["stdint.h", "string.h", "stddef.h"];
const MAX_INCLUDE_DEPTH: usize = 32;

#[derive(Debug)]
pub(crate) struct Preprocessed<'a> {
    pub tokens: Vec<Token<'a>>,
    pub files: Vec<&'a str>,
}

#[derive(Debug, Clone, PartialEq)]
struct Macro<'a> {
    params: Option<Vec<&'a str>>,
    body: Vec<Token<'a>>,
}

impl Macro<'_> {
    fn same_as(&self, other: &Macro<'_>) -> bool {
        self.params == other.params
            && self.body.len() == other.body.len()
            && self
                .body
                .iter()
                .zip(&other.body)
                .all(|(a, b)| a.text == b.text)
    }
}

#[derive(Debug, Clone, Copy)]
struct Conditional {
    parent_active: bool,
    active: bool,
    else_seen: bool,
    line: u32,
}

struct State<'a> {
    headers: &'a BTreeMap<String, String>,
    macros: HashMap<&'a str, Macro<'a>>,
    files: Vec<&'a str>,
    out: Vec<Token<'a>>,
}

pub(crate) fn preprocess<'a>(
    headers: &'a BTreeMap<String, String>,
    name: &'a str,
    text: &'a str,
) -> Result<Preprocessed<'a>, Error> {
    let mut state = State {
        headers,
        macros: HashMap::new(),
        files: Vec::new(),
        out: Vec::with_capacity(text.len() / 3),
    };
    state.file(name, text, 0)?;
    Ok(Preprocessed {
        tokens: state.out,
        files: state.files,
    })
}

impl<'a> State<'a> {
    fn error(&self, file: u16, line: u32, message: impl Into<String>) -> Error {
        let name = self.files.get(usize::from(file)).copied().unwrap_or("?");
        Error::at(ErrorKind::Preprocess, name, line, message)
    }

    fn file(&mut self, name: &'a str, text: &'a str, depth: usize) -> Result<(), Error> {
        let id = u16::try_from(self.files.len())
            .map_err(|_| Error::at(ErrorKind::Preprocess, name, 0, "too many files"))?;
        self.files.push(name);
        let tokens =
            lex(text, id).map_err(|e| Error::at(ErrorKind::Lex, name, e.line, e.message))?;
        let mut conditionals: Vec<Conditional> = Vec::new();
        let mut index = 0;
        while index < tokens.len() {
            let token = tokens[index];
            if token.bol && token.kind == TokenKind::Punct && token.text == "#" {
                let mut end = index + 1;
                while end < tokens.len() && !tokens[end].bol {
                    end += 1;
                }
                self.directive(&tokens[index + 1..end], token, &mut conditionals, depth)?;
                index = end;
                continue;
            }
            if conditionals.last().is_some_and(|c| !c.active) {
                index += 1;
                continue;
            }
            if token.kind == TokenKind::Ident && self.macros.contains_key(token.text) {
                let mut out = Vec::new();
                index += self.invoke(&tokens[index..], token, &mut Vec::new(), &mut out)?;
                self.out.extend(out);
            } else {
                self.out.push(token);
                index += 1;
            }
        }
        if let Some(open) = conditionals.last() {
            return Err(self.error(id, open.line, "conditional directive without #endif"));
        }
        Ok(())
    }

    fn directive(
        &mut self,
        tokens: &[Token<'a>],
        hash: Token<'a>,
        conditionals: &mut Vec<Conditional>,
        depth: usize,
    ) -> Result<(), Error> {
        let Some(&name) = tokens.first() else {
            return Ok(());
        };
        let active = conditionals.last().is_none_or(|c| c.active);
        let error = |message: String| self.error(hash.file, hash.line, message);
        match name.text {
            "ifdef" | "ifndef" => {
                let macro_name = single_ident(tokens)
                    .ok_or_else(|| error(format!("#{} needs one macro name", name.text)))?;
                let defined = self.macros.contains_key(macro_name);
                conditionals.push(Conditional {
                    parent_active: active,
                    active: active && (defined == (name.text == "ifdef")),
                    else_seen: false,
                    line: hash.line,
                });
            }
            "else" => {
                let top = conditionals
                    .last_mut()
                    .ok_or_else(|| error("#else without #if".into()))?;
                if top.else_seen {
                    return Err(error("second #else".into()));
                }
                top.else_seen = true;
                top.active = top.parent_active && !top.active;
            }
            "endif" => {
                conditionals
                    .pop()
                    .ok_or_else(|| error("#endif without #if".into()))?;
            }
            _ if !active => {}
            "include" => self.include(tokens, hash, depth)?,
            "define" => self.define(tokens, hash)?,
            "undef" => {
                let macro_name =
                    single_ident(tokens).ok_or_else(|| error("#undef needs one name".into()))?;
                self.macros.remove(macro_name);
            }
            other => return Err(error(format!("directive #{other} is not supported"))),
        }
        Ok(())
    }

    fn include(
        &mut self,
        tokens: &[Token<'a>],
        hash: Token<'a>,
        depth: usize,
    ) -> Result<(), Error> {
        let error = |message: String| self.error(hash.file, hash.line, message);
        match tokens.get(1) {
            Some(t) if t.kind == TokenKind::Str && tokens.len() == 2 => {
                let header = &t.text[1..t.text.len() - 1];
                let (key, text) = self
                    .headers
                    .get_key_value(header)
                    .ok_or_else(|| error(format!("header \"{header}\" is not in the input")))?;
                if depth >= MAX_INCLUDE_DEPTH {
                    return Err(error("headers nested too deeply".into()));
                }
                self.file(key, text, depth + 1)
            }
            Some(t) if t.text == "<" && tokens.last().is_some_and(|t| t.text == ">") => {
                let header: String = tokens[2..tokens.len() - 1].iter().map(|t| t.text).collect();
                if SYSTEM_HEADERS.contains(&header.as_str()) {
                    Ok(())
                } else {
                    Err(error(format!("system header <{header}> is not supported")))
                }
            }
            _ => Err(error("malformed #include".into())),
        }
    }

    fn define(&mut self, tokens: &[Token<'a>], hash: Token<'a>) -> Result<(), Error> {
        let error = |message: String| self.error(hash.file, hash.line, message);
        let name = tokens
            .get(1)
            .filter(|t| t.kind == TokenKind::Ident)
            .ok_or_else(|| error("#define needs a name".into()))?;
        let mut body_start = 2;
        let params = match tokens.get(2) {
            Some(open) if open.text == "(" && !open.space => {
                let mut params = Vec::new();
                let mut index = 3;
                if tokens.get(3).is_some_and(|t| t.text == ")") {
                    index = 4;
                } else {
                    loop {
                        let token = tokens
                            .get(index)
                            .ok_or_else(|| error("unterminated macro parameter list".into()))?;
                        if token.kind != TokenKind::Ident {
                            return Err(error(format!("macro parameter {:?}", token.text)));
                        }
                        params.push(token.text);
                        let separator = tokens
                            .get(index + 1)
                            .ok_or_else(|| error("unterminated macro parameter list".into()))?;
                        index += 2;
                        match separator.text {
                            ")" => break,
                            "," => {}
                            other => {
                                return Err(error(format!("macro parameter list has {other:?}")));
                            }
                        }
                    }
                }
                body_start = index;
                Some(params)
            }
            _ => None,
        };
        let body: Vec<Token<'a>> = tokens.get(body_start..).unwrap_or_default().to_vec();
        if let Some(op) = body.iter().find(|t| t.text == "#" || t.text == "##") {
            return Err(error(format!(
                "operator {} in macro {}",
                op.text, name.text
            )));
        }
        let definition = Macro { params, body };
        if let Some(existing) = self.macros.get(name.text)
            && !existing.same_as(&definition)
        {
            return Err(error(format!("macro {} redefined differently", name.text)));
        }
        self.macros.insert(name.text, definition);
        Ok(())
    }

    /// Expands the macro use `tokens` starts with and returns how many tokens it took.
    fn invoke(
        &self,
        tokens: &[Token<'a>],
        at: Token<'a>,
        disabled: &mut Vec<&'a str>,
        out: &mut Vec<Token<'a>>,
    ) -> Result<usize, Error> {
        let name = tokens[0].text;
        let Some(definition) = self.macros.get(name) else {
            out.push(tokens[0]);
            return Ok(1);
        };
        let Some(params) = &definition.params else {
            disabled.push(name);
            let body: Vec<Token<'a>> = definition.body.iter().map(|t| relocate(*t, at)).collect();
            self.expand(&body, at, disabled, out)?;
            disabled.pop();
            return Ok(1);
        };
        if tokens.get(1).is_none_or(|t| t.text != "(") {
            out.push(tokens[0]);
            return Ok(1);
        }
        let (args, taken) = self.arguments(tokens, 2, at)?;
        let args_given = if params.is_empty() && args.len() == 1 && args[0].is_empty() {
            0
        } else {
            args.len()
        };
        if args_given != params.len() {
            return Err(self.error(
                at.file,
                at.line,
                format!(
                    "macro {name} takes {} arguments, got {args_given}",
                    params.len()
                ),
            ));
        }
        let mut expanded_args = Vec::with_capacity(args.len());
        for arg in &args {
            let mut expanded = Vec::new();
            self.expand(arg, at, disabled, &mut expanded)?;
            expanded_args.push(expanded);
        }
        let mut body = Vec::with_capacity(definition.body.len() * 2);
        for token in &definition.body {
            match params.iter().position(|p| *p == token.text) {
                Some(param) if token.kind == TokenKind::Ident => {
                    body.extend(expanded_args[param].iter().map(|t| relocate(*t, at)));
                }
                _ => body.push(relocate(*token, at)),
            }
        }
        disabled.push(name);
        self.expand(&body, at, disabled, out)?;
        disabled.pop();
        Ok(taken)
    }

    fn arguments(
        &self,
        tokens: &[Token<'a>],
        start: usize,
        at: Token<'a>,
    ) -> Result<(Vec<Vec<Token<'a>>>, usize), Error> {
        let mut args = vec![Vec::new()];
        let mut nesting = 0usize;
        let mut index = start;
        loop {
            let token = tokens
                .get(index)
                .filter(|t| !(t.bol && t.text == "#"))
                .ok_or_else(|| {
                    self.error(
                        at.file,
                        at.line,
                        format!("unterminated use of macro {}", at.text),
                    )
                })?;
            index += 1;
            match token.text {
                "(" => nesting += 1,
                ")" if nesting == 0 => return Ok((args, index)),
                ")" => nesting -= 1,
                "," if nesting == 0 => {
                    args.push(Vec::new());
                    continue;
                }
                _ => {}
            }
            if let Some(last) = args.last_mut() {
                last.push(*token);
            }
        }
    }

    fn expand(
        &self,
        tokens: &[Token<'a>],
        at: Token<'a>,
        disabled: &mut Vec<&'a str>,
        out: &mut Vec<Token<'a>>,
    ) -> Result<(), Error> {
        let mut index = 0;
        while index < tokens.len() {
            let token = tokens[index];
            if token.kind == TokenKind::Ident
                && self.macros.contains_key(token.text)
                && !disabled.contains(&token.text)
            {
                index += self.invoke(&tokens[index..], at, disabled, out)?;
            } else {
                out.push(token);
                index += 1;
            }
        }
        Ok(())
    }
}

fn single_ident<'a>(tokens: &[Token<'a>]) -> Option<&'a str> {
    match tokens {
        [_, name] if name.kind == TokenKind::Ident => Some(name.text),
        _ => None,
    }
}

fn relocate<'a>(token: Token<'a>, at: Token<'a>) -> Token<'a> {
    Token {
        file: at.file,
        line: at.line,
        bol: false,
        ..token
    }
}
