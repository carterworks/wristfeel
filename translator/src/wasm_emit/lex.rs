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
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
                space = true;
                continue;
            }
            b'/' if bytes.get(pos + 1) == Some(&b'*') => {
                let start_line = line;
                pos += 2;
                loop {
                    match bytes.get(pos) {
                        None => {
                            return Err(LexError {
                                line: start_line,
                                message: "unterminated comment".into(),
                            });
                        }
                        Some(b'*') if bytes.get(pos + 1) == Some(&b'/') => {
                            pos += 2;
                            break;
                        }
                        Some(b'\n') => {
                            line += 1;
                            pos += 1;
                        }
                        Some(_) => pos += 1,
                    }
                }
                space = true;
                continue;
            }
            _ => {}
        }
        let start = pos;
        let kind = if byte.is_ascii_alphabetic() || byte == b'_' {
            while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
                pos += 1;
            }
            TokenKind::Ident
        } else if byte.is_ascii_digit()
            || (byte == b'.' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit))
        {
            while pos < bytes.len()
                && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_' || bytes[pos] == b'.')
            {
                pos += 1;
            }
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

pub(crate) fn unescape(body: &str) -> Option<Vec<u8>> {
    let bytes = body.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] != b'\\' {
            out.push(bytes[pos]);
            pos += 1;
            continue;
        }
        let escape = *bytes.get(pos + 1)?;
        pos += 2;
        let value = match escape {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => 0x07,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'v' => 0x0b,
            b'\\' | b'\'' | b'"' | b'?' => escape,
            b'0'..=b'7' => {
                let mut value = u32::from(escape - b'0');
                let mut digits = 1;
                while digits < 3 && pos < bytes.len() && (b'0'..=b'7').contains(&bytes[pos]) {
                    value = value * 8 + u32::from(bytes[pos] - b'0');
                    pos += 1;
                    digits += 1;
                }
                u8::try_from(value).ok()?
            }
            b'x' => {
                let start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_hexdigit() {
                    pos += 1;
                }
                let digits = std::str::from_utf8(&bytes[start..pos]).ok()?;
                u8::from_str_radix(digits, 16).ok()?
            }
            _ => return None,
        };
        out.push(value);
    }
    Some(out)
}
