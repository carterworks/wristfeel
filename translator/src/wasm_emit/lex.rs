#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    Number,
    Char,
    Str,
    Punct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token<'a> {
    pub kind: TokenKind,
    pub text: &'a str,
    pub file: u16,
    pub line: u32,
    pub bol: bool,
    pub space: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LexError {
    pub line: u32,
    pub message: String,
}

const PUNCTUATORS: [&str; 49] = [
    "<<=", ">>=", "...", "->", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=",
    "-=", "*=", "/=", "%=", "&=", "^=", "|=", "##", "{", "}", "[", "]", "(", ")", ";", ",", ".",
    ":", "?", "~", "!", "+", "-", "*", "/", "%", "<", ">", "=", "&", "|", "^", "#", "\\",
];

pub(crate) fn lex(text: &str, file: u16) -> Result<Vec<Token<'_>>, LexError> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::with_capacity(text.len() / 4);
    let mut pos = 0;
    let mut line = 1u32;
    let mut bol = true;
    let mut space = false;
    while pos < bytes.len() {
        let byte = bytes[pos];
        match byte {
            b'\n' => {
                line += 1;
                pos += 1;
                bol = true;
                space = true;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\x0c' | b'\x0b' => {
                pos += 1;
                space = true;
                continue;
            }
            b'\\' if bytes.get(pos + 1) == Some(&b'\n') => {
                pos += 2;
                line += 1;
                space = true;
                continue;
            }
            b'\\' if bytes.get(pos + 1) == Some(&b'\r') && bytes.get(pos + 2) == Some(&b'\n') => {
                pos += 3;
                line += 1;
                space = true;
                continue;
            }
            b'/' if bytes.get(pos + 1) == Some(&b'/') => {
                pos = run_end(bytes, pos, |b| b != b'\n');
                space = true;
                continue;
            }
            b'/' if bytes.get(pos + 1) == Some(&b'*') => {
                let Some(length) = text[pos + 2..].find("*/") else {
                    return Err(LexError {
                        line,
                        message: "unterminated comment".into(),
                    });
                };
                let end = pos + 2 + length + 2;
                line += text[pos..end].matches('\n').count() as u32;
                pos = end;
                space = true;
                continue;
            }
            _ => {}
        }
        let start = pos;
        let kind = if byte.is_ascii_alphabetic() || byte == b'_' {
            pos = run_end(bytes, pos, |b| b.is_ascii_alphanumeric() || b == b'_');
            TokenKind::Ident
        } else if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit))
        {
            pos = run_end(bytes, pos, |b| {
                b.is_ascii_alphanumeric() || b == b'_' || b == b'.'
            });
            TokenKind::Number
        } else if byte == b'\'' || byte == b'"' {
            pos = quoted_end(bytes, pos, line)?;
            if byte == b'\'' {
                TokenKind::Char
            } else {
                TokenKind::Str
            }
        } else {
            let rest = &text[pos..];
            let Some(punct) = PUNCTUATORS.iter().find(|p| rest.starts_with(**p)) else {
                let character = rest.chars().next().unwrap_or('?');
                return Err(LexError {
                    line,
                    message: format!("stray character {character:?}"),
                });
            };
            pos += punct.len();
            TokenKind::Punct
        };
        tokens.push(Token {
            kind,
            text: &text[start..pos],
            file,
            line,
            bol,
            space,
        });
        bol = false;
        space = false;
    }
    Ok(tokens)
}

fn run_end(bytes: &[u8], start: usize, inside: impl Fn(u8) -> bool) -> usize {
    let length = bytes[start..].iter().take_while(|b| inside(**b)).count();
    start + length
}

fn quoted_end(bytes: &[u8], start: usize, line: u32) -> Result<usize, LexError> {
    let quote = bytes[start];
    let mut pos = start + 1;
    loop {
        match bytes.get(pos) {
            None | Some(b'\n') => {
                return Err(LexError {
                    line,
                    message: "unterminated literal".into(),
                });
            }
            Some(b'\\') => pos += 2,
            Some(&b) if b == quote => return Ok(pos + 1),
            Some(_) => pos += 1,
        }
    }
}

/// The generated code has no escapes in its literals.
pub(crate) fn literal_bytes(body: &str) -> Option<Vec<u8>> {
    (!body.contains('\\')).then(|| body.as_bytes().to_vec())
}
