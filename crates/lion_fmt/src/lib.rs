use lion_ast::{BinOp, Expr, ExprKind, Function, Module, Param, Stmt, StmtKind, UnaryOp};
use lion_lexer::lex;
use lion_parser::parse_module;

const INDENT: &str = "    ";

pub fn format_source(source: &str) -> String {
    let normalized = source.replace("\r\n", "\n");
    match lex(&normalized) {
        Ok(tokens) => match parse_module(&tokens) {
            Ok(module) => Formatter::new().format_module(&module),
            Err(_) => normalize_only(&normalized),
        },
        Err(_) => normalize_only(&normalized),
    }
}

fn normalize_only(source: &str) -> String {
    let trimmed = source.trim_end_matches('\n');
    format!("{trimmed}\n")
}

struct Formatter {
    out: String,
}

impl Formatter {
    fn new() -> Self {
        Self { out: String::new() }
    }

    fn format_module(mut self, module: &Module) -> String {
        for (index, function) in module.functions.iter().enumerate() {
            if index > 0 {
                self.out.push('\n');
            }
            self.write_function(function);
        }
        if self.out.is_empty() {
            self.out.push('\n');
        }
        self.out
    }

    fn write_function(&mut self, function: &Function) {
        self.out.push_str("fn ");
        self.out.push_str(&function.name.name);
        self.out.push('(');
        for (index, param) in function.params.iter().enumerate() {
            if index > 0 {
                self.out.push_str(", ");
            }
            self.write_param(param);
        }
        self.out.push_str("):\n");
        self.write_block(&function.body, 1);
    }

    fn write_param(&mut self, param: &Param) {
        self.out.push_str(&param.name.name);
        self.out.push_str(": ");
        self.out.push_str(&param.type_name);
    }

    fn write_block(&mut self, stmts: &[Stmt], indent: usize) {
        for stmt in stmts {
            self.write_stmt(stmt, indent);
        }
    }

    fn write_stmt(&mut self, stmt: &Stmt, indent: usize) {
        self.write_indent(indent);
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                value,
            } => {
                self.out.push_str(if *mutable { "var " } else { "let " });
                self.out.push_str(&name.name);
                self.out.push_str(" = ");
                self.write_expr(value, 0);
                self.out.push('\n');
            }
            StmtKind::Assign { name, value } => {
                self.out.push_str(&name.name);
                self.out.push_str(" = ");
                self.write_expr(value, 0);
                self.out.push('\n');
            }
            StmtKind::Print(expr) => {
                self.out.push_str("print(");
                self.write_expr(expr, 0);
                self.out.push_str(")\n");
            }
            StmtKind::Return(Some(expr)) => {
                self.out.push_str("return ");
                self.write_expr(expr, 0);
                self.out.push('\n');
            }
            StmtKind::Return(None) => self.out.push_str("return\n"),
            StmtKind::Expr(expr) => {
                self.write_expr(expr, 0);
                self.out.push('\n');
            }
            StmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => {
                self.out.push_str("if ");
                self.write_expr(condition, 0);
                self.out.push_str(":\n");
                self.write_block(then_body, indent + 1);

                for (elif_condition, elif_body) in elif_branches {
                    self.write_indent(indent);
                    self.out.push_str("elif ");
                    self.write_expr(elif_condition, 0);
                    self.out.push_str(":\n");
                    self.write_block(elif_body, indent + 1);
                }

                if let Some(else_body) = else_body {
                    self.write_indent(indent);
                    self.out.push_str("else:\n");
                    self.write_block(else_body, indent + 1);
                }
            }
            StmtKind::While { condition, body } => {
                self.out.push_str("while ");
                self.write_expr(condition, 0);
                self.out.push_str(":\n");
                self.write_block(body, indent + 1);
            }
            StmtKind::For { var, iter, body } => {
                self.out.push_str("for ");
                self.out.push_str(&var.name);
                self.out.push_str(" in ");
                self.write_expr(iter, 0);
                self.out.push_str(":\n");
                self.write_block(body, indent + 1);
            }
            StmtKind::Break => self.out.push_str("break\n"),
            StmtKind::Continue => self.out.push_str("continue\n"),
        }
    }

    fn write_expr(&mut self, expr: &Expr, parent_prec: u8) {
        let my_prec = precedence(expr);
        let needs_parens = my_prec < parent_prec;
        if needs_parens {
            self.out.push('(');
        }

        match &expr.kind {
            ExprKind::String(value) => self.write_string_literal(value),
            ExprKind::Integer(value) => self.out.push_str(&value.to_string()),
            ExprKind::Bool(value) => self.out.push_str(if *value { "true" } else { "false" }),
            ExprKind::Array(items) => {
                self.out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        self.out.push_str(", ");
                    }
                    self.write_expr(item, 0);
                }
                self.out.push(']');
            }
            ExprKind::Ident(name) => self.out.push_str(&name.name),
            ExprKind::Call { callee, args } => {
                self.out.push_str(&callee.name);
                self.out.push('(');
                for (index, arg) in args.iter().enumerate() {
                    if index > 0 {
                        self.out.push_str(", ");
                    }
                    self.write_expr(arg, 0);
                }
                self.out.push(')');
            }
            ExprKind::Index { target, index } => {
                self.write_expr(target, my_prec);
                self.out.push('[');
                self.write_expr(index, 0);
                self.out.push(']');
            }
            ExprKind::UnaryOp { op, expr } => {
                match op {
                    UnaryOp::Not => self.out.push_str("not "),
                    UnaryOp::Neg => self.out.push('-'),
                }
                self.write_expr(expr, my_prec);
            }
            ExprKind::BinOp { op, left, right } => {
                self.write_expr(left, my_prec);
                self.out.push(' ');
                self.out.push_str(bin_op_text(op));
                self.out.push(' ');
                self.write_expr(right, my_prec + 1);
            }
        }

        if needs_parens {
            self.out.push(')');
        }
    }

    fn write_string_literal(&mut self, value: &str) {
        self.out.push('"');
        for ch in value.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    fn write_indent(&mut self, indent: usize) {
        for _ in 0..indent {
            self.out.push_str(INDENT);
        }
    }
}

fn precedence(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::BinOp { op, .. } => match op {
            BinOp::Or => 1,
            BinOp::And => 2,
            BinOp::Eq | BinOp::NotEq | BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => 3,
            BinOp::Add | BinOp::Sub => 4,
            BinOp::Mul | BinOp::Div | BinOp::Mod => 5,
        },
        ExprKind::UnaryOp { .. } => 6,
        ExprKind::Call { .. } | ExprKind::Index { .. } => 7,
        ExprKind::String(_)
        | ExprKind::Integer(_)
        | ExprKind::Bool(_)
        | ExprKind::Array(_)
        | ExprKind::Ident(_) => 8,
    }
}

fn bin_op_text(op: &BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq => "==",
        BinOp::NotEq => "!=",
        BinOp::Lt => "<",
        BinOp::Gt => ">",
        BinOp::LtEq => "<=",
        BinOp::GtEq => ">=",
        BinOp::And => "and",
        BinOp::Or => "or",
    }
}

#[cfg(test)]
mod tests {
    use super::format_source;

    #[test]
    fn formatter_normalizes_newline() {
        assert_eq!(
            format_source("fn main():\r\n    print(\"hi\")"),
            "fn main():\n    print(\"hi\")\n"
        );
    }

    #[test]
    fn formatter_canonicalizes_spacing_and_blank_lines() {
        let source = concat!(
            "fn  add(a:int,b:int):\n",
            "    return(a+b)\n",
            "\n",
            "\n",
            "fn main():\n",
            "    let value=add(1,2)\n",
            "    print( value )\n",
        );

        assert_eq!(
            format_source(source),
            concat!(
                "fn add(a: int, b: int):\n",
                "    return a + b\n",
                "\n",
                "fn main():\n",
                "    let value = add(1, 2)\n",
                "    print(value)\n",
            )
        );
    }

    #[test]
    fn formatter_preserves_expression_precedence() {
        let source = concat!(
            "fn main():\n",
            "    let value=((1+2)*(3-4))and not false\n",
            "    print(value)\n",
        );

        assert_eq!(
            format_source(source),
            concat!(
                "fn main():\n",
                "    let value = (1 + 2) * (3 - 4) and not false\n",
                "    print(value)\n",
            )
        );
    }

    #[test]
    fn formatter_formats_nested_control_flow() {
        let source = concat!(
            "fn main():\n",
            "    if true:\n",
            "        print(\"a\")\n",
            "    elif false:\n",
            "        while 1<2:\n",
            "            continue\n",
            "    else:\n",
            "        for i in range(3):\n",
            "            break\n",
        );

        assert_eq!(
            format_source(source),
            concat!(
                "fn main():\n",
                "    if true:\n",
                "        print(\"a\")\n",
                "    elif false:\n",
                "        while 1 < 2:\n",
                "            continue\n",
                "    else:\n",
                "        for i in range(3):\n",
                "            break\n",
            )
        );
    }

    #[test]
    fn formatter_falls_back_for_invalid_source() {
        assert_eq!(format_source("fn main()\r\n"), "fn main()\n");
    }
}
