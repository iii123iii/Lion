use lion_ast::Span;
use lion_diagnostics::{Diagnostic, DiagnosticBundle, DiagnosticPhase, Severity};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // ── Keywords ──────────────────────────────────────────────────────────
    Fn,
    Let,
    Var,
    Return,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    And,
    Or,
    Not,
    Break,
    Continue,
    True,
    False,
    // ── Literals ──────────────────────────────────────────────────────────
    Identifier(String),
    Integer(i64),
    String(String),
    // ── Arithmetic operators ───────────────────────────────────────────────
    Plus,    // +
    Minus,   // -
    Star,    // *
    Slash,   // /
    Percent, // %
    // ── Relational / assignment operators ─────────────────────────────────
    Equals, // =
    EqEq,   // ==
    BangEq, // !=
    Lt,     // <
    Gt,     // >
    LtEq,   // <=
    GtEq,   // >=
    // ── Punctuation ───────────────────────────────────────────────────────
    LParen,   // (
    RParen,   // )
    Comma,    // ,
    Colon,    // :
    LBracket, // [
    RBracket, // ]
    // ── Structure ─────────────────────────────────────────────────────────
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub column: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Error)]
pub enum LexError {
    #[error("unexpected indentation on line {line}")]
    InvalidIndentation { line: usize },
    #[error("unterminated string on line {line}")]
    UnterminatedString { line: usize },
    #[error("unexpected character '{character}' on line {line}, column {column}")]
    UnexpectedCharacter {
        character: char,
        line: usize,
        column: usize,
    },
}

impl LexError {
    pub fn to_diagnostic(&self, source: &str) -> DiagnosticBundle {
        let (code, message, span, help) = match self {
            LexError::InvalidIndentation { line } => (
                "E1001",
                "invalid indentation".to_string(),
                line_span(source, *line, 1),
                Some("indentation must use multiples of four spaces".to_string()),
            ),
            LexError::UnterminatedString { line } => (
                "E1002",
                "unterminated string".to_string(),
                line_span(source, *line, line_len(source, *line).max(1)),
                Some("close the string with a matching `\"`".to_string()),
            ),
            LexError::UnexpectedCharacter {
                character,
                line,
                column,
            } => (
                "E1003",
                format!("unexpected character `{character}`"),
                line_span(source, *line, *column),
                Some("remove the character or replace it with a valid Lion token".to_string()),
            ),
        };

        let mut bundle = DiagnosticBundle::default();
        bundle.push(Diagnostic {
            severity: Severity::Error,
            phase: DiagnosticPhase::Lex,
            code,
            message,
            primary_span: span,
            labels: Vec::new(),
            notes: Vec::new(),
            help,
        });
        bundle
    }
}

fn line_span(source: &str, line: usize, column: usize) -> Span {
    let text = source
        .lines()
        .nth(line.saturating_sub(1))
        .unwrap_or_default();
    let column = column.min(text.len().saturating_add(1)).max(1);
    Span {
        file_id: 0,
        start_byte: 0,
        end_byte: 0,
        start_line: line,
        start_col: column,
        end_line: line,
        end_col: column + 1,
    }
}

fn line_len(source: &str, line: usize) -> usize {
    source
        .lines()
        .nth(line.saturating_sub(1))
        .map(str::len)
        .unwrap_or(1)
}

pub fn lex(source: &str) -> Result<Vec<Token>, LexError> {
    let mut tokens = Vec::new();
    let mut indent_stack = vec![0usize];
    let mut line_start = 0usize;

    for (line_index, raw_line) in source.lines().enumerate() {
        let line = line_index + 1;
        if raw_line.trim().is_empty() {
            line_start += raw_line.len() + 1;
            continue;
        }

        let indent = raw_line.chars().take_while(|ch| *ch == ' ').count();
        if indent % 4 != 0 {
            return Err(LexError::InvalidIndentation { line });
        }

        let current_indent = *indent_stack.last().expect("indent stack is never empty");
        if indent > current_indent {
            indent_stack.push(indent);
            tokens.push(Token {
                kind: TokenKind::Indent,
                line,
                column: 1,
                start: line_start,
                end: line_start,
            });
        } else {
            while indent < *indent_stack.last().expect("indent stack is never empty") {
                indent_stack.pop();
                tokens.push(Token {
                    kind: TokenKind::Dedent,
                    line,
                    column: 1,
                    start: line_start,
                    end: line_start,
                });
            }
            if indent != *indent_stack.last().expect("indent stack is never empty") {
                return Err(LexError::InvalidIndentation { line });
            }
        }

        let mut column = indent + 1;
        let mut chars = raw_line[indent..].char_indices().peekable();

        while let Some((offset, ch)) = chars.next() {
            let token_start = line_start + indent + offset;
            match ch {
                ' ' | '\t' => {}
                '#' => break,

                // ── Single-char arithmetic ─────────────────────────────
                '+' => push_simple(
                    &mut tokens,
                    TokenKind::Plus,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                '-' => push_simple(
                    &mut tokens,
                    TokenKind::Minus,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                '*' => push_simple(
                    &mut tokens,
                    TokenKind::Star,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                '/' => push_simple(
                    &mut tokens,
                    TokenKind::Slash,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                '%' => push_simple(
                    &mut tokens,
                    TokenKind::Percent,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),

                // ── Punctuation ───────────────────────────────────────
                '(' => push_simple(
                    &mut tokens,
                    TokenKind::LParen,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                ')' => push_simple(
                    &mut tokens,
                    TokenKind::RParen,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                ',' => push_simple(
                    &mut tokens,
                    TokenKind::Comma,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                ':' => push_simple(
                    &mut tokens,
                    TokenKind::Colon,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                '[' => push_simple(
                    &mut tokens,
                    TokenKind::LBracket,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),
                ']' => push_simple(
                    &mut tokens,
                    TokenKind::RBracket,
                    line,
                    column,
                    token_start,
                    token_start + 1,
                ),

                // ── = vs == ──────────────────────────────────────────
                '=' => {
                    if matches!(chars.peek(), Some((_, '='))) {
                        let (next_offset, _) = chars.next().expect("peeked char should exist");
                        column += 1;
                        push_simple(
                            &mut tokens,
                            TokenKind::EqEq,
                            line,
                            column - 1,
                            token_start,
                            line_start + indent + next_offset + 1,
                        );
                    } else {
                        push_simple(
                            &mut tokens,
                            TokenKind::Equals,
                            line,
                            column,
                            token_start,
                            token_start + 1,
                        );
                    }
                }

                // ── != ───────────────────────────────────────────────
                '!' => {
                    if matches!(chars.peek(), Some((_, '='))) {
                        let (next_offset, _) = chars.next().expect("peeked char should exist");
                        column += 1;
                        push_simple(
                            &mut tokens,
                            TokenKind::BangEq,
                            line,
                            column - 1,
                            token_start,
                            line_start + indent + next_offset + 1,
                        );
                    } else {
                        return Err(LexError::UnexpectedCharacter {
                            character: '!',
                            line,
                            column,
                        });
                    }
                }

                // ── < vs <= ───────────────────────────────────────────
                '<' => {
                    if matches!(chars.peek(), Some((_, '='))) {
                        let (next_offset, _) = chars.next().expect("peeked char should exist");
                        column += 1;
                        push_simple(
                            &mut tokens,
                            TokenKind::LtEq,
                            line,
                            column - 1,
                            token_start,
                            line_start + indent + next_offset + 1,
                        );
                    } else {
                        push_simple(
                            &mut tokens,
                            TokenKind::Lt,
                            line,
                            column,
                            token_start,
                            token_start + 1,
                        );
                    }
                }

                // ── > vs >= ───────────────────────────────────────────
                '>' => {
                    if matches!(chars.peek(), Some((_, '='))) {
                        let (next_offset, _) = chars.next().expect("peeked char should exist");
                        column += 1;
                        push_simple(
                            &mut tokens,
                            TokenKind::GtEq,
                            line,
                            column - 1,
                            token_start,
                            line_start + indent + next_offset + 1,
                        );
                    } else {
                        push_simple(
                            &mut tokens,
                            TokenKind::Gt,
                            line,
                            column,
                            token_start,
                            token_start + 1,
                        );
                    }
                }

                // ── String literal ────────────────────────────────────
                '"' => {
                    let start = column;
                    let mut value = std::string::String::new();
                    let mut terminated = false;
                    while let Some((_, next)) = chars.next() {
                        column += 1;
                        if next == '\\' {
                            let (_, escaped) =
                                chars.next().ok_or(LexError::UnterminatedString { line })?;
                            column += 1;
                            let decoded = match escaped {
                                '"' => '"',
                                '\\' => '\\',
                                'n' => '\n',
                                'r' => '\r',
                                't' => '\t',
                                other => other,
                            };
                            value.push(decoded);
                            continue;
                        }
                        if next == '"' {
                            terminated = true;
                            break;
                        }
                        value.push(next);
                    }
                    if !terminated {
                        return Err(LexError::UnterminatedString { line });
                    }
                    tokens.push(Token {
                        kind: TokenKind::String(value),
                        line,
                        column: start,
                        start: token_start,
                        end: line_start
                            + raw_line.len().min(indent + offset + (column - start) + 1),
                    });
                }

                // ── Integer literal ───────────────────────────────────
                '0'..='9' => {
                    let start = column;
                    let mut value = ch.to_string();
                    let mut end = token_start + 1;
                    while let Some((next_offset, next)) = chars.peek() {
                        if next.is_ascii_digit() {
                            value.push(*next);
                            end = line_start + indent + *next_offset + 1;
                            chars.next();
                            column += 1;
                        } else {
                            break;
                        }
                    }
                    tokens.push(Token {
                        kind: TokenKind::Integer(value.parse().expect("digits parse")),
                        line,
                        column: start,
                        start: token_start,
                        end,
                    });
                }

                // ── Identifier / keyword ──────────────────────────────
                'A'..='Z' | 'a'..='z' | '_' => {
                    let start = column;
                    let mut value = ch.to_string();
                    let mut end = token_start + 1;
                    while let Some((next_offset, next)) = chars.peek() {
                        if next.is_ascii_alphanumeric() || *next == '_' {
                            value.push(*next);
                            end = line_start + indent + *next_offset + 1;
                            chars.next();
                            column += 1;
                        } else {
                            break;
                        }
                    }
                    let kind = match value.as_str() {
                        "fn" => TokenKind::Fn,
                        "let" => TokenKind::Let,
                        "var" => TokenKind::Var,
                        "return" => TokenKind::Return,
                        "if" => TokenKind::If,
                        "elif" => TokenKind::Elif,
                        "else" => TokenKind::Else,
                        "while" => TokenKind::While,
                        "for" => TokenKind::For,
                        "in" => TokenKind::In,
                        "and" => TokenKind::And,
                        "or" => TokenKind::Or,
                        "not" => TokenKind::Not,
                        "break" => TokenKind::Break,
                        "continue" => TokenKind::Continue,
                        "true" => TokenKind::True,
                        "false" => TokenKind::False,
                        _ => TokenKind::Identifier(value),
                    };
                    tokens.push(Token {
                        kind,
                        line,
                        column: start,
                        start: token_start,
                        end,
                    });
                }

                other => {
                    return Err(LexError::UnexpectedCharacter {
                        character: other,
                        line,
                        column,
                    });
                }
            }
            column += 1;
        }

        tokens.push(Token {
            kind: TokenKind::Newline,
            line,
            column,
            start: line_start + raw_line.len(),
            end: line_start + raw_line.len(),
        });
        line_start += raw_line.len() + 1;
    }

    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(Token {
            kind: TokenKind::Dedent,
            line: source.lines().count().max(1),
            column: 1,
            start: source.len(),
            end: source.len(),
        });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line: source.lines().count().max(1),
        column: 1,
        start: source.len(),
        end: source.len(),
    });

    Ok(tokens)
}

fn push_simple(
    tokens: &mut Vec<Token>,
    kind: TokenKind,
    line: usize,
    column: usize,
    start: usize,
    end: usize,
) {
    tokens.push(Token {
        kind,
        line,
        column,
        start,
        end,
    });
}

#[cfg(test)]
mod tests {
    use super::{TokenKind, lex};

    #[test]
    fn lexes_indented_function() {
        let tokens = lex("fn main():\n    print(\"hi\")\n").expect("lexing should succeed");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Indent));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Dedent));
    }

    #[test]
    fn skips_comments() {
        let tokens = lex("# comment\nfn main():\n    # nested\n    print(\"hi\")\n")
            .expect("lexing should succeed");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Fn));
        assert!(
            !tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::Identifier(n) if n == "comment"))
        );
    }

    #[test]
    fn rejects_bad_indentation() {
        assert!(lex("fn main():\n  print(\"hi\")\n").is_err());
    }

    #[test]
    fn lexes_escaped_string_content() {
        let tokens =
            lex("fn main():\n    print(\"{\\\"a\\\":1}\")\n").expect("lexing should succeed");
        assert!(
            tokens
                .iter()
                .any(|t| matches!(&t.kind, TokenKind::String(v) if v == "{\"a\":1}"))
        );
    }

    #[test]
    fn lexes_arithmetic_operators() {
        let tokens =
            lex("fn main():\n    let x = 1 + 2 - 3 * 4 / 5 % 6\n").expect("lexing should succeed");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Plus));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Minus));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Star));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Slash));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Percent));
    }

    #[test]
    fn lexes_comparison_operators() {
        let tokens = lex("fn main():\n    let a = 1 == 2\n    let b = 3 != 4\n    let c = 5 < 6\n    let d = 7 > 8\n    let e = 9 <= 10\n    let f = 11 >= 12\n")
            .expect("lexing should succeed");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::EqEq));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::BangEq));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Lt));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Gt));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::LtEq));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::GtEq));
    }

    #[test]
    fn lexes_keywords() {
        let src = "if elif else while for in and or not break continue true false\n";
        let tokens = lex(&format!("fn main():\n    {src}")).expect("lexing should succeed");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::If));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::While));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::For));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::True));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::False));
    }
}
