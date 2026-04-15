use std::collections::{BTreeSet, HashMap, HashSet};

use lion_hir::{Expr, Function, Module, SourceLoc, Stmt};

use crate::env::ScopeStack;
use crate::infer::{infer_expr_type, infer_for_iter_item_type};
use crate::{FunctionSig, Result, Type, TypeError, type_from_name};

pub fn infer_function_signatures(module: &Module) -> Result<HashMap<String, FunctionSig>> {
    let mut sigs = HashMap::new();
    let mut pending: Vec<&Function> = module.functions.iter().collect();
    let all_function_names = module
        .functions
        .iter()
        .map(|function| function.name.clone())
        .collect::<HashSet<_>>();

    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|function| match try_infer_sig(function, &sigs) {
            Ok(Some(sig)) => {
                sigs.insert(function.name.clone(), sig);
                false
            }
            Ok(None) | Err(_) => true,
        });
        if pending.len() == before {
            let pending_names = pending
                .iter()
                .map(|function| function.name.clone())
                .collect::<HashSet<_>>();
            let mut details = pending
                .iter()
                .map(|function| {
                    explain_pending_function(
                        module,
                        function,
                        &sigs,
                        &pending_names,
                        &all_function_names,
                    )
                })
                .collect::<Vec<_>>();
            details.sort();
            if details
                .iter()
                .all(|detail| detail.contains("waiting on signature"))
            {
                details.push(
                    "inference appears stuck on a cycle of function calls; break the cycle or make one function's return shape independently inferable".to_string(),
                );
            }
            return Err(TypeError::CouldNotInferFunctionSignatures {
                details: details.join("\n"),
            });
        }
    }

    if !sigs.contains_key("main") {
        return Err(TypeError::MissingMainFunction);
    }

    Ok(sigs)
}

fn explain_pending_function(
    module: &Module,
    function: &Function,
    sigs: &HashMap<String, FunctionSig>,
    pending_names: &HashSet<String>,
    all_function_names: &HashSet<String>,
) -> String {
    let reason = match try_infer_sig(function, sigs) {
        Ok(Some(_)) => PendingReason::Other("internal inference inconsistency".to_string()),
        Ok(None) => {
            let deps = collect_pending_deps(function, pending_names);
            if deps.is_empty() {
                PendingReason::UnresolvedExpressions
            } else {
                PendingReason::WaitingOn(deps.into_iter().collect())
            }
        }
        Err(TypeError::UnknownFunction { name }) if pending_names.contains(&name) => {
            PendingReason::WaitingOn(vec![name])
        }
        Err(TypeError::UnknownFunction { name }) if all_function_names.contains(&name) => {
            PendingReason::Other(format!(
                "call to `{name}` could not be resolved during signature inference"
            ))
        }
        Err(TypeError::UnknownFunction { name }) => PendingReason::UnknownFunction(name),
        Err(err) => PendingReason::Other(err.to_string()),
    };

    format_pending_reason(module, function.name.as_str(), &reason)
}

enum PendingReason {
    WaitingOn(Vec<String>),
    UnknownFunction(String),
    UnresolvedExpressions,
    Other(String),
}

fn format_pending_reason(module: &Module, function_name: &str, reason: &PendingReason) -> String {
    let mut lines = vec![format!(
        "  - function `{function_name}`{}",
        function_decl_suffix(module, function_name)
    )];
    match reason {
        PendingReason::WaitingOn(names) => {
            let list = names
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let noun = if names.len() == 1 { "signature" } else { "signatures" };
            lines.push(format!("    reason: waiting on {noun} of {list}"));
            if let Some(loc) = names
                .first()
                .and_then(|name| module.locations.call_site(function_name, name))
            {
                lines.push(format!("    at: {}", format_loc(loc)));
            }
            lines.push(format!(
                "    note: this function's return type depends on {}",
                if names.len() == 1 {
                    format!("the result of {list}")
                } else {
                    format!("calls to {list}")
                }
            ));
        }
        PendingReason::UnknownFunction(name) => {
            lines.push(format!("    reason: unknown function `{name}`"));
            if let Some(loc) = module.locations.call_site(function_name, name) {
                lines.push(format!("    at: {}", format_loc(loc)));
            }
            lines.push(format!(
                "    help: define `fn {name}(...)` or fix the callee name if this is a typo"
            ));
        }
        PendingReason::UnresolvedExpressions => {
            lines.push(
                "    reason: contains expressions whose types are still unresolved".to_string(),
            );
            lines.push(
                "    help: make intermediate return values more explicit or simplify the function body to isolate the ambiguous expression".to_string(),
            );
        }
        PendingReason::Other(message) => {
            lines.push(format!("    reason: {message}"));
        }
    }
    lines.join("\n")
}

fn format_loc(loc: SourceLoc) -> String {
    format!("line {}, column {}", loc.line, loc.column)
}

fn function_decl_suffix(module: &Module, function_name: &str) -> String {
    module
        .locations
        .function_decl(function_name)
        .map(|loc| format!(" (declared at {})", format_loc(loc)))
        .unwrap_or_default()
}

fn collect_pending_deps(function: &Function, pending_names: &HashSet<String>) -> BTreeSet<String> {
    let mut deps = BTreeSet::new();
    for stmt in &function.body {
        collect_pending_deps_stmt(stmt, pending_names, &mut deps);
    }
    deps.remove(&function.name);
    deps
}

fn collect_pending_deps_stmt(
    stmt: &Stmt,
    pending_names: &HashSet<String>,
    deps: &mut BTreeSet<String>,
) {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } | Stmt::Print(value) | Stmt::Expr(value) => {
            collect_pending_deps_expr(value, pending_names, deps);
        }
        Stmt::Return(Some(value)) => collect_pending_deps_expr(value, pending_names, deps),
        Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
        Stmt::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            collect_pending_deps_expr(condition, pending_names, deps);
            for stmt in then_body {
                collect_pending_deps_stmt(stmt, pending_names, deps);
            }
            for (condition, body) in elif_branches {
                collect_pending_deps_expr(condition, pending_names, deps);
                for stmt in body {
                    collect_pending_deps_stmt(stmt, pending_names, deps);
                }
            }
            if let Some(body) = else_body {
                for stmt in body {
                    collect_pending_deps_stmt(stmt, pending_names, deps);
                }
            }
        }
        Stmt::While { condition, body } => {
            collect_pending_deps_expr(condition, pending_names, deps);
            for stmt in body {
                collect_pending_deps_stmt(stmt, pending_names, deps);
            }
        }
        Stmt::For { iter, body, .. } => {
            collect_pending_deps_expr(iter, pending_names, deps);
            for stmt in body {
                collect_pending_deps_stmt(stmt, pending_names, deps);
            }
        }
    }
}

fn collect_pending_deps_expr(
    expr: &Expr,
    pending_names: &HashSet<String>,
    deps: &mut BTreeSet<String>,
) {
    match expr {
        Expr::Call { callee, args } => {
            if pending_names.contains(callee) {
                deps.insert(callee.clone());
            }
            for arg in args {
                collect_pending_deps_expr(arg, pending_names, deps);
            }
        }
        Expr::Array(items) => {
            for item in items {
                collect_pending_deps_expr(item, pending_names, deps);
            }
        }
        Expr::Index { target, index } => {
            collect_pending_deps_expr(target, pending_names, deps);
            collect_pending_deps_expr(index, pending_names, deps);
        }
        Expr::BinOp { left, right, .. } => {
            collect_pending_deps_expr(left, pending_names, deps);
            collect_pending_deps_expr(right, pending_names, deps);
        }
        Expr::UnaryOp { expr, .. } => collect_pending_deps_expr(expr, pending_names, deps),
        Expr::String(_) | Expr::Integer(_) | Expr::Bool(_) | Expr::Ident(_) => {}
    }
}

fn try_infer_sig(
    function: &Function,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<FunctionSig>> {
    let mut param_types = Vec::new();
    for param in &function.params {
        param_types.push(type_from_name(&param.type_name)?);
    }

    let mut env = ScopeStack::from_iter(
        function
            .params
            .iter()
            .zip(param_types.iter())
            .map(|(param, ty)| (param.name.clone(), ty.clone())),
    );

    let sig_refs = sigs.iter().map(|(name, sig)| (name.as_str(), sig)).collect::<Vec<_>>();
    let mut return_types = Vec::new();
    for stmt in &function.body {
        if collect_returns(stmt, &mut env, &sig_refs, &mut return_types)?.is_none() {
            return Ok(None);
        }
    }

    let return_type = if return_types.is_empty() {
        Type::Unit
    } else {
        let first = return_types[0].clone();
        if return_types.iter().all(|ty| ty == &first) {
            first
        } else {
            return Err(TypeError::InconsistentReturnTypes {
                name: function.name.clone(),
            });
        }
    };

    Ok(Some(FunctionSig {
        params: param_types,
        return_type,
    }))
}

fn collect_returns(
    stmt: &Stmt,
    env: &mut ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
    returns: &mut Vec<Type>,
) -> Result<Option<()>> {
    match stmt {
        Stmt::Let { name, value, .. } => {
            let Some(ty) = infer_expr_type(value, env, sigs)? else {
                return Ok(None);
            };
            env.insert(name.clone(), ty);
        }
        Stmt::Assign { name, value } => {
            let Some(ty) = infer_expr_type(value, env, sigs)? else {
                return Ok(None);
            };
            if !env.assign(name, ty) {
                return Err(TypeError::UnknownIdentifier { name: name.clone() });
            }
        }
        Stmt::Print(expr) | Stmt::Expr(expr) => {
            if infer_expr_type(expr, env, sigs)?.is_none() {
                return Ok(None);
            }
        }
        Stmt::Return(Some(expr)) => {
            let Some(ty) = infer_expr_type(expr, env, sigs)? else {
                return Ok(None);
            };
            returns.push(ty);
        }
        Stmt::Return(None) => returns.push(Type::Unit),
        Stmt::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            if infer_expr_type(condition, env, sigs)?.is_none() {
                return Ok(None);
            }
            env.push_scope();
            for stmt in then_body {
                if collect_returns(stmt, env, sigs, returns)?.is_none() {
                    return Ok(None);
                }
            }
            env.pop_scope();

            for (cond, body) in elif_branches {
                if infer_expr_type(cond, env, sigs)?.is_none() {
                    return Ok(None);
                }
                env.push_scope();
                for stmt in body {
                    if collect_returns(stmt, env, sigs, returns)?.is_none() {
                        return Ok(None);
                    }
                }
                env.pop_scope();
            }

            if let Some(body) = else_body {
                env.push_scope();
                for stmt in body {
                    if collect_returns(stmt, env, sigs, returns)?.is_none() {
                        return Ok(None);
                    }
                }
                env.pop_scope();
            }
        }
        Stmt::While { condition, body } => {
            if infer_expr_type(condition, env, sigs)?.is_none() {
                return Ok(None);
            }
            env.push_scope();
            for stmt in body {
                if collect_returns(stmt, env, sigs, returns)?.is_none() {
                    return Ok(None);
                }
            }
            env.pop_scope();
        }
        Stmt::For { var, iter, body } => {
            let Some(item_ty) = infer_for_iter_item_type(iter, env, sigs)? else {
                return Ok(None);
            };
            env.push_scope();
            env.insert(var.clone(), item_ty);
            for stmt in body {
                if collect_returns(stmt, env, sigs, returns)?.is_none() {
                    return Ok(None);
                }
            }
            env.pop_scope();
        }
        Stmt::Break | Stmt::Continue => {}
    }
    Ok(Some(()))
}
