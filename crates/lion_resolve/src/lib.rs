use std::collections::HashMap;

use lion_ast::{Expr, ExprKind, Function, Module, Stmt, StmtKind};
use lion_diagnostics::{Diagnostic, DiagnosticBundle, DiagnosticLabel, DiagnosticPhase, Severity};
use lion_hir::{
    BindingId, Builtin, ExprId, FnId, HirExpr, HirExprKind, HirFunction, HirModule, HirParam,
    HirStmt, HirStmtKind,
};

pub fn lower(module: &Module) -> Result<HirModule, DiagnosticBundle> {
    let mut diagnostics = DiagnosticBundle::default();
    let mut function_ids = HashMap::new();
    for (index, function) in module.functions.iter().enumerate() {
        if function_ids
            .insert(function.name.name.clone(), FnId(index))
            .is_some()
        {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                phase: DiagnosticPhase::Resolve,
                code: "E1201",
                message: format!("duplicate function `{}`", function.name.name),
                primary_span: function.name.span,
                labels: Vec::new(),
                notes: Vec::new(),
                help: None,
            });
        }
    }

    let Some(entry) = function_ids.get("main").copied() else {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            phase: DiagnosticPhase::Resolve,
            code: "E1205",
            message: "Lion programs must define fn main()".to_string(),
            primary_span: module.span,
            labels: Vec::new(),
            notes: Vec::new(),
            help: Some("add `fn main():` as the program entry point".to_string()),
        });
        return Err(diagnostics);
    };

    if diagnostics.has_errors() {
        return Err(diagnostics);
    }

    let mut ctx = ResolverCtx {
        function_ids,
        next_binding: 0,
        next_expr: 0,
    };

    let mut functions = Vec::with_capacity(module.functions.len());
    for function in &module.functions {
        functions.push(ctx.lower_function(function)?);
    }

    Ok(HirModule {
        file_id: module.file_id,
        functions,
        entry,
        span: module.span,
    })
}

struct ResolverCtx {
    function_ids: HashMap<String, FnId>,
    next_binding: usize,
    next_expr: usize,
}

impl ResolverCtx {
    fn fresh_binding(&mut self) -> BindingId {
        let id = BindingId(self.next_binding);
        self.next_binding += 1;
        id
    }

    fn fresh_expr(&mut self) -> ExprId {
        let id = ExprId(self.next_expr);
        self.next_expr += 1;
        id
    }

    fn lower_function(&mut self, function: &Function) -> Result<HirFunction, DiagnosticBundle> {
        let id = self.function_ids[&function.name.name];
        let mut scopes = ScopeStack::default();
        let mut params = Vec::with_capacity(function.params.len());
        for param in &function.params {
            let binding = self.fresh_binding();
            scopes.insert(param.name.name.clone(), binding, param.name.span)?;
            params.push(HirParam {
                binding,
                name: param.name.name.clone(),
                type_name: param.type_name.clone(),
                span: param.span,
            });
        }

        let body = self.lower_block(&function.body, &mut scopes)?;
        Ok(HirFunction {
            id,
            name: function.name.name.clone(),
            params,
            body,
            span: function.span,
        })
    }

    fn lower_block(
        &mut self,
        body: &[Stmt],
        scopes: &mut ScopeStack,
    ) -> Result<Vec<HirStmt>, DiagnosticBundle> {
        let mut out = Vec::with_capacity(body.len());
        for stmt in body {
            out.push(self.lower_stmt(stmt, scopes)?);
        }
        Ok(out)
    }

    fn lower_stmt(
        &mut self,
        stmt: &Stmt,
        scopes: &mut ScopeStack,
    ) -> Result<HirStmt, DiagnosticBundle> {
        let kind = match &stmt.kind {
            StmtKind::Let {
                mutable,
                name,
                value,
            } => {
                let value = self.lower_expr(value, scopes)?;
                let binding = self.fresh_binding();
                scopes.insert(name.name.clone(), binding, name.span)?;
                HirStmtKind::Let {
                    binding,
                    name: name.name.clone(),
                    mutable: *mutable,
                    value,
                }
            }
            StmtKind::Assign { name, value } => {
                let binding = scopes
                    .get(&name.name)
                    .ok_or_else(|| unknown_identifier_diag(&name.name, name.span, scopes))?;
                let value = self.lower_expr(value, scopes)?;
                HirStmtKind::Assign { binding, value }
            }
            StmtKind::Print(expr) => HirStmtKind::Print(self.lower_expr(expr, scopes)?),
            StmtKind::Return(expr) => HirStmtKind::Return(
                expr.as_ref()
                    .map(|expr| self.lower_expr(expr, scopes))
                    .transpose()?,
            ),
            StmtKind::Expr(expr) => HirStmtKind::Expr(self.lower_expr(expr, scopes)?),
            StmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => {
                let condition = self.lower_expr(condition, scopes)?;
                scopes.push();
                let then_body = self.lower_block(then_body, scopes)?;
                scopes.pop();

                let mut lowered_elifs = Vec::with_capacity(elif_branches.len());
                for (cond, body) in elif_branches {
                    let cond = self.lower_expr(cond, scopes)?;
                    scopes.push();
                    let body = self.lower_block(body, scopes)?;
                    scopes.pop();
                    lowered_elifs.push((cond, body));
                }

                let else_body = if let Some(body) = else_body {
                    scopes.push();
                    let lowered = self.lower_block(body, scopes)?;
                    scopes.pop();
                    Some(lowered)
                } else {
                    None
                };

                HirStmtKind::If {
                    condition,
                    then_body,
                    elif_branches: lowered_elifs,
                    else_body,
                }
            }
            StmtKind::While { condition, body } => {
                let condition = self.lower_expr(condition, scopes)?;
                scopes.push();
                let body = self.lower_block(body, scopes)?;
                scopes.pop();
                HirStmtKind::While { condition, body }
            }
            StmtKind::For { var, iter, body } => {
                let iter = self.lower_expr(iter, scopes)?;
                scopes.push();
                let binding = self.fresh_binding();
                scopes.insert(var.name.clone(), binding, var.span)?;
                let body = self.lower_block(body, scopes)?;
                scopes.pop();
                HirStmtKind::For {
                    binding,
                    name: var.name.clone(),
                    iter,
                    body,
                }
            }
            StmtKind::Break => HirStmtKind::Break,
            StmtKind::Continue => HirStmtKind::Continue,
        };
        Ok(HirStmt {
            span: stmt.span,
            kind,
        })
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        scopes: &ScopeStack,
    ) -> Result<HirExpr, DiagnosticBundle> {
        let kind = match &expr.kind {
            ExprKind::String(value) => HirExprKind::String(value.clone()),
            ExprKind::Integer(value) => HirExprKind::Integer(*value),
            ExprKind::Bool(value) => HirExprKind::Bool(*value),
            ExprKind::Array(items) => HirExprKind::Array(
                items
                    .iter()
                    .map(|item| self.lower_expr(item, scopes))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            ExprKind::Ident(ident) => {
                let binding = scopes
                    .get(&ident.name)
                    .ok_or_else(|| unknown_identifier_diag(&ident.name, ident.span, scopes))?;
                HirExprKind::Binding(binding)
            }
            ExprKind::Call { callee, args } => {
                let args = args
                    .iter()
                    .map(|arg| self.lower_expr(arg, scopes))
                    .collect::<Result<Vec<_>, _>>()?;
                if let Some(builtin) = Builtin::parse(&callee.name) {
                    HirExprKind::BuiltinCall { builtin, args }
                } else if let Some(callee) = self.function_ids.get(&callee.name).copied() {
                    HirExprKind::UserCall { callee, args }
                } else {
                    return Err(unknown_function_diag(
                        &callee.name,
                        callee.span,
                        self.function_ids.keys(),
                    ));
                }
            }
            ExprKind::Index { target, index } => HirExprKind::Index {
                target: Box::new(self.lower_expr(target, scopes)?),
                index: Box::new(self.lower_expr(index, scopes)?),
            },
            ExprKind::BinOp { op, left, right } => HirExprKind::BinOp {
                op: op.clone(),
                left: Box::new(self.lower_expr(left, scopes)?),
                right: Box::new(self.lower_expr(right, scopes)?),
            },
            ExprKind::UnaryOp { op, expr } => HirExprKind::UnaryOp {
                op: op.clone(),
                expr: Box::new(self.lower_expr(expr, scopes)?),
            },
        };
        Ok(HirExpr {
            id: self.fresh_expr(),
            span: expr.span,
            kind,
        })
    }
}

fn unknown_identifier_diag(
    name: &str,
    span: lion_ast::Span,
    scopes: &ScopeStack,
) -> DiagnosticBundle {
    let mut diagnostics = DiagnosticBundle::default();
    diagnostics.push(Diagnostic {
        severity: Severity::Error,
        phase: DiagnosticPhase::Resolve,
        code: "E1203",
        message: format!("unknown identifier `{name}`"),
        primary_span: span,
        labels: vec![DiagnosticLabel {
            span,
            message: "this identifier is not in scope".to_string(),
        }],
        notes: Vec::new(),
        help: closest_name(name, scopes.visible_names())
            .map(|candidate| format!("did you mean `{candidate}`?")),
    });
    diagnostics
}

fn unknown_function_diag<'a>(
    name: &str,
    span: lion_ast::Span,
    names: impl Iterator<Item = &'a String>,
) -> DiagnosticBundle {
    let visible = names.cloned().collect::<Vec<_>>();
    let mut diagnostics = DiagnosticBundle::default();
    diagnostics.push(Diagnostic {
        severity: Severity::Error,
        phase: DiagnosticPhase::Resolve,
        code: "E1204",
        message: format!("unknown function `{name}`"),
        primary_span: span,
        labels: vec![DiagnosticLabel {
            span,
            message: "this function name was not found".to_string(),
        }],
        notes: Vec::new(),
        help: closest_name(name, visible.iter())
            .map(|candidate| format!("did you mean `{candidate}`?")),
    });
    diagnostics
}

fn closest_name<'a>(needle: &str, names: impl Iterator<Item = &'a String>) -> Option<String> {
    names
        .map(|name| (edit_distance(needle, name), name))
        .filter(|(distance, _)| *distance <= 3)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name.clone())
}

fn edit_distance(left: &str, right: &str) -> usize {
    let mut dp = vec![0usize; right.len() + 1];
    for (index, value) in dp.iter_mut().enumerate() {
        *value = index;
    }
    for (i, left_ch) in left.chars().enumerate() {
        let mut prev = dp[0];
        dp[0] = i + 1;
        for (j, right_ch) in right.chars().enumerate() {
            let old = dp[j + 1];
            dp[j + 1] = if left_ch == right_ch {
                prev
            } else {
                1 + prev.min(dp[j]).min(dp[j + 1])
            };
            prev = old;
        }
    }
    dp[right.len()]
}

#[derive(Default)]
struct ScopeStack {
    scopes: Vec<HashMap<String, BindingId>>,
}

impl ScopeStack {
    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn insert(
        &mut self,
        name: String,
        binding: BindingId,
        span: lion_ast::Span,
    ) -> Result<(), DiagnosticBundle> {
        if self.scopes.is_empty() {
            self.push();
        }
        let current = self.scopes.last_mut().expect("scope exists");
        if current.contains_key(&name) {
            let mut diagnostics = DiagnosticBundle::default();
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                phase: DiagnosticPhase::Resolve,
                code: "E1202",
                message: format!("duplicate binding `{name}`"),
                primary_span: span,
                labels: Vec::new(),
                notes: Vec::new(),
                help: Some(
                    "rename one of the bindings or remove the duplicate declaration".to_string(),
                ),
            });
            return Err(diagnostics);
        }
        current.insert(name, binding);
        Ok(())
    }

    fn get(&self, name: &str) -> Option<BindingId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn visible_names(&self) -> impl Iterator<Item = &String> {
        self.scopes.iter().flat_map(|scope| scope.keys())
    }
}
