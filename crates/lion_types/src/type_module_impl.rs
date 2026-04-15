use std::collections::HashMap;

use lion_ast::Span;
use lion_hir::{
    BindingId, Builtin, ExprId, FnId, HirExpr, HirExprKind, HirFunction, HirModule, HirStmt,
    HirStmtKind,
};

use crate::diagnostic::{Diagnostic, DiagnosticBundle, DiagnosticPhase, Severity};
use crate::model::{Type, type_from_name};
use crate::typed::{
    TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedParam, TypedStmt, TypedStmtKind,
};

pub fn type_module(module: &HirModule) -> Result<TypedModule, DiagnosticBundle> {
    let mut builder = ModuleTyper::new(module);
    let typed = builder.type_module();
    if builder.diagnostics.has_errors() {
        Err(builder.diagnostics)
    } else {
        Ok(typed)
    }
}

struct ModuleTyper<'a> {
    module: &'a HirModule,
    diagnostics: DiagnosticBundle,
}

impl<'a> ModuleTyper<'a> {
    fn new(module: &'a HirModule) -> Self {
        Self {
            module,
            diagnostics: DiagnosticBundle::default(),
        }
    }

    fn type_module(&mut self) -> TypedModule {
        let components = compute_sccs(self.module);
        let fn_param_types = self.build_fn_param_types();
        let mut return_types = HashMap::new();
        for component in components {
            self.solve_component(&component, &fn_param_types, &mut return_types);
        }

        let functions = self
            .module
            .functions
            .iter()
            .map(|function| self.type_function(function, &return_types))
            .collect();

        TypedModule {
            file_id: self.module.file_id,
            functions,
        }
    }

    fn build_fn_param_types(&mut self) -> HashMap<FnId, Vec<Type>> {
        let mut fn_param_types = HashMap::new();
        for function in &self.module.functions {
            let params = function
                .params
                .iter()
                .map(|param| match type_from_name(&param.type_name) {
                    Ok(ty) => ty,
                    Err(message) => {
                        self.error("E0001", message, param.span);
                        Type::Error
                    }
                })
                .collect::<Vec<_>>();
            fn_param_types.insert(function.id, params);
        }
        fn_param_types
    }

    fn solve_component(
        &mut self,
        component: &[FnId],
        fn_param_types: &HashMap<FnId, Vec<Type>>,
        known_returns: &mut HashMap<FnId, Type>,
    ) {
        let mut solver = Solver::default();
        let mut fn_return_vars = HashMap::new();

        for fn_id in component {
            let ret_var = solver.fresh_var();
            fn_return_vars.insert(*fn_id, ret_var);
        }

        for fn_id in component {
            let function = &self.module.functions[fn_id.0];
            let mut local_types = HashMap::new();
            let mut mutability = HashMap::new();
            let Some(param_types) = fn_param_types.get(fn_id) else {
                self.error(
                    "E0002",
                    "missing function parameter types".to_string(),
                    function.span,
                );
                continue;
            };
            for (param, ty) in function.params.iter().zip(param_types.iter()) {
                local_types.insert(param.binding, ty.clone());
                mutability.insert(param.binding, false);
            }
            let may_fallthrough = self.constrain_block(
                function,
                &function.body,
                &mut solver,
                &mut local_types,
                &mut mutability,
                &fn_param_types,
                known_returns,
                &fn_return_vars,
            );
            if may_fallthrough {
                solver.unify(fn_return_vars[fn_id], Ty::Concrete(Type::Unit));
            }
        }

        for fn_id in component {
            let ty = solver.resolve(fn_return_vars[fn_id]);
            known_returns.insert(*fn_id, ty);
        }
    }

    fn constrain_block(
        &mut self,
        function: &HirFunction,
        body: &[HirStmt],
        solver: &mut Solver,
        local_types: &mut HashMap<BindingId, Type>,
        mutability: &mut HashMap<BindingId, bool>,
        fn_param_types: &HashMap<FnId, Vec<Type>>,
        known_returns: &HashMap<FnId, Type>,
        fn_return_vars: &HashMap<FnId, TypeVar>,
    ) -> bool {
        let mut may_continue = true;
        for stmt in body {
            if !may_continue {
                break;
            }
            may_continue = self.constrain_stmt(
                function,
                stmt,
                solver,
                local_types,
                mutability,
                fn_param_types,
                known_returns,
                fn_return_vars,
            );
        }
        may_continue
    }

    fn constrain_stmt(
        &mut self,
        function: &HirFunction,
        stmt: &HirStmt,
        solver: &mut Solver,
        local_types: &mut HashMap<BindingId, Type>,
        mutability: &mut HashMap<BindingId, bool>,
        fn_param_types: &HashMap<FnId, Vec<Type>>,
        known_returns: &HashMap<FnId, Type>,
        fn_return_vars: &HashMap<FnId, TypeVar>,
    ) -> bool {
        match &stmt.kind {
            HirStmtKind::Let {
                binding,
                mutable,
                value,
                ..
            } => {
                let ty = self.infer_expr(
                    value,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                local_types.insert(*binding, ty);
                mutability.insert(*binding, *mutable);
                true
            }
            HirStmtKind::Assign { binding, value } => {
                if !mutability.get(binding).copied().unwrap_or(false) {
                    self.error(
                        "E0010",
                        "assignment to immutable binding".to_string(),
                        stmt.span,
                    );
                }
                let value_ty = self.infer_expr(
                    value,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                let old = local_types.get(binding).cloned().unwrap_or(Type::Error);
                if old != Type::Error && value_ty != Type::Error && old != value_ty {
                    self.error(
                        "E0011",
                        format!(
                            "type mismatch in assignment: expected {:?}, got {:?}",
                            old, value_ty
                        ),
                        stmt.span,
                    );
                }
                true
            }
            HirStmtKind::Print(expr) | HirStmtKind::Expr(expr) => {
                self.infer_expr(
                    expr,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                true
            }
            HirStmtKind::Return(expr) => {
                let actual = if let Some(expr) = expr {
                    self.infer_expr(
                        expr,
                        solver,
                        local_types,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    )
                } else {
                    Type::Unit
                };
                solver.unify(fn_return_vars[&function.id], Ty::Concrete(actual));
                false
            }
            HirStmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => {
                let cond_ty = self.infer_expr(
                    condition,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                if cond_ty != Type::Bool && cond_ty != Type::Error {
                    self.error(
                        "E0012",
                        "if condition must be bool".to_string(),
                        condition.span,
                    );
                }

                let mut then_locals = local_types.clone();
                let mut then_mut = mutability.clone();
                let then_fallthrough = self.constrain_block(
                    function,
                    then_body,
                    solver,
                    &mut then_locals,
                    &mut then_mut,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );

                let mut all_return = !then_fallthrough;
                for (cond, body) in elif_branches {
                    let cond_ty = self.infer_expr(
                        cond,
                        solver,
                        local_types,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    );
                    if cond_ty != Type::Bool && cond_ty != Type::Error {
                        self.error(
                            "E0013",
                            "elif condition must be bool".to_string(),
                            cond.span,
                        );
                    }
                    let mut branch_locals = local_types.clone();
                    let mut branch_mut = mutability.clone();
                    let fallthrough = self.constrain_block(
                        function,
                        body,
                        solver,
                        &mut branch_locals,
                        &mut branch_mut,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    );
                    all_return &= !fallthrough;
                }

                if let Some(body) = else_body {
                    let mut else_locals = local_types.clone();
                    let mut else_mut = mutability.clone();
                    let else_fallthrough = self.constrain_block(
                        function,
                        body,
                        solver,
                        &mut else_locals,
                        &mut else_mut,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    );
                    all_return &= !else_fallthrough;
                    !all_return
                } else {
                    true
                }
            }
            HirStmtKind::While { condition, body } => {
                let cond_ty = self.infer_expr(
                    condition,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                if cond_ty != Type::Bool && cond_ty != Type::Error {
                    self.error(
                        "E0014",
                        "while condition must be bool".to_string(),
                        condition.span,
                    );
                }
                let mut loop_locals = local_types.clone();
                let mut loop_mut = mutability.clone();
                self.constrain_block(
                    function,
                    body,
                    solver,
                    &mut loop_locals,
                    &mut loop_mut,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                true
            }
            HirStmtKind::For {
                binding,
                iter,
                body,
                ..
            } => {
                let iter_ty = self.infer_expr(
                    iter,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                let item_ty = match iter_ty {
                    Type::Array(item) => *item,
                    Type::Error => Type::Error,
                    other => {
                        self.error(
                            "E0015",
                            format!("for iterator must be an array, got {:?}", other),
                            iter.span,
                        );
                        Type::Error
                    }
                };
                let mut loop_locals = local_types.clone();
                let mut loop_mut = mutability.clone();
                loop_locals.insert(*binding, item_ty);
                loop_mut.insert(*binding, false);
                self.constrain_block(
                    function,
                    body,
                    solver,
                    &mut loop_locals,
                    &mut loop_mut,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                true
            }
            HirStmtKind::Break | HirStmtKind::Continue => false,
        }
    }

    fn infer_expr(
        &mut self,
        expr: &HirExpr,
        solver: &mut Solver,
        local_types: &HashMap<BindingId, Type>,
        fn_param_types: &HashMap<FnId, Vec<Type>>,
        known_returns: &HashMap<FnId, Type>,
        fn_return_vars: &HashMap<FnId, TypeVar>,
    ) -> Type {
        match &expr.kind {
            HirExprKind::String(_) => Type::String,
            HirExprKind::Integer(_) => Type::Integer,
            HirExprKind::Bool(_) => Type::Bool,
            HirExprKind::Array(items) => {
                let mut item_ty = None;
                for item in items {
                    let ty = self.infer_expr(
                        item,
                        solver,
                        local_types,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    );
                    match &item_ty {
                        Some(existing)
                            if *existing != ty && ty != Type::Error && *existing != Type::Error =>
                        {
                            self.error(
                                "E0020",
                                "array items must share one type".to_string(),
                                item.span,
                            );
                        }
                        None => item_ty = Some(ty),
                        _ => {}
                    }
                }
                Type::Array(Box::new(item_ty.unwrap_or(Type::Error)))
            }
            HirExprKind::Binding(binding) => {
                local_types.get(binding).cloned().unwrap_or(Type::Error)
            }
            HirExprKind::UserCall { callee, args } => {
                let expected_params = fn_param_types.get(callee);
                for (arg, expected) in args.iter().zip(expected_params.into_iter().flatten()) {
                    let actual = self.infer_expr(
                        arg,
                        solver,
                        local_types,
                        fn_param_types,
                        known_returns,
                        fn_return_vars,
                    );
                    if actual != *expected && actual != Type::Error && *expected != Type::Error {
                        self.error(
                            "E0021",
                            format!(
                                "argument type mismatch: expected {:?}, got {:?}",
                                expected, actual
                            ),
                            arg.span,
                        );
                    }
                }
                if let Some(expected_params) = expected_params {
                    if args.len() != expected_params.len() {
                        self.error(
                            "E0022",
                            format!(
                                "arity mismatch: expected {}, got {}",
                                expected_params.len(),
                                args.len()
                            ),
                            expr.span,
                        );
                    }
                } else {
                    self.error(
                        "E0003",
                        "missing function signature for call".to_string(),
                        expr.span,
                    );
                }
                if let Some(ty) = known_returns.get(callee) {
                    ty.clone()
                } else if let Some(var) = fn_return_vars.get(callee) {
                    solver.resolve(*var)
                } else {
                    Type::Error
                }
            }
            HirExprKind::BuiltinCall { builtin, args } => self.infer_builtin(
                *builtin,
                args,
                solver,
                local_types,
                fn_param_types,
                known_returns,
                fn_return_vars,
                expr.id,
                expr.span,
            ),
            HirExprKind::Index { target, index } => {
                let target_ty = self.infer_expr(
                    target,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                let index_ty = self.infer_expr(
                    index,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                if index_ty != Type::Integer && index_ty != Type::Error {
                    self.error("E0023", "array index must be int".to_string(), index.span);
                }
                match target_ty {
                    Type::Array(item) => *item,
                    Type::Error => Type::Error,
                    other => {
                        self.error("E0024", format!("cannot index {:?}", other), target.span);
                        Type::Error
                    }
                }
            }
            HirExprKind::BinOp { op, left, right } => {
                let left_ty = self.infer_expr(
                    left,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                let right_ty = self.infer_expr(
                    right,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                match op {
                    lion_ast::BinOp::Add
                        if left_ty == Type::Integer && right_ty == Type::Integer =>
                    {
                        Type::Integer
                    }
                    lion_ast::BinOp::Add if left_ty == Type::String && right_ty == Type::String => {
                        Type::String
                    }
                    lion_ast::BinOp::Sub
                    | lion_ast::BinOp::Mul
                    | lion_ast::BinOp::Div
                    | lion_ast::BinOp::Mod
                        if left_ty == Type::Integer && right_ty == Type::Integer =>
                    {
                        Type::Integer
                    }
                    lion_ast::BinOp::Eq | lion_ast::BinOp::NotEq if left_ty == right_ty => {
                        Type::Bool
                    }
                    lion_ast::BinOp::Lt
                    | lion_ast::BinOp::Gt
                    | lion_ast::BinOp::LtEq
                    | lion_ast::BinOp::GtEq
                        if left_ty == Type::Integer && right_ty == Type::Integer =>
                    {
                        Type::Bool
                    }
                    lion_ast::BinOp::And | lion_ast::BinOp::Or
                        if left_ty == Type::Bool && right_ty == Type::Bool =>
                    {
                        Type::Bool
                    }
                    _ => {
                        self.error(
                            "E0025",
                            "invalid operands for operator".to_string(),
                            expr.span,
                        );
                        Type::Error
                    }
                }
            }
            HirExprKind::UnaryOp { op, expr: inner } => {
                let inner_ty = self.infer_expr(
                    inner,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                );
                match op {
                    lion_ast::UnaryOp::Neg if inner_ty == Type::Integer => Type::Integer,
                    lion_ast::UnaryOp::Not if inner_ty == Type::Bool => Type::Bool,
                    _ => {
                        self.error(
                            "E0026",
                            "invalid operand for unary operator".to_string(),
                            expr.span,
                        );
                        Type::Error
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn infer_builtin(
        &mut self,
        builtin: Builtin,
        args: &[HirExpr],
        solver: &mut Solver,
        local_types: &HashMap<BindingId, Type>,
        fn_param_types: &HashMap<FnId, Vec<Type>>,
        known_returns: &HashMap<FnId, Type>,
        fn_return_vars: &HashMap<FnId, TypeVar>,
        _expr_id: ExprId,
        span: Span,
    ) -> Type {
        let arg_types = args
            .iter()
            .map(|arg| {
                self.infer_expr(
                    arg,
                    solver,
                    local_types,
                    fn_param_types,
                    known_returns,
                    fn_return_vars,
                )
            })
            .collect::<Vec<_>>();
        builtin_signature(builtin, &arg_types, span, self)
    }

    fn type_function(
        &mut self,
        function: &HirFunction,
        return_types: &HashMap<FnId, Type>,
    ) -> TypedFunction {
        let mut bindings = HashMap::new();
        let params = function
            .params
            .iter()
            .map(|param| {
                let ty = type_from_name(&param.type_name).unwrap_or(Type::Error);
                bindings.insert(param.binding, ty.clone());
                TypedParam {
                    binding: param.binding,
                    name: param.name.clone(),
                    ty,
                    span: param.span,
                }
            })
            .collect::<Vec<_>>();
        let body = function
            .body
            .iter()
            .map(|stmt| self.type_stmt(stmt, &mut bindings, return_types))
            .collect::<Vec<_>>();
        TypedFunction {
            id: function.id,
            name: function.name.clone(),
            params,
            body,
            return_type: return_types
                .get(&function.id)
                .cloned()
                .unwrap_or(Type::Error),
            span: function.span,
        }
    }

    fn type_stmt(
        &mut self,
        stmt: &HirStmt,
        bindings: &mut HashMap<BindingId, Type>,
        return_types: &HashMap<FnId, Type>,
    ) -> TypedStmt {
        let kind = match &stmt.kind {
            HirStmtKind::Let {
                binding,
                name,
                mutable,
                value,
            } => {
                let value = self.type_expr(value, bindings, return_types);
                bindings.insert(*binding, value.ty.clone());
                TypedStmtKind::Let {
                    binding: *binding,
                    name: name.clone(),
                    mutable: *mutable,
                    ty: value.ty.clone(),
                    value,
                }
            }
            HirStmtKind::Assign { binding, value } => TypedStmtKind::Assign {
                binding: *binding,
                value: self.type_expr(value, bindings, return_types),
            },
            HirStmtKind::Print(expr) => {
                TypedStmtKind::Print(self.type_expr(expr, bindings, return_types))
            }
            HirStmtKind::Return(expr) => TypedStmtKind::Return(
                expr.as_ref()
                    .map(|expr| self.type_expr(expr, bindings, return_types)),
            ),
            HirStmtKind::Expr(expr) => {
                TypedStmtKind::Expr(self.type_expr(expr, bindings, return_types))
            }
            HirStmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => TypedStmtKind::If {
                condition: self.type_expr(condition, bindings, return_types),
                then_body: {
                    let mut local = bindings.clone();
                    then_body
                        .iter()
                        .map(|stmt| self.type_stmt(stmt, &mut local, return_types))
                        .collect()
                },
                elif_branches: elif_branches
                    .iter()
                    .map(|(cond, body)| {
                        let mut local = bindings.clone();
                        (
                            self.type_expr(cond, bindings, return_types),
                            body.iter()
                                .map(|stmt| self.type_stmt(stmt, &mut local, return_types))
                                .collect(),
                        )
                    })
                    .collect(),
                else_body: else_body.as_ref().map(|body| {
                    let mut local = bindings.clone();
                    body.iter()
                        .map(|stmt| self.type_stmt(stmt, &mut local, return_types))
                        .collect()
                }),
            },
            HirStmtKind::While { condition, body } => TypedStmtKind::While {
                condition: self.type_expr(condition, bindings, return_types),
                body: {
                    let mut local = bindings.clone();
                    body.iter()
                        .map(|stmt| self.type_stmt(stmt, &mut local, return_types))
                        .collect()
                },
            },
            HirStmtKind::For {
                binding,
                name,
                iter,
                body,
            } => {
                let iter = self.type_expr(iter, bindings, return_types);
                let item_ty = match &iter.ty {
                    Type::Array(item) => item.as_ref().clone(),
                    _ => Type::Error,
                };
                let mut local = bindings.clone();
                local.insert(*binding, item_ty.clone());
                TypedStmtKind::For {
                    binding: *binding,
                    name: name.clone(),
                    item_ty,
                    iter,
                    body: body
                        .iter()
                        .map(|stmt| self.type_stmt(stmt, &mut local, return_types))
                        .collect(),
                }
            }
            HirStmtKind::Break => TypedStmtKind::Break,
            HirStmtKind::Continue => TypedStmtKind::Continue,
        };
        TypedStmt {
            span: stmt.span,
            kind,
        }
    }

    fn type_expr(
        &mut self,
        expr: &HirExpr,
        bindings: &HashMap<BindingId, Type>,
        return_types: &HashMap<FnId, Type>,
    ) -> TypedExpr {
        let kind = match &expr.kind {
            HirExprKind::String(value) => TypedExprKind::String(value.clone()),
            HirExprKind::Integer(value) => TypedExprKind::Integer(*value),
            HirExprKind::Bool(value) => TypedExprKind::Bool(*value),
            HirExprKind::Array(items) => TypedExprKind::Array(
                items
                    .iter()
                    .map(|item| self.type_expr(item, bindings, return_types))
                    .collect(),
            ),
            HirExprKind::Binding(binding) => TypedExprKind::Binding(*binding),
            HirExprKind::UserCall { callee, args } => TypedExprKind::UserCall {
                callee: *callee,
                args: args
                    .iter()
                    .map(|arg| self.type_expr(arg, bindings, return_types))
                    .collect(),
            },
            HirExprKind::BuiltinCall { builtin, args } => TypedExprKind::BuiltinCall {
                builtin: *builtin,
                args: args
                    .iter()
                    .map(|arg| self.type_expr(arg, bindings, return_types))
                    .collect(),
            },
            HirExprKind::Index { target, index } => TypedExprKind::Index {
                target: Box::new(self.type_expr(target, bindings, return_types)),
                index: Box::new(self.type_expr(index, bindings, return_types)),
            },
            HirExprKind::BinOp { op, left, right } => TypedExprKind::BinOp {
                op: op.clone(),
                left: Box::new(self.type_expr(left, bindings, return_types)),
                right: Box::new(self.type_expr(right, bindings, return_types)),
            },
            HirExprKind::UnaryOp { op, expr } => TypedExprKind::UnaryOp {
                op: op.clone(),
                expr: Box::new(self.type_expr(expr, bindings, return_types)),
            },
        };
        let ty = self.expr_type(expr, bindings, return_types);
        TypedExpr {
            id: expr.id,
            span: expr.span,
            ty,
            kind,
        }
    }

    fn expr_type(
        &mut self,
        expr: &HirExpr,
        bindings: &HashMap<BindingId, Type>,
        return_types: &HashMap<FnId, Type>,
    ) -> Type {
        match &expr.kind {
            HirExprKind::String(_) => Type::String,
            HirExprKind::Integer(_) => Type::Integer,
            HirExprKind::Bool(_) => Type::Bool,
            HirExprKind::Array(items) => items
                .first()
                .map(|first| Type::Array(Box::new(self.expr_type(first, bindings, return_types))))
                .unwrap_or(Type::Error),
            HirExprKind::Binding(binding) => bindings.get(binding).cloned().unwrap_or(Type::Error),
            HirExprKind::UserCall { callee, .. } => {
                return_types.get(callee).cloned().unwrap_or(Type::Error)
            }
            HirExprKind::BuiltinCall { builtin, args } => builtin_signature(
                *builtin,
                &args
                    .iter()
                    .map(|arg| self.expr_type(arg, bindings, return_types))
                    .collect::<Vec<_>>(),
                expr.span,
                self,
            ),
            HirExprKind::Index { target, .. } => {
                match self.expr_type(target, bindings, return_types) {
                    Type::Array(item) => *item,
                    _ => Type::Error,
                }
            }
            HirExprKind::BinOp { op, left, right } => {
                let left = self.expr_type(left, bindings, return_types);
                let right = self.expr_type(right, bindings, return_types);
                match op {
                    lion_ast::BinOp::Add if left == Type::String && right == Type::String => {
                        Type::String
                    }
                    lion_ast::BinOp::Add
                    | lion_ast::BinOp::Sub
                    | lion_ast::BinOp::Mul
                    | lion_ast::BinOp::Div
                    | lion_ast::BinOp::Mod
                        if left == Type::Integer && right == Type::Integer =>
                    {
                        Type::Integer
                    }
                    lion_ast::BinOp::Eq
                    | lion_ast::BinOp::NotEq
                    | lion_ast::BinOp::Lt
                    | lion_ast::BinOp::Gt
                    | lion_ast::BinOp::LtEq
                    | lion_ast::BinOp::GtEq
                    | lion_ast::BinOp::And
                    | lion_ast::BinOp::Or => Type::Bool,
                    _ => Type::Error,
                }
            }
            HirExprKind::UnaryOp { op, expr } => {
                let inner = self.expr_type(expr, bindings, return_types);
                match op {
                    lion_ast::UnaryOp::Neg if inner == Type::Integer => Type::Integer,
                    lion_ast::UnaryOp::Not if inner == Type::Bool => Type::Bool,
                    _ => Type::Error,
                }
            }
        }
    }

    fn error(&mut self, code: &'static str, message: String, span: Span) {
        self.diagnostics.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            phase: DiagnosticPhase::Typecheck,
            code,
            message,
            primary_span: span,
            labels: Vec::new(),
            notes: Vec::new(),
            help: None,
        });
    }
}

#[derive(Debug, Clone)]
enum Ty {
    Concrete(Type),
    Var(TypeVar),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TypeVar(usize);

#[derive(Default)]
struct Solver {
    next_var: usize,
    bindings: HashMap<TypeVar, Ty>,
}

impl Solver {
    fn fresh_var(&mut self) -> TypeVar {
        let var = TypeVar(self.next_var);
        self.next_var += 1;
        var
    }

    fn unify(&mut self, var: TypeVar, ty: Ty) {
        self.bindings.insert(var, ty);
    }

    fn resolve(&self, var: TypeVar) -> Type {
        match self.bindings.get(&var) {
            Some(Ty::Concrete(ty)) => ty.clone(),
            Some(Ty::Var(other)) if *other != var => self.resolve(*other),
            _ => Type::Unit,
        }
    }
}

fn builtin_signature(
    builtin: Builtin,
    args: &[Type],
    span: Span,
    typer: &mut ModuleTyper<'_>,
) -> Type {
    use Builtin::*;

    match builtin {
        Print => {
            expect_arity(args, 1, span, typer);
            Type::Unit
        }
        ReadText | FileExists | DeleteFile | HttpGet | HttpDelete | HttpGetStatus | JsonPretty
        | EnvGet | InputPrompt => {
            expect_types(args, &[Type::String], span, typer);
            match builtin {
                FileExists => Type::Bool,
                HttpGetStatus => Type::Integer,
                DeleteFile => Type::Unit,
                _ => Type::String,
            }
        }
        WriteText | AppendText | HttpPost | HttpPut | HttpPostJson | HttpPutJson | HttpPatch
        | JsonGet | JsonGetInt | JsonGetBool | JsonHasKey | JsonPath | JsonPathInt
        | JsonPathBool | Contains | StartsWith | EndsWith | SplitFirst | SplitLast | IndexOf
        | CountSubstr | EnvSet => {
            let returns = match builtin {
                JsonGetInt => Type::Integer,
                JsonGetBool | JsonHasKey | Contains | StartsWith | EndsWith => Type::Bool,
                IndexOf | CountSubstr => Type::Integer,
                EnvSet => Type::Unit,
                _ => Type::String,
            };
            expect_types(args, &[Type::String, Type::String], span, typer);
            returns
        }
        Replace => {
            expect_types(
                args,
                &[Type::String, Type::String, Type::String],
                span,
                typer,
            );
            Type::String
        }
        ServerHeader | ServerQuery => {
            expect_server_string_compat(args, span, typer);
            Type::String
        }
        JsonStr => {
            expect_types(args, &[Type::String, Type::String], span, typer);
            Type::String
        }
        JsonIntVal => {
            expect_types(args, &[Type::String, Type::Integer], span, typer);
            Type::String
        }
        JsonMerge | Concat => {
            expect_types(args, &[Type::String, Type::String], span, typer);
            Type::String
        }
        JsonArrayLen => {
            expect_types(args, &[Type::String, Type::String], span, typer);
            Type::Integer
        }
        JsonArrayItem => {
            expect_types(
                args,
                &[Type::String, Type::String, Type::Integer],
                span,
                typer,
            );
            Type::String
        }
        JsonKeys => {
            expect_types(args, &[Type::String, Type::Integer], span, typer);
            Type::String
        }
        ServerBind => {
            expect_types(args, &[Type::String, Type::Integer], span, typer);
            Type::Server
        }
        ServerNext | ServerPath | ServerMethod | ServerBody => {
            expect_server_compat(args, span, typer);
            match builtin {
                ServerNext => Type::Bool,
                _ => Type::String,
            }
        }
        ServerReply | ServerReplyJson | ServerReplyHtml => {
            expect_server_int_string_compat(args, span, typer);
            Type::Unit
        }
        ServerReplyWithType => {
            expect_server_int_string_string_compat(args, span, typer);
            Type::Unit
        }
        DbOpen => {
            expect_types(args, &[Type::String], span, typer);
            Type::Db
        }
        DbClose => {
            expect_handle_optional(args, &[Type::Db], &[], span, typer);
            Type::Unit
        }
        DbExec => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String],
                &[Type::String],
                span,
                typer,
            );
            Type::Unit
        }
        DbExecParam => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String, Type::String],
                &[Type::String, Type::String],
                span,
                typer,
            );
            Type::Unit
        }
        DbExecIntParam => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String, Type::Integer],
                &[Type::String, Type::Integer],
                span,
                typer,
            );
            Type::Unit
        }
        DbQueryStr => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String],
                &[Type::String],
                span,
                typer,
            );
            Type::String
        }
        DbQueryInt => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String],
                &[Type::String],
                span,
                typer,
            );
            Type::Integer
        }
        DbQueryParam => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String, Type::String],
                &[Type::String, Type::String],
                span,
                typer,
            );
            Type::String
        }
        DbQueryIntParam => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String, Type::String],
                &[Type::String, Type::String],
                span,
                typer,
            );
            Type::Integer
        }
        DbRows | DbLastInsertId | DbChanges => {
            if matches!(builtin, DbRows) {
                expect_handle_optional(
                    args,
                    &[Type::Db, Type::String],
                    &[Type::String],
                    span,
                    typer,
                );
            } else {
                expect_handle_optional(args, &[Type::Db], &[], span, typer);
            }
            Type::Integer
        }
        DbQueryJson => {
            expect_handle_optional(
                args,
                &[Type::Db, Type::String],
                &[Type::String],
                span,
                typer,
            );
            Type::String
        }
        Len => {
            expect_arity(args, 1, span, typer);
            Type::Integer
        }
        Trim | Upper | Lower => {
            expect_types(args, &[Type::String], span, typer);
            Type::String
        }
        Substr => {
            expect_types(
                args,
                &[Type::String, Type::Integer, Type::Integer],
                span,
                typer,
            );
            Type::String
        }
        Repeat | CharAt => {
            expect_types(args, &[Type::String, Type::Integer], span, typer);
            Type::String
        }
        PadLeft | PadRight => {
            expect_types(
                args,
                &[Type::String, Type::Integer, Type::String],
                span,
                typer,
            );
            Type::String
        }
        ToString => {
            expect_arity(args, 1, span, typer);
            Type::String
        }
        ToInt => {
            expect_arity(args, 1, span, typer);
            Type::Integer
        }
        ToBool => {
            expect_types(args, &[Type::String], span, typer);
            Type::Bool
        }
        Abs => {
            expect_types(args, &[Type::Integer], span, typer);
            Type::Integer
        }
        Max | Min | Pow | RandomInt => {
            expect_types(args, &[Type::Integer, Type::Integer], span, typer);
            Type::Integer
        }
        Clamp => {
            expect_types(
                args,
                &[Type::Integer, Type::Integer, Type::Integer],
                span,
                typer,
            );
            Type::Integer
        }
        Input | ArgsLen | TimeNow => {
            expect_arity(args, 0, span, typer);
            if matches!(builtin, Input) {
                Type::String
            } else {
                Type::Integer
            }
        }
        ArgsGet | TimeFormat => {
            expect_types(args, &[Type::Integer], span, typer);
            Type::String
        }
        TimeSleep | Exit => {
            expect_types(args, &[Type::Integer], span, typer);
            Type::Unit
        }
        Range => {
            if args.len() != 1 && args.len() != 2 {
                typer.error("E0101", "range expects 1 or 2 arguments".to_string(), span);
            }
            for ty in args {
                if ty != &Type::Integer && ty != &Type::Error {
                    typer.error("E0102", "range arguments must be int".to_string(), span);
                }
            }
            Type::Array(Box::new(Type::Integer))
        }
        IntArray => {
            expect_arity(args, 0, span, typer);
            Type::Array(Box::new(Type::Integer))
        }
        StrArray => {
            expect_arity(args, 0, span, typer);
            Type::Array(Box::new(Type::String))
        }
        BoolArray => {
            expect_arity(args, 0, span, typer);
            Type::Array(Box::new(Type::Bool))
        }
        Push => {
            expect_arity(args, 2, span, typer);
            Type::Unit
        }
        Pop => {
            expect_arity(args, 1, span, typer);
            match args.first() {
                Some(Type::Array(item)) => item.as_ref().clone(),
                _ => Type::Error,
            }
        }
        HttpGetJson | HttpGetJsonPath => {
            expect_types(args, &[Type::String, Type::String], span, typer);
            Type::String
        }
    }
}

fn expect_arity(args: &[Type], expected: usize, span: Span, typer: &mut ModuleTyper<'_>) {
    if args.len() != expected {
        typer.error(
            "E0103",
            format!("expected {expected} arguments, got {}", args.len()),
            span,
        );
    }
}

fn expect_types(args: &[Type], expected: &[Type], span: Span, typer: &mut ModuleTyper<'_>) {
    expect_arity(args, expected.len(), span, typer);
    for (actual, expected) in args.iter().zip(expected.iter()) {
        if actual != expected && *actual != Type::Error && *expected != Type::Error {
            typer.error(
                "E0104",
                format!("expected {:?}, got {:?}", expected, actual),
                span,
            );
        }
    }
}

fn expect_handle_optional(
    args: &[Type],
    with_handle: &[Type],
    legacy: &[Type],
    span: Span,
    typer: &mut ModuleTyper<'_>,
) {
    if args.len() == with_handle.len() {
        expect_types(args, with_handle, span, typer);
    } else if args.len() == legacy.len() {
        expect_types(args, legacy, span, typer);
    } else {
        typer.error(
            "E0103",
            format!(
                "expected {} or {} arguments, got {}",
                with_handle.len(),
                legacy.len(),
                args.len()
            ),
            span,
        );
    }
}

fn expect_server_compat(args: &[Type], span: Span, typer: &mut ModuleTyper<'_>) {
    expect_handle_optional(args, &[Type::Server], &[], span, typer);
}

fn expect_server_string_compat(args: &[Type], span: Span, typer: &mut ModuleTyper<'_>) {
    expect_handle_optional(
        args,
        &[Type::Server, Type::String],
        &[Type::String],
        span,
        typer,
    );
}

fn expect_server_int_string_compat(args: &[Type], span: Span, typer: &mut ModuleTyper<'_>) {
    expect_handle_optional(
        args,
        &[Type::Server, Type::Integer, Type::String],
        &[Type::Integer, Type::String],
        span,
        typer,
    );
}

fn expect_server_int_string_string_compat(args: &[Type], span: Span, typer: &mut ModuleTyper<'_>) {
    expect_handle_optional(
        args,
        &[Type::Server, Type::Integer, Type::String, Type::String],
        &[Type::Integer, Type::String, Type::String],
        span,
        typer,
    );
}

fn compute_sccs(module: &HirModule) -> Vec<Vec<FnId>> {
    let mut graph = vec![Vec::new(); module.functions.len()];
    for function in &module.functions {
        collect_calls_in_block(&function.body, &mut graph[function.id.0]);
    }

    let mut index = 0usize;
    let mut stack = Vec::new();
    let mut on_stack = vec![false; graph.len()];
    let mut indices = vec![None; graph.len()];
    let mut lowlinks = vec![0usize; graph.len()];
    let mut components = Vec::new();

    fn strongconnect(
        node: usize,
        index: &mut usize,
        graph: &[Vec<FnId>],
        indices: &mut [Option<usize>],
        lowlinks: &mut [usize],
        stack: &mut Vec<usize>,
        on_stack: &mut [bool],
        components: &mut Vec<Vec<FnId>>,
    ) {
        indices[node] = Some(*index);
        lowlinks[node] = *index;
        *index += 1;
        stack.push(node);
        on_stack[node] = true;

        for next in &graph[node] {
            let next = next.0;
            if indices[next].is_none() {
                strongconnect(
                    next, index, graph, indices, lowlinks, stack, on_stack, components,
                );
                lowlinks[node] = lowlinks[node].min(lowlinks[next]);
            } else if on_stack[next] {
                lowlinks[node] = lowlinks[node].min(indices[next].unwrap_or(lowlinks[node]));
            }
        }

        if lowlinks[node] == indices[node].unwrap_or(lowlinks[node]) {
            let mut component = Vec::new();
            while let Some(top) = stack.pop() {
                on_stack[top] = false;
                component.push(FnId(top));
                if top == node {
                    break;
                }
            }
            components.push(component);
        }
    }

    for node in 0..graph.len() {
        if indices[node].is_none() {
            strongconnect(
                node,
                &mut index,
                &graph,
                &mut indices,
                &mut lowlinks,
                &mut stack,
                &mut on_stack,
                &mut components,
            );
        }
    }

    components.reverse();
    components
}

fn collect_calls_in_block(body: &[HirStmt], out: &mut Vec<FnId>) {
    for stmt in body {
        match &stmt.kind {
            HirStmtKind::Let { value, .. }
            | HirStmtKind::Assign { value, .. }
            | HirStmtKind::Print(value)
            | HirStmtKind::Expr(value) => collect_calls_in_expr(value, out),
            HirStmtKind::Return(Some(value)) => collect_calls_in_expr(value, out),
            HirStmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => {
                collect_calls_in_expr(condition, out);
                collect_calls_in_block(then_body, out);
                for (condition, body) in elif_branches {
                    collect_calls_in_expr(condition, out);
                    collect_calls_in_block(body, out);
                }
                if let Some(body) = else_body {
                    collect_calls_in_block(body, out);
                }
            }
            HirStmtKind::While { condition, body } => {
                collect_calls_in_expr(condition, out);
                collect_calls_in_block(body, out);
            }
            HirStmtKind::For { iter, body, .. } => {
                collect_calls_in_expr(iter, out);
                collect_calls_in_block(body, out);
            }
            HirStmtKind::Return(None) | HirStmtKind::Break | HirStmtKind::Continue => {}
        }
    }
}

fn collect_calls_in_expr(expr: &HirExpr, out: &mut Vec<FnId>) {
    match &expr.kind {
        HirExprKind::UserCall { callee, args } => {
            out.push(*callee);
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        HirExprKind::BuiltinCall { args, .. } | HirExprKind::Array(args) => {
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        HirExprKind::Index { target, index } => {
            collect_calls_in_expr(target, out);
            collect_calls_in_expr(index, out);
        }
        HirExprKind::BinOp { left, right, .. } => {
            collect_calls_in_expr(left, out);
            collect_calls_in_expr(right, out);
        }
        HirExprKind::UnaryOp { expr, .. } => collect_calls_in_expr(expr, out),
        HirExprKind::String(_)
        | HirExprKind::Integer(_)
        | HirExprKind::Bool(_)
        | HirExprKind::Binding(_) => {}
    }
}
