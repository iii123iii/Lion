use std::collections::HashMap;

use lion_mir::{MirBinOp, MirExpr, MirFunction, MirStmt, MirUnaryOp};
use lion_types::{Builtin, FunctionSig, Type, type_from_name};

use crate::error::{CodegenError, Result};

pub fn build_sigs(program: &[MirFunction]) -> Result<HashMap<String, FunctionSig>> {
    let mut sigs = HashMap::new();
    let mut pending: Vec<&MirFunction> = program.iter().collect();

    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|function| match try_infer_mir_sig(function, &sigs) {
            Ok(Some(sig)) => {
                sigs.insert(function.name.clone(), sig);
                false
            }
            _ => true,
        });
        if pending.len() == before {
            let names = pending
                .iter()
                .map(|function| function.name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(CodegenError::Message(format!(
                "could not infer codegen signatures for: {names}"
            )));
        }
    }

    Ok(sigs)
}

fn try_infer_mir_sig(
    function: &MirFunction,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<FunctionSig>> {
    let mut param_types = Vec::new();
    for (_, type_name) in &function.params {
        param_types.push(type_from_name(type_name)?);
    }

    let mut env = function
        .params
        .iter()
        .map(|(name, type_name)| Ok((name.clone(), type_from_name(type_name)?)))
        .collect::<Result<HashMap<_, _>>>()?;

    let mut return_types = Vec::new();
    for stmt in &function.body {
        if collect_mir_returns(stmt, &mut env, sigs, &mut return_types)?.is_none() {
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
            return Err(CodegenError::Message(format!(
                "function '{}' has inconsistent return types",
                function.name
            )));
        }
    };

    Ok(Some(FunctionSig {
        params: param_types,
        return_type,
    }))
}

fn collect_mir_returns(
    stmt: &MirStmt,
    env: &mut HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
    returns: &mut Vec<Type>,
) -> Result<Option<()>> {
    match stmt {
        MirStmt::Let { name, value, .. } | MirStmt::Assign { name, value } => {
            let Some(ty) = infer_mir_type(value, env, sigs)? else {
                return Ok(None);
            };
            env.insert(name.clone(), ty);
        }
        MirStmt::Print(expr) | MirStmt::Expr(expr) => {
            if infer_mir_type(expr, env, sigs)?.is_none() {
                return Ok(None);
            }
        }
        MirStmt::Return(Some(expr)) => {
            let Some(ty) = infer_mir_type(expr, env, sigs)? else {
                return Ok(None);
            };
            returns.push(ty);
        }
        MirStmt::Return(None) => returns.push(Type::Unit),
        MirStmt::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            if infer_mir_type(condition, env, sigs)?.is_none() {
                return Ok(None);
            }
            let branch_env = env.clone();
            let mut then_env = branch_env.clone();
            for stmt in then_body {
                collect_mir_returns(stmt, &mut then_env, sigs, returns)?;
            }
            for (condition, body) in elif_branches {
                if infer_mir_type(condition, env, sigs)?.is_none() {
                    return Ok(None);
                }
                let mut elif_env = branch_env.clone();
                for stmt in body {
                    collect_mir_returns(stmt, &mut elif_env, sigs, returns)?;
                }
            }
            if let Some(body) = else_body {
                let mut else_env = branch_env;
                for stmt in body {
                    collect_mir_returns(stmt, &mut else_env, sigs, returns)?;
                }
            }
        }
        MirStmt::While { condition, body } => {
            if infer_mir_type(condition, env, sigs)?.is_none() {
                return Ok(None);
            }
            let mut loop_env = env.clone();
            for stmt in body {
                collect_mir_returns(stmt, &mut loop_env, sigs, returns)?;
            }
        }
        MirStmt::For { var, iter, body } => {
            let Some(item_ty) = infer_for_iter_item_type(iter, env, sigs)? else {
                return Ok(None);
            };
            let mut loop_env = env.clone();
            loop_env.insert(var.clone(), item_ty);
            for stmt in body {
                collect_mir_returns(stmt, &mut loop_env, sigs, returns)?;
            }
        }
        MirStmt::Break | MirStmt::Continue => {}
    }
    Ok(Some(()))
}

pub fn infer_mir_type(
    expr: &MirExpr,
    env: &HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<Type>> {
    match expr {
        MirExpr::String(_) => Ok(Some(Type::String)),
        MirExpr::Integer(_) => Ok(Some(Type::Integer)),
        MirExpr::Bool(_) => Ok(Some(Type::Bool)),
        MirExpr::Array(items) => infer_mir_array_type(items, env, sigs),
        MirExpr::Ident(name) => Ok(env.get(name).cloned()),
        MirExpr::Index { target, index } => infer_mir_index_type(target, index, env, sigs),
        MirExpr::BinOp { op, left, .. } => {
            let left_ty = infer_mir_type(left, env, sigs)?;
            Ok(Some(match op {
                MirBinOp::Add => left_ty.unwrap_or(Type::Integer),
                MirBinOp::Sub | MirBinOp::Mul | MirBinOp::Div | MirBinOp::Mod => Type::Integer,
                _ => Type::Bool,
            }))
        }
        MirExpr::UnaryOp { op, .. } => Ok(Some(match op {
            MirUnaryOp::Neg => Type::Integer,
            MirUnaryOp::Not => Type::Bool,
        })),
        MirExpr::Call { callee, args } => infer_call_ret(callee, args, env, sigs),
    }
}

fn infer_mir_array_type(
    items: &[MirExpr],
    env: &HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<Type>> {
    if items.is_empty() {
        return Ok(None);
    }

    let mut item_types = Vec::new();
    for item in items {
        let Some(ty) = infer_mir_type(item, env, sigs)? else {
            return Ok(None);
        };
        item_types.push(ty);
    }

    let first = item_types[0].clone();
    if item_types.iter().any(|ty| ty != &first) {
        return Err(CodegenError::Message(
            "array literal elements must all have the same type".to_string(),
        ));
    }

    Ok(Some(Type::Array(Box::new(first))))
}

pub fn infer_mir_index_type(
    target: &MirExpr,
    index: &MirExpr,
    env: &HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<Type>> {
    let Some(target_ty) = infer_mir_type(target, env, sigs)? else {
        return Ok(None);
    };
    let Some(index_ty) = infer_mir_type(index, env, sigs)? else {
        return Ok(None);
    };

    if index_ty != Type::Integer {
        return Err(CodegenError::Message(
            "array index must be an integer".to_string(),
        ));
    }

    match target_ty {
        Type::Array(item) => Ok(Some(*item)),
        other => Err(CodegenError::Message(format!(
            "indexing requires an array, got {:?}",
            other
        ))),
    }
}

pub fn infer_for_iter_item_type(
    iter: &MirExpr,
    env: &HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<Type>> {
    match iter {
        MirExpr::Call { callee, args } if callee == "range" => {
            if args.len() != 1 && args.len() != 2 {
                return Err(CodegenError::Message(
                    "range() expects 1 or 2 arguments".to_string(),
                ));
            }
            Ok(Some(Type::Integer))
        }
        _ => match infer_mir_type(iter, env, sigs)? {
            Some(Type::Array(item)) => Ok(Some(*item)),
            Some(other) => Err(CodegenError::Message(format!(
                "for-loop iterator must be range(...) or an array, got {:?}",
                other
            ))),
            None => Ok(None),
        },
    }
}

fn infer_call_ret(
    callee: &str,
    args: &[MirExpr],
    env: &HashMap<String, Type>,
    sigs: &HashMap<String, FunctionSig>,
) -> Result<Option<Type>> {
    let mut arg_types = Vec::new();
    for arg in args {
        let Some(ty) = infer_mir_type(arg, env, sigs)? else {
            return Ok(None);
        };
        arg_types.push(ty);
    }

    let result = match Builtin::parse(callee) {
        Some(Builtin::Pop) => match arg_types.first() {
            Some(Type::Array(item)) => *item.clone(),
            _ => return Ok(None),
        },
        Some(Builtin::Range) => Type::Unit,
        Some(builtin) => match builtin.simple_return_type() {
            Some(ty) => ty,
            None => return Ok(None),
        },
        None => match sigs.get(callee) {
            Some(sig) => sig.return_type.clone(),
            None => return Ok(None),
        },
    };

    Ok(Some(result))
}
