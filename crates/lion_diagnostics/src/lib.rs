use std::collections::HashSet;
use std::fmt;
use std::io::IsTerminal;

use lion_ast::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticPhase {
    Lex,
    Parse,
    Resolve,
    Typecheck,
    Codegen,
    Interp,
    Build,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticLabel {
    pub span: Span,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub phase: DiagnosticPhase,
    pub code: &'static str,
    pub message: String,
    pub primary_span: Span,
    pub labels: Vec<DiagnosticLabel>,
    pub notes: Vec<String>,
    pub help: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiagnosticBundle {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderedDiagnosticOptions<'a> {
    pub source_path: &'a str,
    pub color: bool,
}

impl<'a> RenderedDiagnosticOptions<'a> {
    pub fn plain(source_path: &'a str) -> Self {
        Self {
            source_path,
            color: false,
        }
    }

    pub fn terminal(source_path: &'a str) -> Self {
        Self {
            source_path,
            color: std::io::stderr().is_terminal(),
        }
    }
}

impl DiagnosticBundle {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    pub fn render(&self, source: &str) -> String {
        self.render_with_options(source, RenderedDiagnosticOptions::plain("src/main.lion"))
    }

    pub fn render_with_options(
        &self,
        source: &str,
        options: RenderedDiagnosticOptions<'_>,
    ) -> String {
        let mut out = String::new();
        let lines = source.lines().collect::<Vec<_>>();
        let mut seen = HashSet::new();

        for diagnostic in &self.diagnostics {
            let key = (
                diagnostic.severity,
                diagnostic.phase,
                diagnostic.code,
                diagnostic.message.as_str(),
                diagnostic.primary_span.start_line,
                diagnostic.primary_span.start_col,
                diagnostic.primary_span.end_line,
                diagnostic.primary_span.end_col,
            );
            if !seen.insert(key) {
                continue;
            }

            let severity = match diagnostic.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            let severity_text = style(severity, diagnostic.severity, options.color);
            let code_text = style(diagnostic.code, diagnostic.severity, options.color);

            out.push_str(&format!(
                "{severity_text}[{code_text}]: {}\n",
                diagnostic.message
            ));
            out.push_str(&format!(
                "  --> {}:{}:{}\n",
                options.source_path,
                diagnostic.primary_span.start_line,
                diagnostic.primary_span.start_col
            ));

            if let Some(line) = lines.get(diagnostic.primary_span.start_line.saturating_sub(1)) {
                let line_no = diagnostic.primary_span.start_line.to_string();
                out.push_str(&format!("   {} |\n", " ".repeat(line_no.len())));
                out.push_str(&format!(" {line_no} | {line}\n"));
                let caret_start = diagnostic.primary_span.start_col.saturating_sub(1);
                let caret_len =
                    if diagnostic.primary_span.start_line == diagnostic.primary_span.end_line {
                        diagnostic
                            .primary_span
                            .end_col
                            .saturating_sub(diagnostic.primary_span.start_col)
                            .max(1)
                    } else {
                        1
                    };
                let caret = format!("{}{}", " ".repeat(caret_start), "^".repeat(caret_len));
                out.push_str(&format!(
                    "   {} | {}\n",
                    " ".repeat(line_no.len()),
                    style(&caret, diagnostic.severity, options.color)
                ));
            }

            for label in &diagnostic.labels {
                out.push_str(&format!(
                    "{}: {} ({}:{})\n",
                    style("note", Severity::Warning, options.color),
                    label.message,
                    label.span.start_line,
                    label.span.start_col
                ));
            }

            for note in &diagnostic.notes {
                out.push_str(&format!(
                    "{}: {note}\n",
                    style("note", Severity::Warning, options.color)
                ));
            }

            if let Some(help) = &diagnostic.help {
                out.push_str(&format!(
                    "{}: {help}\n",
                    style("help", Severity::Warning, options.color)
                ));
            }

            out.push('\n');
        }

        if out.ends_with("\n\n") {
            out.truncate(out.len() - 1);
        }
        out
    }
}

impl fmt::Display for DiagnosticBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for diagnostic in &self.diagnostics {
            writeln!(
                f,
                "{}[{}] at {}:{}: {}",
                match diagnostic.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                },
                diagnostic.code,
                diagnostic.primary_span.start_line,
                diagnostic.primary_span.start_col,
                diagnostic.message
            )?;
        }
        Ok(())
    }
}

fn style(text: &str, severity: Severity, color: bool) -> String {
    if !color {
        return text.to_string();
    }

    let code = match severity {
        Severity::Error => 31,
        Severity::Warning => 36,
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}
