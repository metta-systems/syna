//! Tokenization for Slint and the restricted QML frontend.
use super::{Diagnostic, Span};

pub struct Token<'a> {
    pub text: &'a str,
    pub span: Span,
}

pub fn tokens<'a>(file: &str, source: &'a str) -> Result<Vec<Token<'a>>, Diagnostic> {
    let mut result = Vec::new();
    let mut rest = source;
    let (mut line, mut column) = (1, 1);
    while let Some(first) = rest.chars().next() {
        let start = source.len() - rest.len();
        let mut span = Span {
            bytes: start..start + first.len_utf8(),
            line,
            column,
        };
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if first == '"' {
            let mut escaped = false;
            rest.char_indices()
                .skip(1)
                .take_while(|(_, letter)| *letter != '\n')
                .find_map(|(index, letter)| {
                    if !escaped && letter == '"' {
                        return Some(index + 1);
                    }
                    escaped = !escaped && letter == '\\';
                    None
                })
                .ok_or_else(|| Diagnostic::new(file, span.clone(), "unterminated string"))?
        } else if first.is_ascii_alphabetic() || first == '_' {
            rest.bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
                .count()
        } else if first.is_ascii_digit() {
            rest.bytes()
                .take_while(|byte| byte.is_ascii_digit() || *byte == b'.')
                .count()
        } else if [":=", "=>", ">=", "<=", "==", "!="]
            .iter()
            .any(|op| rest.starts_with(op))
        {
            2
        } else {
            first.len_utf8()
        };
        let text = &rest[..length];
        span.bytes.end = start + length;
        if !first.is_whitespace() && !text.starts_with("//") {
            result.push(Token { text, span })
        }
        if first == '\n' {
            line += 1;
            column = 1
        } else {
            column += text.chars().count()
        }
        rest = &rest[length..];
    }
    result.push(Token {
        text: "",
        span: Span {
            bytes: source.len()..source.len(),
            line,
            column,
        },
    });
    Ok(result)
}
