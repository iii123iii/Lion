use lion_hir::{BinOp, Expr, Function, Module, Stmt, UnaryOp};

use crate::env::{ScopeStack, ScopedSet};
use crate::infer::infer_builtin_call_type;
use crate::{
    Builtin, FunctionSig, Result, Type, TypeError, TypedExpr, TypedExprKind, TypedFunction,
    TypedModule, TypedParam, TypedStmt, infer_function_signatures, type_from_name,
};

pub fn check(module: &Module) -> Result<TypedModule> {
    let sigs = infer_function_signatures(module)?;
    let sig_refs = sigs.iter().map(|(name, sig)| (name.as_str(), sig)).collect::<Vec<_>>();
    let mut functions = Vec::with_capacity(module.functions.len());
    for function in &module.functions {
        functions.push(check_function(function, &sig_refs)?);
    }
    Ok(TypedModule {
        functions,
        locations: module.locations.clone(),
    })
}

fn check_function(function: &Function, sigs: &[(&str, &FunctionSig)]) -> Result<TypedFunction> {
    let typed_params = function
        .params
        .iter()
        .map(|param| {
            Ok(TypedParam {
                name: param.name.clone(),
                ty: type_from_name(&param.type_name)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let env = ScopeStack::from_iter(
        typed_params
            .iter()
            .map(|param| (param.name.clone(), param.ty.clone())),
    );
    let mut_vars = ScopedSet::from_iter(typed_params.iter().map(|param| param.name.clone()));

    let expected_return = sigs
        .iter()
        .find_map(|(name, sig)| (*name == function.name).then_some(sig.return_type.clone()))
        .unwrap_or(Type::Unit);

    let body = check_stmts(
        &function.body,
        &function.name,
        &expected_return,
        &mut env.clone(),
        &mut mut_vars.clone(),
        sigs,
    )?;

    Ok(TypedFunction {
        name: function.name.clone(),
        params: typed_params,
        body,
        return_type: expected_return,
    })
}

fn check_stmts(
    stmts: &[Stmt],
    fn_name: &str,
    expected_return: &Type,
    env: &mut ScopeStack<Type>,
    mut_vars: &mut ScopedSet,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Vec<TypedStmt>> {
    let mut typed = Vec::with_capacity(stmts.len());
    for stmt in stmts {
        typed.push(check_stmt(stmt, fn_name, expected_return, env, mut_vars, sigs)?);
    }
    Ok(typed)
}

fn check_stmt(
    stmt: &Stmt,
    fn_name: &str,
    expected_return: &Type,
    env: &mut ScopeStack<Type>,
    mut_vars: &mut ScopedSet,
    sigs: &[(&str, &FunctionSig)],
) -> Result<TypedStmt> {
    match stmt {
        Stmt::Let {
            mutable,
            name,
            value,
        } => {
            check_mutating_calls_in_expr(value, mut_vars)?;
            let typed_value = check_expr(value, env, sigs)?;
            env.insert(name.clone(), typed_value.ty.clone());
            if *mutable {
                mut_vars.insert(name.clone());
            }
            Ok(TypedStmt::Let {
                mutable: *mutable,
                name: name.clone(),
                ty: typed_value.ty.clone(),
                value: typed_value,
            })
        }
        Stmt::Assign { name, value } => {
            if !mut_vars.contains(name) {
                return Err(TypeError::Message {
                    message: format!(
                        "cannot assign to '{name}': declared with 'let' (immutable). Use 'var' to declare mutable variables."
                    ),
                });
            }
            check_mutating_calls_in_expr(value, mut_vars)?;
            let typed_value = check_expr(value, env, sigs)?;
            let old_ty = env
                .get(name)
                .ok_or_else(|| TypeError::UnknownIdentifier { name: name.clone() })?
                .clone();
            if typed_value.ty != old_ty {
                return Err(TypeError::Message {
                    message: format!(
                        "type mismatch assigning to '{name}': expected {:?}, got {:?}",
                        old_ty, typed_value.ty
                    ),
                });
            }
            if !env.assign(name, typed_value.ty.clone()) {
                return Err(TypeError::UnknownIdentifier { name: name.clone() });
            }
            Ok(TypedStmt::Assign {
                name: name.clone(),
                value: typed_value,
            })
        }
        Stmt::Print(expr) => Ok(TypedStmt::Print(check_expr(expr, env, sigs)?)),
        Stmt::Expr(expr) => Ok(TypedStmt::Expr(check_expr(expr, env, sigs)?)),
        Stmt::Return(Some(expr)) => {
            check_mutating_calls_in_expr(expr, mut_vars)?;
            let typed_expr = check_expr(expr, env, sigs)?;
            if fn_name != "main" && &typed_expr.ty != expected_return {
                return Err(TypeError::Message {
                    message: format!(
                        "function '{fn_name}' returns {:?} but expected {:?}",
                        typed_expr.ty, expected_return
                    ),
                });
            }
            Ok(TypedStmt::Return(Some(typed_expr)))
        }
        Stmt::Return(None) => {
            if expected_return != &Type::Unit && fn_name != "main" {
                return Err(TypeError::Message {
                    message: format!(
                        "function '{fn_name}' returns unit but expected {:?}",
                        expected_return
                    ),
                });
            }
            Ok(TypedStmt::Return(None))
        }
        Stmt::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            check_mutating_calls_in_expr(condition, mut_vars)?;
            let typed_condition = check_expr(condition, env, sigs)?;
            if typed_condition.ty != Type::Bool {
                return Err(TypeError::Message {
                    message: format!("if condition must be bool, got {:?}", typed_condition.ty),
                });
            }

            env.push_scope();
            mut_vars.push_scope();
            let typed_then = check_stmts(then_body, fn_name, expected_return, env, mut_vars, sigs)?;
            env.pop_scope();
            mut_vars.pop_scope();

            let mut typed_elifs = Vec::with_capacity(elif_branches.len());
            for (cond, body) in elif_branches {
                let typed_cond = check_expr(cond, env, sigs)?;
                if typed_cond.ty != Type::Bool {
                    return Err(TypeError::Message {
                        message: format!("elif condition must be bool, got {:?}", typed_cond.ty),
                    });
                }
                env.push_scope();
                mut_vars.push_scope();
                let typed_body =
                    check_stmts(body, fn_name, expected_return, env, mut_vars, sigs)?;
                env.pop_scope();
                mut_vars.pop_scope();
                typed_elifs.push((typed_cond, typed_body));
            }

            let typed_else = if let Some(body) = else_body {
                env.push_scope();
                mut_vars.push_scope();
                let typed_body =
                    check_stmts(body, fn_name, expected_return, env, mut_vars, sigs)?;
                env.pop_scope();
                mut_vars.pop_scope();
                Some(typed_body)
            } else {
                None
            };

            Ok(TypedStmt::If {
                condition: typed_condition,
                then_body: typed_then,
                elif_branches: typed_elifs,
                else_body: typed_else,
            })
        }
        Stmt::While { condition, body } => {
            check_mutating_calls_in_expr(condition, mut_vars)?;
            let typed_condition = check_expr(condition, env, sigs)?;
            if typed_condition.ty != Type::Bool {
                return Err(TypeError::Message {
                    message: format!(
                        "while condition must be bool, got {:?}",
                        typed_condition.ty
                    ),
                });
            }
            env.push_scope();
            mut_vars.push_scope();
            let typed_body = check_stmts(body, fn_name, expected_return, env, mut_vars, sigs)?;
            env.pop_scope();
            mut_vars.pop_scope();
            Ok(TypedStmt::While {
                condition: typed_condition,
                body: typed_body,
            })
        }
        Stmt::For { var, iter, body } => {
            let typed_iter = check_expr(iter, env, sigs)?;
            let item_ty = validate_for_iter(&typed_iter)?;
            env.push_scope();
            mut_vars.push_scope();
            env.insert(var.clone(), item_ty.clone());
            mut_vars.insert(var.clone());
            let typed_body = check_stmts(body, fn_name, expected_return, env, mut_vars, sigs)?;
            env.pop_scope();
            mut_vars.pop_scope();
            Ok(TypedStmt::For {
                var: var.clone(),
                item_ty,
                iter: typed_iter,
                body: typed_body,
            })
        }
        Stmt::Break => Ok(TypedStmt::Break),
        Stmt::Continue => Ok(TypedStmt::Continue),
    }
}

fn check_expr(
    expr: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<TypedExpr> {
    match expr {
        Expr::String(_) => Ok(TypedExpr::from_untyped(expr, Type::String)),
        Expr::Integer(_) => Ok(TypedExpr::from_untyped(expr, Type::Integer)),
        Expr::Bool(_) => Ok(TypedExpr::from_untyped(expr, Type::Bool)),
        Expr::Array(items) => {
            if items.is_empty() {
                return Err(TypeError::Message {
                    message:
                        "empty array literals need an element type; use int_array(), str_array(), or bool_array()"
                            .to_string(),
                });
            }
            let typed_items = items
                .iter()
                .map(|item| check_expr(item, env, sigs))
                .collect::<Result<Vec<_>>>()?;
            let first = typed_items[0].ty.clone();
            if typed_items.iter().any(|item| item.ty != first) {
                return Err(TypeError::Message {
                    message: "array literal elements must all have the same type".to_string(),
                });
            }
            Ok(TypedExpr {
                ty: Type::Array(Box::new(first)),
                kind: TypedExprKind::Array(typed_items),
            })
        }
        Expr::Ident(name) => {
            let ty = env
                .get(name)
                .cloned()
                .ok_or_else(|| TypeError::UnknownIdentifier { name: name.clone() })?;
            Ok(TypedExpr {
                ty,
                kind: TypedExprKind::Ident(name.clone()),
            })
        }
        Expr::Call { callee, args } => {
            let typed_args = args
                .iter()
                .map(|arg| check_expr(arg, env, sigs))
                .collect::<Result<Vec<_>>>()?;
            let arg_types = typed_args
                .iter()
                .map(|arg| arg.ty.clone())
                .collect::<Vec<_>>();
            let ty = if let Some(builtin) = Builtin::parse(callee) {
                infer_builtin_call_type(builtin, &arg_types)?
            } else {
                let sig = sigs
                    .iter()
                    .find_map(|(name, sig)| (*name == callee).then_some(*sig))
                    .ok_or_else(|| TypeError::UnknownFunction {
                        name: callee.clone(),
                    })?;
                if arg_types.len() != sig.params.len() {
                    return Err(TypeError::ArityMismatch {
                        name: callee.clone(),
                        expected: sig.params.len(),
                        actual: arg_types.len(),
                    });
                }
                for (index, (actual, expected)) in
                    arg_types.iter().zip(sig.params.iter()).enumerate()
                {
                    if actual != expected {
                        return Err(TypeError::Message {
                            message: format!(
                                "argument {} of '{}': expected {:?}, got {:?}",
                                index + 1,
                                callee,
                                expected,
                                actual
                            ),
                        });
                    }
                }
                Some(sig.return_type.clone())
            }
            .ok_or(TypeError::CouldNotInferExpressionType)?;

            Ok(TypedExpr {
                ty,
                kind: TypedExprKind::Call {
                    callee: callee.clone(),
                    args: typed_args,
                },
            })
        }
        Expr::Index { target, index } => {
            let typed_target = check_expr(target, env, sigs)?;
            let typed_index = check_expr(index, env, sigs)?;
            if typed_index.ty != Type::Integer {
                return Err(TypeError::Message {
                    message: format!(
                        "array index must be an integer, got {:?}",
                        typed_index.ty
                    ),
                });
            }
            let ty = match &typed_target.ty {
                Type::Array(item) => item.as_ref().clone(),
                other => {
                    return Err(TypeError::Message {
                        message: format!("indexing requires an array, got {:?}", other),
                    });
                }
            };
            Ok(TypedExpr {
                ty,
                kind: TypedExprKind::Index {
                    target: Box::new(typed_target),
                    index: Box::new(typed_index),
                },
            })
        }
        Expr::BinOp { op, left, right } => {
            let typed_left = check_expr(left, env, sigs)?;
            let typed_right = check_expr(right, env, sigs)?;
            let ty = check_binop_type(op, &typed_left.ty, &typed_right.ty)?;
            Ok(TypedExpr {
                ty,
                kind: TypedExprKind::BinOp {
                    op: op.clone(),
                    left: Box::new(typed_left),
                    right: Box::new(typed_right),
                },
            })
        }
        Expr::UnaryOp { op, expr } => {
            let typed_inner = check_expr(expr, env, sigs)?;
            let ty = check_unaryop_type(op, &typed_inner.ty)?;
            Ok(TypedExpr {
                ty,
                kind: TypedExprKind::UnaryOp {
                    op: op.clone(),
                    expr: Box::new(typed_inner),
                },
            })
        }
    }
}

fn check_binop_type(op: &BinOp, left_ty: &Type, right_ty: &Type) -> Result<Type> {
    match op {
        BinOp::Add => match (left_ty, right_ty) {
            (Type::Integer, Type::Integer) => Ok(Type::Integer),
            (Type::String, Type::String) => Ok(Type::String),
            _ => Err(TypeError::Message {
                message: format!(
                    "operator '+' expects int+int or str+str, got {:?} and {:?}",
                    left_ty, right_ty
                ),
            }),
        },
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
            if left_ty == &Type::Integer && right_ty == &Type::Integer {
                Ok(Type::Integer)
            } else {
                Err(TypeError::Message {
                    message: format!(
                        "arithmetic operators require integers, got {:?} and {:?}",
                        left_ty, right_ty
                    ),
                })
            }
        }
        BinOp::Eq | BinOp::NotEq => {
            if left_ty == right_ty {
                Ok(Type::Bool)
            } else {
                Err(TypeError::Message {
                    message: format!(
                        "comparison requires matching types, got {:?} and {:?}",
                        left_ty, right_ty
                    ),
                })
            }
        }
        BinOp::Lt | BinOp::Gt | BinOp::LtEq | BinOp::GtEq => {
            if left_ty == &Type::Integer && right_ty == &Type::Integer {
                Ok(Type::Bool)
            } else {
                Err(TypeError::Message {
                    message: format!(
                        "ordering comparisons require integers, got {:?} and {:?}",
                        left_ty, right_ty
                    ),
                })
            }
        }
        BinOp::And | BinOp::Or => {
            if left_ty == &Type::Bool && right_ty == &Type::Bool {
                Ok(Type::Bool)
            } else {
                Err(TypeError::Message {
                    message: format!(
                        "boolean operators require bools, got {:?} and {:?}",
                        left_ty, right_ty
                    ),
                })
            }
        }
    }
}

fn check_unaryop_type(op: &UnaryOp, inner_ty: &Type) -> Result<Type> {
    match op {
        UnaryOp::Neg if inner_ty == &Type::Integer => Ok(Type::Integer),
        UnaryOp::Neg => Err(TypeError::Message {
            message: format!("unary '-' expects integer, got {:?}", inner_ty),
        }),
        UnaryOp::Not if inner_ty == &Type::Bool => Ok(Type::Bool),
        UnaryOp::Not => Err(TypeError::Message {
            message: format!("'not' expects bool, got {:?}", inner_ty),
        }),
    }
}

fn check_mutating_calls_in_expr(expr: &Expr, mut_vars: &ScopedSet) -> Result<()> {
    match expr {
        Expr::Call { callee, args }
            if matches!(Builtin::parse(callee), Some(Builtin::Push | Builtin::Pop)) =>
        {
            match args.first() {
                Some(Expr::Ident(name)) if mut_vars.contains(name) => {}
                Some(Expr::Ident(name)) => {
                    return Err(TypeError::Message {
                        message: format!(
                            "'{callee}' requires a mutable array variable, but '{name}' is immutable"
                        ),
                    });
                }
                Some(_) => {
                    return Err(TypeError::Message {
                        message: format!(
                            "'{callee}' requires an array variable as its first argument"
                        ),
                    });
                }
                None => {
                    return Err(TypeError::Message {
                        message: format!("'{callee}' requires at least one argument"),
                    });
                }
            }
            for arg in args {
                check_mutating_calls_in_expr(arg, mut_vars)?;
            }
        }
        Expr::Call { args, .. } | Expr::Array(args) => {
            for arg in args {
                check_mutating_calls_in_expr(arg, mut_vars)?;
            }
        }
        Expr::Index { target, index } => {
            check_mutating_calls_in_expr(target, mut_vars)?;
            check_mutating_calls_in_expr(index, mut_vars)?;
        }
        Expr::BinOp { left, right, .. } => {
            check_mutating_calls_in_expr(left, mut_vars)?;
            check_mutating_calls_in_expr(right, mut_vars)?;
        }
        Expr::UnaryOp { expr, .. } => check_mutating_calls_in_expr(expr, mut_vars)?,
        Expr::String(_) | Expr::Integer(_) | Expr::Bool(_) | Expr::Ident(_) => {}
    }
    Ok(())
}

fn validate_for_iter(iter: &TypedExpr) -> Result<Type> {
    match &iter.kind {
        TypedExprKind::Call { callee, args } if Builtin::parse(callee) == Some(Builtin::Range) => {
            if args.len() != 1 && args.len() != 2 {
                return Err(TypeError::Message {
                    message: "range() expects 1 or 2 integer arguments".to_string(),
                });
            }
            for arg in args {
                if arg.ty != Type::Integer {
                    return Err(TypeError::Message {
                        message: format!(
                            "range() arguments must be integers, got {:?}",
                            arg.ty
                        ),
                    });
                }
            }
            Ok(Type::Integer)
        }
        _ => match &iter.ty {
            Type::Array(item) => Ok(item.as_ref().clone()),
            other => Err(TypeError::Message {
                message: format!(
                    "for loop iterator must be a range(...) call or an array, got {:?}",
                    other
                ),
            }),
        },
    }
}
