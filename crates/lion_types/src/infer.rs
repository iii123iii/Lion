use lion_hir::{BinOp, Expr, UnaryOp};

use crate::env::ScopeStack;
use crate::{Builtin, FunctionSig, Result, Type, TypeError};

pub(crate) fn checked_type(
    expr: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Type> {
    infer_expr_type(expr, env, sigs)?.ok_or(TypeError::CouldNotInferExpressionType)
}

pub(crate) fn infer_expr_type(
    expr: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    match expr {
        Expr::String(_) => Ok(Some(Type::String)),
        Expr::Integer(_) => Ok(Some(Type::Integer)),
        Expr::Bool(_) => Ok(Some(Type::Bool)),
        Expr::Array(items) => infer_array_literal_type(items, env, sigs),
        Expr::Ident(name) => env
            .get(name)
            .cloned()
            .ok_or_else(|| TypeError::UnknownIdentifier { name: name.clone() })
            .map(Some),
        Expr::Call { callee, args } => infer_call_type(callee, args, env, sigs),
        Expr::Index { target, index } => infer_index_type(target, index, env, sigs),
        Expr::BinOp { op, left, right } => infer_binop_type(op, left, right, env, sigs),
        Expr::UnaryOp { op, expr } => infer_unaryop_type(op, expr, env, sigs),
    }
}

fn infer_array_literal_type(
    items: &[Expr],
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    if items.is_empty() {
        return Err(TypeError::Message {
            message:
                "empty array literals need an element type; use int_array(), str_array(), or bool_array()"
                    .to_string(),
        });
    }

    let mut item_types = Vec::new();
    for item in items {
        let Some(ty) = infer_expr_type(item, env, sigs)? else {
            return Ok(None);
        };
        item_types.push(ty);
    }

    let first = item_types[0].clone();
    if item_types.iter().any(|ty| ty != &first) {
        return Err(TypeError::Message {
            message: "array literal elements must all have the same type".to_string(),
        });
    }

    Ok(Some(Type::Array(Box::new(first))))
}

fn infer_index_type(
    target: &Expr,
    index: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    let Some(target_ty) = infer_expr_type(target, env, sigs)? else {
        return Ok(None);
    };
    let Some(index_ty) = infer_expr_type(index, env, sigs)? else {
        return Ok(None);
    };

    if index_ty != Type::Integer {
        return Err(TypeError::Message {
            message: format!("array index must be an integer, got {:?}", index_ty),
        });
    }

    match target_ty {
        Type::Array(item) => Ok(Some(*item)),
        other => Err(TypeError::Message {
            message: format!("indexing requires an array, got {:?}", other),
        }),
    }
}

fn infer_binop_type(
    op: &BinOp,
    left: &Expr,
    right: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    let Some(left_ty) = infer_expr_type(left, env, sigs)? else {
        return Ok(None);
    };
    let Some(right_ty) = infer_expr_type(right, env, sigs)? else {
        return Ok(None);
    };

    match op {
        BinOp::Add => match (&left_ty, &right_ty) {
            (Type::Integer, Type::Integer) => Ok(Some(Type::Integer)),
            (Type::String, Type::String) => Ok(Some(Type::String)),
            _ => Err(TypeError::Message {
                message: format!(
                    "operator '+' expects int+int or str+str, got {:?} and {:?}",
                    left_ty, right_ty
                ),
            }),
        },
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
            if left_ty == Type::Integer && right_ty == Type::Integer {
                Ok(Some(Type::Integer))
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
                Ok(Some(Type::Bool))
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
            if left_ty == Type::Integer && right_ty == Type::Integer {
                Ok(Some(Type::Bool))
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
            if left_ty == Type::Bool && right_ty == Type::Bool {
                Ok(Some(Type::Bool))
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

fn infer_unaryop_type(
    op: &UnaryOp,
    expr: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    let Some(inner_ty) = infer_expr_type(expr, env, sigs)? else {
        return Ok(None);
    };

    match op {
        UnaryOp::Neg if inner_ty == Type::Integer => Ok(Some(Type::Integer)),
        UnaryOp::Neg => Err(TypeError::Message {
            message: format!("unary '-' expects integer, got {:?}", inner_ty),
        }),
        UnaryOp::Not if inner_ty == Type::Bool => Ok(Some(Type::Bool)),
        UnaryOp::Not => Err(TypeError::Message {
            message: format!("'not' expects bool, got {:?}", inner_ty),
        }),
    }
}

pub(crate) fn infer_for_iter_item_type(
    iter: &Expr,
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    match iter {
        Expr::Call { callee, args } if Builtin::parse(callee) == Some(Builtin::Range) => {
            if args.len() != 1 && args.len() != 2 {
                return Err(TypeError::Message {
                    message: "range() expects 1 or 2 integer arguments".to_string(),
                });
            }
            for arg in args {
                let ty = checked_type(arg, env, sigs)?;
                if ty != Type::Integer {
                    return Err(TypeError::Message {
                        message: format!("range() arguments must be integers, got {:?}", ty),
                    });
                }
            }
            Ok(Some(Type::Integer))
        }
        _ => match infer_expr_type(iter, env, sigs)? {
            Some(Type::Array(item)) => Ok(Some(*item)),
            Some(other) => Err(TypeError::Message {
                message: format!(
                    "for loop iterator must be a range(...) call or an array, got {:?}",
                    other
                ),
            }),
            None => Ok(None),
        },
    }
}

fn infer_call_type(
    callee: &str,
    args: &[Expr],
    env: &ScopeStack<Type>,
    sigs: &[(&str, &FunctionSig)],
) -> Result<Option<Type>> {
    let mut arg_types = Vec::new();
    for arg in args {
        let Some(ty) = infer_expr_type(arg, env, sigs)? else {
            return Ok(None);
        };
        arg_types.push(ty);
    }

    if let Some(builtin) = Builtin::parse(callee) {
        return infer_builtin_call_type(builtin, &arg_types);
    }

    let sig = sigs
        .iter()
        .find_map(|(name, sig)| (*name == callee).then_some(*sig))
        .ok_or_else(|| TypeError::UnknownFunction {
            name: callee.to_string(),
        })?;

    if arg_types.len() != sig.params.len() {
        return Err(TypeError::ArityMismatch {
            name: callee.to_string(),
            expected: sig.params.len(),
            actual: arg_types.len(),
        });
    }

    for (index, (actual, expected)) in arg_types.iter().zip(sig.params.iter()).enumerate() {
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

    Ok(Some(sig.return_type.clone()))
}

pub(crate) fn infer_builtin_call_type(
    builtin: Builtin,
    arg_types: &[Type],
) -> Result<Option<Type>> {
    if let Some(ty) = builtin.simple_return_type() {
        match builtin {
            Builtin::Len => {
                ensure_arity(builtin, arg_types, 1)?;
                match &arg_types[0] {
                    Type::String | Type::Array(_) => {}
                    other => {
                        return Err(TypeError::Message {
                            message: format!("len expects a string or array, got {:?}", other),
                        });
                    }
                }
            }
            Builtin::Concat | Builtin::JsonStr | Builtin::JsonMerge => {
                ensure_types(builtin, arg_types, &[Type::String, Type::String])?
            }
            Builtin::JsonIntVal => {
                ensure_types(builtin, arg_types, &[Type::String, Type::Integer])?
            }
            Builtin::ReadText
            | Builtin::FileExists
            | Builtin::DeleteFile
            | Builtin::HttpGet
            | Builtin::HttpDelete
            | Builtin::HttpGetStatus
            | Builtin::JsonPretty
            | Builtin::DbOpen
            | Builtin::DbExec
            | Builtin::DbQueryStr
            | Builtin::DbQueryInt
            | Builtin::DbRows
            | Builtin::DbQueryJson
            | Builtin::Trim
            | Builtin::Upper
            | Builtin::Lower
            | Builtin::EnvGet
            | Builtin::InputPrompt
            | Builtin::ServerHeader
            | Builtin::ServerQuery => ensure_types(builtin, arg_types, &[Type::String])?,
            Builtin::Contains | Builtin::StartsWith | Builtin::EndsWith => {
                ensure_types(builtin, arg_types, &[Type::String, Type::String])?
            }
            Builtin::Replace => ensure_types(
                builtin,
                arg_types,
                &[Type::String, Type::String, Type::String],
            )?,
            Builtin::SplitFirst
            | Builtin::SplitLast
            | Builtin::IndexOf
            | Builtin::CountSubstr
            | Builtin::JsonGet
            | Builtin::JsonGetInt
            | Builtin::JsonGetBool
            | Builtin::JsonHasKey
            | Builtin::JsonPath
            | Builtin::JsonPathInt
            | Builtin::JsonPathBool
            | Builtin::DbQueryParam
            | Builtin::DbQueryIntParam => {
                ensure_types(builtin, arg_types, &[Type::String, Type::String])?
            }
            Builtin::Substr => ensure_types(
                builtin,
                arg_types,
                &[Type::String, Type::Integer, Type::Integer],
            )?,
            Builtin::JsonArrayLen | Builtin::JsonArrayItem | Builtin::JsonKeys => {
                if matches!(builtin, Builtin::JsonArrayItem) {
                    ensure_types(
                        builtin,
                        arg_types,
                        &[Type::String, Type::String, Type::Integer],
                    )?;
                } else if matches!(builtin, Builtin::JsonKeys) {
                    ensure_types(builtin, arg_types, &[Type::String, Type::Integer])?;
                } else {
                    ensure_types(builtin, arg_types, &[Type::String, Type::String])?;
                }
            }
            Builtin::Repeat | Builtin::CharAt | Builtin::ArgsGet | Builtin::TimeFormat => {
                ensure_types(builtin, arg_types, &[Type::String, Type::Integer]).or_else(|_| {
                    if matches!(builtin, Builtin::ArgsGet | Builtin::TimeFormat) {
                        ensure_types(builtin, arg_types, &[Type::Integer])
                    } else {
                        Err(TypeError::Message {
                            message: String::new(),
                        })
                    }
                })?
            }
            Builtin::PadLeft | Builtin::PadRight => ensure_types(
                builtin,
                arg_types,
                &[Type::String, Type::Integer, Type::String],
            )?,
            Builtin::ToString => ensure_arity(builtin, arg_types, 1)?,
            Builtin::ToInt => {
                ensure_arity(builtin, arg_types, 1)?;
                match arg_types.first() {
                    Some(Type::String) | Some(Type::Integer) => {}
                    other => {
                        return Err(TypeError::Message {
                            message: format!("to_int expects string or integer, got {:?}", other),
                        });
                    }
                }
            }
            Builtin::ToBool => {
                ensure_arity(builtin, arg_types, 1)?;
                match arg_types.first() {
                    Some(Type::String) => {}
                    other => {
                        return Err(TypeError::Message {
                            message: format!("to_bool expects string, got {:?}", other),
                        });
                    }
                }
            }
            Builtin::Abs => ensure_types(builtin, arg_types, &[Type::Integer])?,
            Builtin::Max
            | Builtin::Min
            | Builtin::Pow
            | Builtin::RandomInt
            | Builtin::HttpPost
            | Builtin::HttpPut
            | Builtin::HttpPostJson
            | Builtin::HttpPutJson
            | Builtin::HttpPatch
            | Builtin::WriteText
            | Builtin::AppendText
            | Builtin::EnvSet => {
                if matches!(
                    builtin,
                    Builtin::Max | Builtin::Min | Builtin::Pow | Builtin::RandomInt
                ) {
                    ensure_types(builtin, arg_types, &[Type::Integer, Type::Integer])?;
                } else {
                    ensure_types(builtin, arg_types, &[Type::String, Type::String])?;
                }
            }
            Builtin::ServerBind => {
                ensure_types(builtin, arg_types, &[Type::String, Type::Integer])?
            }
            Builtin::ServerReply
            | Builtin::ServerReplyJson
            | Builtin::ServerReplyHtml
            | Builtin::DbExecIntParam => {
                ensure_types(builtin, arg_types, &[Type::Integer, Type::String])
                    .or_else(|_| ensure_types(builtin, arg_types, &[Type::String, Type::Integer]))?
            }
            Builtin::ServerReplyWithType => ensure_types(
                builtin,
                arg_types,
                &[Type::Integer, Type::String, Type::String],
            )?,
            Builtin::DbExecParam => {
                ensure_types(builtin, arg_types, &[Type::String, Type::String])?
            }
            Builtin::Clamp => ensure_types(
                builtin,
                arg_types,
                &[Type::Integer, Type::Integer, Type::Integer],
            )?,
            Builtin::Input
            | Builtin::ArgsLen
            | Builtin::TimeNow
            | Builtin::ServerNext
            | Builtin::ServerPath
            | Builtin::ServerMethod
            | Builtin::ServerBody
            | Builtin::DbClose => ensure_arity(builtin, arg_types, 0)?,
            Builtin::TimeSleep | Builtin::Exit => {
                ensure_types(builtin, arg_types, &[Type::Integer])?
            }
            Builtin::Range => unreachable!(),
            Builtin::IntArray | Builtin::StrArray | Builtin::BoolArray => {
                ensure_arity(builtin, arg_types, 0)?
            }
            Builtin::Push => ensure_arity(builtin, arg_types, 2)?,
            Builtin::Pop => unreachable!(),
            _ => {}
        }
        return Ok(Some(ty));
    }

    match builtin {
        Builtin::Pop => match arg_types.first() {
            Some(Type::Array(item)) => Ok(Some(*item.clone())),
            other => Err(TypeError::Message {
                message: format!("pop expects an array, got {:?}", other),
            }),
        },
        Builtin::Range => {
            if arg_types.len() != 1 && arg_types.len() != 2 {
                return Err(TypeError::Message {
                    message: "range() expects 1 or 2 arguments".to_string(),
                });
            }
            for ty in arg_types {
                if ty != &Type::Integer {
                    return Err(TypeError::Message {
                        message: "range() requires integer arguments".to_string(),
                    });
                }
            }
            Ok(Some(Type::Unit))
        }
        _ => unreachable!("simple_return_type handled all non-special builtins"),
    }
}

fn ensure_arity(name: Builtin, args: &[Type], expected: usize) -> Result<()> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(TypeError::ArityMismatch {
            name: name.name().to_string(),
            expected,
            actual: args.len(),
        })
    }
}

fn ensure_types(name: Builtin, args: &[Type], expected: &[Type]) -> Result<()> {
    ensure_arity(name, args, expected.len())?;
    for (actual, exp) in args.iter().zip(expected.iter()) {
        if actual != exp {
            return Err(TypeError::ExpectedType {
                expected: exp.clone(),
                actual: actual.clone(),
            });
        }
    }
    Ok(())
}
