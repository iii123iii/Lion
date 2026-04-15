use lion_ast::{
    BinOp, Expr, ExprKind, Function, Ident, Module, Param, Span, Stmt, StmtKind, UnaryOp,
};
use lion_lexer::{Token, TokenKind};

use crate::ParseError;

pub fn parse_module(tokens: &[Token]) -> Result<Module, ParseError> {
    Parser::new(tokens).parse_module()
}

struct Parser<'a> {
    tokens: &'a [Token],
    index: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, index: 0 }
    }

    fn current(&self) -> &'a Token {
        &self.tokens[self.index]
    }

    fn at(&self, predicate: impl Fn(&TokenKind) -> bool) -> bool {
        predicate(&self.current().kind)
    }

    fn peek(&self, offset: usize) -> &TokenKind {
        let idx = (self.index + offset).min(self.tokens.len().saturating_sub(1));
        &self.tokens[idx].kind
    }

    fn advance(&mut self) -> &'a Token {
        let token = self.current();
        if self.index < self.tokens.len().saturating_sub(1) {
            self.index += 1;
        }
        token
    }

    fn token_span(token: &Token) -> Span {
        Span {
            file_id: 0,
            start_byte: token.start,
            end_byte: token.end,
            start_line: token.line,
            start_col: token.column,
            end_line: token.line,
            end_col: token.column + token.end.saturating_sub(token.start),
        }
    }

    fn skip_newlines(&mut self) {
        while self.at(|k| matches!(k, TokenKind::Newline)) {
            self.advance();
        }
    }

    fn expect_token(
        &mut self,
        expected: &'static str,
        predicate: impl Fn(&TokenKind) -> bool,
    ) -> Result<Token, ParseError> {
        let token = self.current().clone();
        if predicate(&token.kind) {
            self.advance();
            Ok(token)
        } else {
            Err(ParseError::Expected {
                expected,
                line: token.line,
                column: token.column,
                span: Self::token_span(&token),
            })
        }
    }

    fn expect_identifier(&mut self) -> Result<Ident, ParseError> {
        let token = self.current().clone();
        if let TokenKind::Identifier(name) = &token.kind {
            self.advance();
            Ok(Ident {
                name: name.clone(),
                span: Self::token_span(&token),
            })
        } else {
            Err(ParseError::Expected {
                expected: "identifier",
                line: token.line,
                column: token.column,
                span: Self::token_span(&token),
            })
        }
    }

    fn parse_module(&mut self) -> Result<Module, ParseError> {
        let start = Self::token_span(self.current());
        let mut functions = Vec::new();
        self.skip_newlines();
        while !self.at(|k| matches!(k, TokenKind::Eof)) {
            functions.push(self.parse_function()?);
            self.skip_newlines();
        }
        let end = Self::token_span(self.current());
        Ok(Module {
            file_id: 0,
            functions,
            span: start.join(end),
        })
    }

    fn parse_function(&mut self) -> Result<Function, ParseError> {
        let start = Self::token_span(&self.expect_token("fn", |k| matches!(k, TokenKind::Fn))?);
        let name = self.expect_identifier()?;
        self.expect_token("(", |k| matches!(k, TokenKind::LParen))?;
        let mut params = Vec::new();
        while !self.at(|k| matches!(k, TokenKind::RParen)) {
            let param_name = self.expect_identifier()?;
            self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
            let type_ident = self.expect_identifier()?;
            let mut type_name = type_ident.name.clone();
            let mut type_span = type_ident.span;
            while self.at(|k| matches!(k, TokenKind::LBracket))
                && matches!(self.peek(1), TokenKind::RBracket)
            {
                let lb = Self::token_span(
                    &self.expect_token("[", |k| matches!(k, TokenKind::LBracket))?,
                );
                let rb = Self::token_span(
                    &self.expect_token("]", |k| matches!(k, TokenKind::RBracket))?,
                );
                type_name.push_str("[]");
                type_span = type_span.join(lb).join(rb);
            }
            params.push(Param {
                span: param_name.span.join(type_span),
                name: param_name,
                type_name,
                type_span,
            });
            if self.at(|k| matches!(k, TokenKind::Comma)) {
                self.advance();
            }
        }
        self.expect_token(")", |k| matches!(k, TokenKind::RParen))?;
        self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
        self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
        self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
        let body = self.parse_body()?;
        let end =
            Self::token_span(&self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?);
        Ok(Function {
            name,
            params,
            body,
            span: start.join(end),
        })
    }

    fn parse_body(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut stmts = Vec::new();
        loop {
            self.skip_newlines();
            if self.at(|k| matches!(k, TokenKind::Dedent | TokenKind::Eof)) {
                break;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        if self.at(|k| matches!(k, TokenKind::Let)) {
            let start = Self::token_span(self.current());
            self.advance();
            let name = self.expect_identifier()?;
            self.expect_token("=", |k| matches!(k, TokenKind::Equals))?;
            let value = self.parse_expr()?;
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Let {
                    mutable: false,
                    name,
                    value,
                },
            });
        }

        if self.at(|k| matches!(k, TokenKind::Var)) {
            let start = Self::token_span(self.current());
            self.advance();
            let name = self.expect_identifier()?;
            self.expect_token("=", |k| matches!(k, TokenKind::Equals))?;
            let value = self.parse_expr()?;
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Let {
                    mutable: true,
                    name,
                    value,
                },
            });
        }

        if self.at(|k| matches!(k, TokenKind::Return)) {
            let start = Self::token_span(self.current());
            self.advance();
            if self.at(|k| matches!(k, TokenKind::Newline)) {
                let end = Self::token_span(
                    &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
                );
                return Ok(Stmt {
                    span: start.join(end),
                    kind: StmtKind::Return(None),
                });
            }
            let expr = self.parse_expr()?;
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Return(Some(expr)),
            });
        }

        if self.at(|k| matches!(k, TokenKind::If)) {
            return self.parse_if();
        }
        if self.at(|k| matches!(k, TokenKind::While)) {
            return self.parse_while();
        }
        if self.at(|k| matches!(k, TokenKind::For)) {
            return self.parse_for();
        }
        if self.at(|k| matches!(k, TokenKind::Break)) {
            let start = Self::token_span(self.current());
            self.advance();
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Break,
            });
        }
        if self.at(|k| matches!(k, TokenKind::Continue)) {
            let start = Self::token_span(self.current());
            self.advance();
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Continue,
            });
        }

        if matches!(self.current().kind, TokenKind::Identifier(_))
            && matches!(self.peek(1), TokenKind::Equals)
        {
            let name = self.expect_identifier()?;
            let start = name.span;
            self.expect_token("=", |k| matches!(k, TokenKind::Equals))?;
            let value = self.parse_expr()?;
            let end = Self::token_span(
                &self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?,
            );
            return Ok(Stmt {
                span: start.join(end),
                kind: StmtKind::Assign { name, value },
            });
        }

        let expr = self.parse_expr()?;
        let end =
            Self::token_span(&self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?);
        let kind = match &expr.kind {
            ExprKind::Call { callee, args } if callee.name == "print" && args.len() == 1 => {
                StmtKind::Print(args[0].clone())
            }
            _ => StmtKind::Expr(expr.clone()),
        };
        Ok(Stmt {
            span: expr.span.join(end),
            kind,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        let start = Self::token_span(self.current());
        self.advance();
        let condition = self.parse_expr()?;
        self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
        self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
        self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
        let then_body = self.parse_body()?;
        let mut end =
            Self::token_span(&self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?);

        let mut elif_branches = Vec::new();
        let mut else_body = None;
        loop {
            self.skip_newlines();
            if self.at(|k| matches!(k, TokenKind::Elif)) {
                self.advance();
                let cond = self.parse_expr()?;
                self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
                self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
                self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
                let body = self.parse_body()?;
                end = Self::token_span(
                    &self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?,
                );
                elif_branches.push((cond, body));
            } else if self.at(|k| matches!(k, TokenKind::Else)) {
                self.advance();
                self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
                self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
                self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
                let body = self.parse_body()?;
                end = Self::token_span(
                    &self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?,
                );
                else_body = Some(body);
                break;
            } else {
                break;
            }
        }

        Ok(Stmt {
            span: start.join(end),
            kind: StmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            },
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        let start = Self::token_span(self.current());
        self.advance();
        let condition = self.parse_expr()?;
        self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
        self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
        self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
        let body = self.parse_body()?;
        let end =
            Self::token_span(&self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?);
        Ok(Stmt {
            span: start.join(end),
            kind: StmtKind::While { condition, body },
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        let start = Self::token_span(self.current());
        self.advance();
        let var = self.expect_identifier()?;
        self.expect_token("in", |k| matches!(k, TokenKind::In))?;
        let iter = self.parse_expr()?;
        self.expect_token(":", |k| matches!(k, TokenKind::Colon))?;
        self.expect_token("newline", |k| matches!(k, TokenKind::Newline))?;
        self.expect_token("indent", |k| matches!(k, TokenKind::Indent))?;
        let body = self.parse_body()?;
        let end =
            Self::token_span(&self.expect_token("dedent", |k| matches!(k, TokenKind::Dedent))?);
        Ok(Stmt {
            span: start.join(end),
            kind: StmtKind::For { var, iter, body },
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and()?;
        while self.at(|k| matches!(k, TokenKind::Or)) {
            self.advance();
            let right = self.parse_and()?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::BinOp {
                    op: BinOp::Or,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_not()?;
        while self.at(|k| matches!(k, TokenKind::And)) {
            self.advance();
            let right = self.parse_not()?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::BinOp {
                    op: BinOp::And,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, ParseError> {
        if self.at(|k| matches!(k, TokenKind::Not)) {
            let start = Self::token_span(self.current());
            self.advance();
            let expr = self.parse_not()?;
            return Ok(Expr {
                span: start.join(expr.span),
                kind: ExprKind::UnaryOp {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                },
            });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_addition()?;
        let op = match &self.current().kind {
            TokenKind::EqEq => Some(BinOp::Eq),
            TokenKind::BangEq => Some(BinOp::NotEq),
            TokenKind::Lt => Some(BinOp::Lt),
            TokenKind::Gt => Some(BinOp::Gt),
            TokenKind::LtEq => Some(BinOp::LtEq),
            TokenKind::GtEq => Some(BinOp::GtEq),
            _ => None,
        };
        if let Some(op) = op {
            self.advance();
            let right = self.parse_addition()?;
            let span = left.span.join(right.span);
            left = Expr {
                span,
                kind: ExprKind::BinOp {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match &self.current().kind {
                TokenKind::Plus => Some(BinOp::Add),
                TokenKind::Minus => Some(BinOp::Sub),
                _ => None,
            };
            let Some(op) = op else { break };
            self.advance();
            let right = self.parse_multiplication()?;
            let span = left.span.join(right.span);
            left = Expr {
                span,
                kind: ExprKind::BinOp {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match &self.current().kind {
                TokenKind::Star => Some(BinOp::Mul),
                TokenKind::Slash => Some(BinOp::Div),
                TokenKind::Percent => Some(BinOp::Mod),
                _ => None,
            };
            let Some(op) = op else { break };
            self.advance();
            let right = self.parse_unary()?;
            let span = left.span.join(right.span);
            left = Expr {
                span,
                kind: ExprKind::BinOp {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.at(|k| matches!(k, TokenKind::Minus)) {
            let start = Self::token_span(self.current());
            self.advance();
            let expr = self.parse_unary()?;
            return Ok(Expr {
                span: start.join(expr.span),
                kind: ExprKind::UnaryOp {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                },
            });
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_atom()?;
        loop {
            if self.at(|k| matches!(k, TokenKind::LParen)) {
                let ExprKind::Ident(callee) = expr.kind.clone() else {
                    let t = self.current();
                    return Err(ParseError::UnexpectedToken {
                        line: t.line,
                        column: t.column,
                        span: Self::token_span(t),
                    });
                };
                self.advance();
                let mut args = Vec::new();
                if !self.at(|k| matches!(k, TokenKind::RParen)) {
                    loop {
                        args.push(self.parse_expr()?);
                        if self.at(|k| matches!(k, TokenKind::Comma)) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                let end =
                    Self::token_span(&self.expect_token(")", |k| matches!(k, TokenKind::RParen))?);
                expr = Expr {
                    span: callee.span.join(end),
                    kind: ExprKind::Call { callee, args },
                };
                continue;
            }

            if self.at(|k| matches!(k, TokenKind::LBracket)) {
                self.advance();
                let index = self.parse_expr()?;
                let end = Self::token_span(
                    &self.expect_token("]", |k| matches!(k, TokenKind::RBracket))?,
                );
                let span = expr.span.join(end);
                expr = Expr {
                    span,
                    kind: ExprKind::Index {
                        target: Box::new(expr),
                        index: Box::new(index),
                    },
                };
                continue;
            }

            break;
        }
        Ok(expr)
    }

    fn parse_atom(&mut self) -> Result<Expr, ParseError> {
        let token = self.current().clone();
        match &token.kind {
            TokenKind::String(value) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::String(value.clone()),
                    span: Self::token_span(&token),
                })
            }
            TokenKind::Integer(value) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Integer(*value),
                    span: Self::token_span(&token),
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span: Self::token_span(&token),
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span: Self::token_span(&token),
                })
            }
            TokenKind::LBracket => {
                let start = Self::token_span(&token);
                self.advance();
                let mut items = Vec::new();
                if !self.at(|k| matches!(k, TokenKind::RBracket)) {
                    loop {
                        items.push(self.parse_expr()?);
                        if self.at(|k| matches!(k, TokenKind::Comma)) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                let end = Self::token_span(
                    &self.expect_token("]", |k| matches!(k, TokenKind::RBracket))?,
                );
                Ok(Expr {
                    kind: ExprKind::Array(items),
                    span: start.join(end),
                })
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect_token(")", |k| matches!(k, TokenKind::RParen))?;
                Ok(expr)
            }
            TokenKind::Identifier(_) => {
                let ident = self.expect_identifier()?;
                Ok(Expr {
                    span: ident.span,
                    kind: ExprKind::Ident(ident),
                })
            }
            _ => Err(ParseError::UnexpectedToken {
                line: token.line,
                column: token.column,
                span: Self::token_span(&token),
            }),
        }
    }
}
