use lion_ast::Span;
use lion_diagnostics::{Diagnostic, DiagnosticBundle, DiagnosticLabel, DiagnosticPhase, Severity};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("expected {expected} at line {line}, column {column}")]
    Expected {
        expected: &'static str,
        line: usize,
        column: usize,
        span: Span,
    },
    #[error("unexpected token at line {line}, column {column}")]
    UnexpectedToken {
        line: usize,
        column: usize,
        span: Span,
    },
}

impl ParseError {
    pub fn to_diagnostic(&self) -> DiagnosticBundle {
        let mut bundle = DiagnosticBundle::default();
        let diagnostic = match self {
            ParseError::Expected {
                expected,
                line: _,
                column: _,
                span,
            } => Diagnostic {
                severity: Severity::Error,
                phase: DiagnosticPhase::Parse,
                code: "E1101",
                message: format!("expected {expected}"),
                primary_span: *span,
                labels: vec![DiagnosticLabel {
                    span: *span,
                    message: format!("parser expected {expected} here"),
                }],
                notes: Vec::new(),
                help: match *expected {
                    ":" => Some("expected `:` here".to_string()),
                    "newline" => {
                        Some("end the statement before starting the next line".to_string())
                    }
                    _ => None,
                },
            },
            ParseError::UnexpectedToken {
                line: _,
                column: _,
                span,
            } => Diagnostic {
                severity: Severity::Error,
                phase: DiagnosticPhase::Parse,
                code: "E1102",
                message: "unexpected token".to_string(),
                primary_span: *span,
                labels: vec![DiagnosticLabel {
                    span: *span,
                    message: "the parser could not continue from this token".to_string(),
                }],
                notes: Vec::new(),
                help: None,
            },
        };
        bundle.push(diagnostic);
        bundle
    }
}
