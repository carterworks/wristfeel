//! The preprocessor subset the generated C and the platform headers use.
//!
//! `#include "..."` of a header from the input set, `#include <...>` of the C library
//! headers whose declarations the parser knows, `#define` and `#undef` of object-like and
//! function-like macros (without `#` and `##`), `#ifdef`, `#ifndef`, `#else` and `#endif`.
//! No macro is predefined, as in the Emscripten build of the game (`M68K_TRACE` and
//! `M68K_BUS_EXTERN` stay undefined). Anything else is refused.

use std::collections::{BTreeMap, HashMap};

use crate::error::{Error, ErrorKind};
use crate::lex::{Token, TokenKind, lex};

/// The C library headers whose declarations the parser provides itself.
const SYSTEM_HEADERS: [&str; 3] = ["stdint.h", "string.h", "stddef.h"];
const MAX_INCLUDE_DEPTH: usize = 32;

/// A preprocessed translation unit.
#[derive(Debug)]
pub(crate) struct Preprocessed<'a> {
    pub tokens: Vec<Token<'a>>,
    /// File names, indexed by [`Token::file`].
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

/// Preprocesses the translation unit `name` with source `text`.
///
/// `headers` maps an include name (`"m68k.h"`) to its text. Returns the token stream, or an
/// error naming the file and line of the first directive or macro use outside the subset.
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
                index = self.invoke(&tokens, index, token, &mut Vec::new(), &mut out)?;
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

    /// Expands the macro named by `tokens[index]` and returns the index after its use.
    fn invoke(
        &self,
        tokens: &[Token<'a>],
        index: usize,
        at: Token<'a>,
        disabled: &mut Vec<&'a str>,
        out: &mut Vec<Token<'a>>,
    ) -> Result<usize, Error> {
        let name = tokens[index].text;
        let Some(definition) = self.macros.get(name) else {
            out.push(tokens[index]);
            return Ok(index + 1);
        };
        let Some(params) = &definition.params else {
            disabled.push(name);
            let body: Vec<Token<'a>> = definition.body.iter().map(|t| relocate(*t, at)).collect();
            self.expand(&body, at, disabled, out)?;
            disabled.pop();
            return Ok(index + 1);
        };
        if tokens.get(index + 1).is_none_or(|t| t.text != "(") {
            out.push(tokens[index]);
            return Ok(index + 1);
        }
        let (args, next) = self.arguments(tokens, index + 2, at)?;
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
        Ok(next)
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
                index = self.invoke(tokens, index, at, disabled, out)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn run(headers: &[(&str, &str)], text: &str) -> Result<String, Error> {
        let headers: BTreeMap<String, String> = headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let result = preprocess(&headers, "unit.c", text)?;
        Ok(result
            .tokens
            .iter()
            .map(|t| t.text)
            .collect::<Vec<_>>()
            .join(" "))
    }

    #[test]
    fn expands_function_like_macros_with_nested_arguments() {
        let header = "#define TWICE(x) ((x) + (x))\n#define ONE 1\n";

        let text = run(&[("m.h", header)], "#include \"m.h\"\nTWICE(f(a, ONE));").unwrap();

        assert_eq!(text, "( ( f ( a , 1 ) ) + ( f ( a , 1 ) ) ) ;");
    }

    #[test]
    fn keeps_a_function_like_name_without_arguments() {
        let text = run(&[], "#define F(x) x\nF;").unwrap();

        assert_eq!(text, "F ;");
    }

    #[test]
    fn conditionals_follow_definitions() {
        let source = "#define A\n#ifdef A\nyes\n#else\nno\n#endif\n#ifdef B\nb\n#endif\n#ifndef B\nnb\n#endif";

        assert_eq!(run(&[], source).unwrap(), "yes nb");
    }

    #[test]
    fn nested_inactive_conditionals_stay_inactive() {
        let source = "#ifdef X\n#ifdef Y\na\n#else\nb\n#endif\n#include \"missing.h\"\n#endif\nc";

        assert_eq!(run(&[], source).unwrap(), "c");
    }

    #[test]
    fn include_guard_prevents_redefinition_errors() {
        let header = "#ifndef H\n#define H\n#define V 2\nint v;\n#endif\n";

        let text = run(&[("h.h", header)], "#include \"h.h\"\n#include \"h.h\"\nV").unwrap();

        assert_eq!(text, "int v ; 2");
    }

    #[test]
    fn expansion_relocates_to_the_use() {
        let headers: BTreeMap<String, String> =
            [("h.h".to_string(), "#define M a b\n".to_string())].into();

        let result = preprocess(&headers, "u.c", "#include \"h.h\"\n\nM").unwrap();

        assert!(
            result
                .tokens
                .iter()
                .all(|t| t.line == 3 && result.files[usize::from(t.file)] == "u.c")
        );
    }

    #[test]
    fn refuses_unknown_directives_and_headers() {
        let refused = [
            "#if 1\n#endif",
            "#include <stdio.h>",
            "#include \"none.h\"",
            "#define S(x) #x",
            "#pragma once",
            "#ifdef A",
            "#define F(x) x\nF(1, 2)",
            "#define F(x) x\nF(1",
        ];
        for source in refused {
            let error = run(&[], source).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Preprocess, "{source}");
            assert_eq!(error.file(), Some("unit.c"));
        }
    }

    #[test]
    fn redefinition_must_match() {
        assert!(run(&[], "#define A 1\n#define A 1\nA").is_ok());
        assert!(run(&[], "#define A 1\n#define A 2\nA").is_err());
    }

    #[test]
    fn system_headers_are_accepted() {
        assert_eq!(
            run(&[], "#include <stdint.h>\n#include <string.h>\nx").unwrap(),
            "x"
        );
    }
}
