use std::collections::HashSet;

use proc_macro2::{Ident, Literal, TokenStream};
use quote::{format_ident, quote};

use lion_mir::{
    MirBinOp, MirExpr, MirExprKind, MirFunction, MirStmt, MirUnaryOp,
};
use lion_types::Type;

use crate::error::{CodegenError, Result};
use crate::syntax::assemble_file;

pub struct BackendCtx<'a> {
    pub functions: &'a [MirFunction],
}

#[derive(Clone)]
struct FunctionCtx<'a> {
    fn_name: &'a str,
    fn_return: &'a Type,
    mut_vars: HashSet<String>,
}

pub fn emit_user_code_file(program: &[MirFunction], backend: &BackendCtx<'_>) -> Result<String> {
    let mut functions = Vec::with_capacity(backend.functions.len().max(program.len()));
    for function in program {
        functions.push(emit_function(function)?);
    }

    assemble_file(
        quote! {
            #![allow(unused_imports)]
            use crate::runtime::*;

            #(#functions)*
        },
        "src/user_code.rs",
    )
}

fn emit_function(function: &MirFunction) -> Result<TokenStream> {
    let mut ctx = FunctionCtx {
        fn_name: &function.name,
        fn_return: &function.return_type,
        mut_vars: function.params.iter().map(|(name, _)| name.clone()).collect(),
    };

    let statements = function
        .body
        .iter()
        .map(|stmt| emit_stmt(stmt, &mut ctx))
        .collect::<Result<Vec<_>>>()?;

    if function.return_type != Type::Unit && !matches!(function.body.last(), Some(MirStmt::Return(_)))
    {
        return Err(CodegenError::Message(format!(
            "function '{}' must end with an explicit return",
            function.name
        )));
    }

    let fn_ident = rust_user_fn_ident(&function.name);
    let param_tokens = function
        .params
        .iter()
        .map(|(name, ty)| {
            let ident = rust_user_ident(name);
            let ty = rust_type_tokens(ty);
            quote! { #ident: #ty }
        })
        .collect::<Vec<_>>();

    if function.name == "main" {
        Ok(quote! {
            pub(crate) fn #fn_ident() {
                #(#statements)*
            }
        })
    } else {
        let return_ty = rust_type_tokens(&function.return_type);
        Ok(quote! {
            pub(crate) fn #fn_ident(#(#param_tokens),*) -> #return_ty {
                #(#statements)*
            }
        })
    }
}

fn emit_stmt(stmt: &MirStmt, ctx: &mut FunctionCtx<'_>) -> Result<TokenStream> {
    match stmt {
        MirStmt::Let {
            mutable,
            name,
            value,
            ..
        } => {
            if *mutable {
                ctx.mut_vars.insert(name.clone());
            }
            let ident = rust_user_ident(name);
            let value = emit_expr(value, ctx)?;
            if *mutable {
                Ok(quote! { let mut #ident = #value; })
            } else {
                Ok(quote! { let #ident = #value; })
            }
        }
        MirStmt::Assign { name, value } => {
            let ident = rust_user_ident(name);
            let value = emit_expr(value, ctx)?;
            Ok(quote! { #ident = #value; })
        }
        MirStmt::Print(expr) => {
            let rendered = emit_expr(expr, ctx)?;
            if matches!(&expr.ty, Type::Array(_)) {
                Ok(quote! { println!("{:?}", #rendered); })
            } else {
                Ok(quote! { println!("{}", #rendered); })
            }
        }
        MirStmt::Return(None) => Ok(quote! { return; }),
        MirStmt::Return(Some(expr)) => {
            let rendered = emit_expr(expr, ctx)?;
            if ctx.fn_name == "main" || ctx.fn_return == &Type::Unit {
                Ok(quote! {
                    let _ = #rendered;
                    return;
                })
            } else {
                Ok(quote! { return #rendered; })
            }
        }
        MirStmt::Expr(expr) => {
            let rendered = emit_expr(expr, ctx)?;
            Ok(quote! { #rendered; })
        }
        MirStmt::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            let cond = emit_expr(condition, ctx)?;
            let branch_ctx = ctx.clone();
            let mut then_ctx = branch_ctx.clone();
            let then_stmts = then_body
                .iter()
                .map(|stmt| emit_stmt(stmt, &mut then_ctx))
                .collect::<Result<Vec<_>>>()?;

            let mut branch_tokens = quote! { if #cond { #(#then_stmts)* } };
            for (elif_cond, elif_body) in elif_branches {
                let cond_tokens = emit_expr(elif_cond, ctx)?;
                let mut elif_ctx = branch_ctx.clone();
                let body_tokens = elif_body
                    .iter()
                    .map(|stmt| emit_stmt(stmt, &mut elif_ctx))
                    .collect::<Result<Vec<_>>>()?;
                branch_tokens = quote! {
                    #branch_tokens else if #cond_tokens { #(#body_tokens)* }
                };
            }

            if let Some(else_body) = else_body {
                let mut else_ctx = branch_ctx;
                let else_tokens = else_body
                    .iter()
                    .map(|stmt| emit_stmt(stmt, &mut else_ctx))
                    .collect::<Result<Vec<_>>>()?;
                branch_tokens = quote! {
                    #branch_tokens else { #(#else_tokens)* }
                };
            }
            Ok(branch_tokens)
        }
        MirStmt::While { condition, body } => {
            let cond = emit_expr(condition, ctx)?;
            let mut loop_ctx = ctx.clone();
            let body_tokens = body
                .iter()
                .map(|stmt| emit_stmt(stmt, &mut loop_ctx))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! { while #cond { #(#body_tokens)* } })
        }
        MirStmt::For {
            var,
            item_ty,
            iter,
            body,
        } => {
            let iterator = emit_for_iter(iter, item_ty, ctx)?;
            let mut loop_ctx = ctx.clone();
            loop_ctx.mut_vars.insert(var.clone());
            let var_ident = rust_user_ident(var);
            let body_tokens = body
                .iter()
                .map(|stmt| emit_stmt(stmt, &mut loop_ctx))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! {
                for #var_ident in #iterator {
                    #(#body_tokens)*
                }
            })
        }
        MirStmt::Break => Ok(quote! { break; }),
        MirStmt::Continue => Ok(quote! { continue; }),
    }
}

fn emit_for_iter(iter: &MirExpr, item_ty: &Type, ctx: &FunctionCtx<'_>) -> Result<TokenStream> {
    match &iter.kind {
        MirExprKind::Call { callee, args } if callee == "range" => match args.len() {
            1 => {
                let end = emit_expr(&args[0], ctx)?;
                Ok(quote! { 0..(#end) })
            }
            2 => {
                let start = emit_expr(&args[0], ctx)?;
                let end = emit_expr(&args[1], ctx)?;
                Ok(quote! { (#start)..(#end) })
            }
            n => Err(CodegenError::Message(format!("range() takes 1 or 2 arguments, got {n}"))),
        },
        _ => {
            let rendered = emit_expr(iter, ctx)?;
            let iterator = match item_ty {
                Type::Integer | Type::Bool => quote! { (#rendered).iter().copied() },
                _ => quote! { (#rendered).iter().cloned() },
            };
            Ok(iterator)
        }
    }
}

fn emit_expr(expr: &MirExpr, ctx: &FunctionCtx<'_>) -> Result<TokenStream> {
    match &expr.kind {
        MirExprKind::String(value) => {
            let literal = Literal::string(value);
            Ok(quote! { #literal.to_string() })
        }
        MirExprKind::Integer(value) => {
            let value = *value;
            Ok(quote! { #value })
        }
        MirExprKind::Bool(value) => {
            let value = *value;
            Ok(quote! { #value })
        }
        MirExprKind::Array(items) => {
            let items = items
                .iter()
                .map(|item| emit_expr(item, ctx))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! { vec![#(#items),*] })
        }
        MirExprKind::Ident(name) => {
            let ident = rust_user_ident(name);
            Ok(quote! { #ident })
        }
        MirExprKind::Index { target, index } => {
            let target = emit_expr(target, ctx)?;
            let index = emit_expr(index, ctx)?;
            match expr.ty {
                Type::Integer | Type::Bool => Ok(quote! { (#target)[#index as usize] }),
                _ => Ok(quote! { (#target)[#index as usize].clone() }),
            }
        }
        MirExprKind::BinOp { op, left, right } => {
            let left_tokens = emit_expr(left, ctx)?;
            let right_tokens = emit_expr(right, ctx)?;
            if matches!(op, MirBinOp::Add) && left.ty == Type::String {
                return Ok(quote! { format!("{}{}", #left_tokens, #right_tokens) });
            }
            let tokens = match op {
                MirBinOp::Add => quote! { (#left_tokens + #right_tokens) },
                MirBinOp::Sub => quote! { (#left_tokens - #right_tokens) },
                MirBinOp::Mul => quote! { (#left_tokens * #right_tokens) },
                MirBinOp::Div => quote! { (#left_tokens / #right_tokens) },
                MirBinOp::Mod => quote! { (#left_tokens % #right_tokens) },
                MirBinOp::Eq => quote! { (#left_tokens == #right_tokens) },
                MirBinOp::NotEq => quote! { (#left_tokens != #right_tokens) },
                MirBinOp::Lt => quote! { (#left_tokens < #right_tokens) },
                MirBinOp::Gt => quote! { (#left_tokens > #right_tokens) },
                MirBinOp::LtEq => quote! { (#left_tokens <= #right_tokens) },
                MirBinOp::GtEq => quote! { (#left_tokens >= #right_tokens) },
                MirBinOp::And => quote! { (#left_tokens && #right_tokens) },
                MirBinOp::Or => quote! { (#left_tokens || #right_tokens) },
            };
            Ok(tokens)
        }
        MirExprKind::UnaryOp { op, expr } => {
            let inner = emit_expr(expr, ctx)?;
            match op {
                MirUnaryOp::Neg => Ok(quote! { (-#inner) }),
                MirUnaryOp::Not => Ok(quote! { (!#inner) }),
            }
        }
        MirExprKind::Call { callee, args } => emit_call(callee, args, ctx),
    }
}

fn emit_call(callee: &str, args: &[MirExpr], ctx: &FunctionCtx<'_>) -> Result<TokenStream> {
    let rendered_args = args
        .iter()
        .map(|arg| emit_expr(arg, ctx))
        .collect::<Result<Vec<_>>>()?;
    let str_ref = |index: usize, ctx: &FunctionCtx<'_>| emit_str_ref(&args[index], ctx);

    macro_rules! a {
        ($index:expr) => {
            rendered_args[$index].clone()
        };
    }

    match callee {
        "print" => {
            let value = a!(0);
            if matches!(args[0].ty, Type::Array(_)) {
                Ok(quote! {{ println!("{:?}", #value); () }})
            } else {
                Ok(quote! {{ println!("{}", #value); () }})
            }
        }
        "read_text" => { let path = str_ref(0, ctx)?; Ok(quote! { __lion_read_text(#path) }) }
        "write_text" => { let path = str_ref(0, ctx)?; let contents = str_ref(1, ctx)?; Ok(quote! { __lion_write_text(#path, #contents) }) }
        "append_text" => { let path = str_ref(0, ctx)?; let contents = str_ref(1, ctx)?; Ok(quote! { __lion_append_text(#path, #contents) }) }
        "file_exists" => { let path = str_ref(0, ctx)?; Ok(quote! { __lion_file_exists(#path) }) }
        "delete_file" => { let path = str_ref(0, ctx)?; Ok(quote! { __lion_delete_file(#path) }) }
        "http_get" => { let url = str_ref(0, ctx)?; Ok(quote! { __lion_http_get(#url) }) }
        "http_post" => { let url = str_ref(0, ctx)?; let body = str_ref(1, ctx)?; Ok(quote! { __lion_http_post(#url, #body) }) }
        "json_get" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_json_get(#text, #key) }) }
        "http_get_json" => { let url = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_http_get_json(#url, #key) }) }
        "http_put" => { let url = str_ref(0, ctx)?; let body = str_ref(1, ctx)?; Ok(quote! { __lion_http_put(#url, #body) }) }
        "http_delete" => { let url = str_ref(0, ctx)?; Ok(quote! { __lion_http_delete(#url) }) }
        "http_get_status" => { let url = str_ref(0, ctx)?; Ok(quote! { __lion_http_get_status(#url) }) }
        "http_post_json" => { let url = str_ref(0, ctx)?; let body = str_ref(1, ctx)?; Ok(quote! { __lion_http_post_json(#url, #body) }) }
        "http_put_json" => { let url = str_ref(0, ctx)?; let body = str_ref(1, ctx)?; Ok(quote! { __lion_http_put_json(#url, #body) }) }
        "http_patch" => { let url = str_ref(0, ctx)?; let body = str_ref(1, ctx)?; Ok(quote! { __lion_http_patch(#url, #body) }) }
        "http_get_json_path" => { let url = str_ref(0, ctx)?; let path = str_ref(1, ctx)?; Ok(quote! { __lion_http_get_json_path(#url, #path) }) }
        "json_get_int" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_json_get_int(#text, #key) }) }
        "json_get_bool" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_json_get_bool(#text, #key) }) }
        "json_array_len" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_json_array_len(#text, #key) }) }
        "json_array_item" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; let index = a!(2); Ok(quote! { __lion_json_array_item(#text, #key, #index) }) }
        "json_keys" => { let text = str_ref(0, ctx)?; let index = a!(1); Ok(quote! { __lion_json_keys(#text, #index) }) }
        "json_has_key" => { let text = str_ref(0, ctx)?; let key = str_ref(1, ctx)?; Ok(quote! { __lion_json_has_key(#text, #key) }) }
        "json_str" => { let key = str_ref(0, ctx)?; let value = str_ref(1, ctx)?; Ok(quote! { __lion_json_str(#key, #value) }) }
        "json_int_val" => { let key = str_ref(0, ctx)?; let value = a!(1); Ok(quote! { __lion_json_int_val(#key, #value) }) }
        "json_merge" => { let left = str_ref(0, ctx)?; let right = str_ref(1, ctx)?; Ok(quote! { __lion_json_merge(#left, #right) }) }
        "json_pretty" => { let text = str_ref(0, ctx)?; Ok(quote! { __lion_json_pretty(#text) }) }
        "json_path" => { let text = str_ref(0, ctx)?; let path = str_ref(1, ctx)?; Ok(quote! { __lion_json_path(#text, #path) }) }
        "json_path_int" => { let text = str_ref(0, ctx)?; let path = str_ref(1, ctx)?; Ok(quote! { __lion_json_path_int(#text, #path) }) }
        "json_path_bool" => { let text = str_ref(0, ctx)?; let path = str_ref(1, ctx)?; Ok(quote! { __lion_json_path_bool(#text, #path) }) }
        "server_bind" => { let host = str_ref(0, ctx)?; let port = a!(1); Ok(quote! { __lion_server_bind(#host, #port) }) }
        "server_next" => Ok(quote! { __lion_server_next() }),
        "server_path" => Ok(quote! { __lion_server_path() }),
        "server_method" => Ok(quote! { __lion_server_method() }),
        "server_body" => Ok(quote! { __lion_server_body() }),
        "server_header" => { let name = str_ref(0, ctx)?; Ok(quote! { __lion_server_header(#name) }) }
        "server_reply" => { let status = a!(0); let body = str_ref(1, ctx)?; Ok(quote! { __lion_server_reply(#status, #body) }) }
        "server_reply_json" => { let status = a!(0); let body = str_ref(1, ctx)?; Ok(quote! { __lion_server_reply_json(#status, #body) }) }
        "server_reply_html" => { let status = a!(0); let body = str_ref(1, ctx)?; Ok(quote! { __lion_server_reply_html(#status, #body) }) }
        "server_reply_with_type" => { let status = a!(0); let kind = str_ref(1, ctx)?; let body = str_ref(2, ctx)?; Ok(quote! { __lion_server_reply_with_type(#status, #kind, #body) }) }
        "server_query" => { let name = str_ref(0, ctx)?; Ok(quote! { __lion_server_query(#name) }) }
        "db_open" => { let path = str_ref(0, ctx)?; Ok(quote! { __lion_db_open(#path) }) }
        "db_close" => Ok(quote! { __lion_db_close() }),
        "db_exec" => { let sql = str_ref(0, ctx)?; Ok(quote! { __lion_db_exec(#sql) }) }
        "db_exec_param" => { let sql = str_ref(0, ctx)?; let param = str_ref(1, ctx)?; Ok(quote! { __lion_db_exec_param(#sql, #param) }) }
        "db_exec_int_param" => { let sql = str_ref(0, ctx)?; let param = a!(1); Ok(quote! { __lion_db_exec_int_param(#sql, #param) }) }
        "db_query_str" => { let sql = str_ref(0, ctx)?; Ok(quote! { __lion_db_query_str(#sql) }) }
        "db_query_int" => { let sql = str_ref(0, ctx)?; Ok(quote! { __lion_db_query_int(#sql) }) }
        "db_query_param" => { let sql = str_ref(0, ctx)?; let param = str_ref(1, ctx)?; Ok(quote! { __lion_db_query_param(#sql, #param) }) }
        "db_query_int_param" => { let sql = str_ref(0, ctx)?; let param = str_ref(1, ctx)?; Ok(quote! { __lion_db_query_int_param(#sql, #param) }) }
        "db_query_json" => { let sql = str_ref(0, ctx)?; Ok(quote! { __lion_db_query_json(#sql) }) }
        "db_rows" => { let sql = str_ref(0, ctx)?; Ok(quote! { __lion_db_rows(#sql) }) }
        "db_last_insert_id" => Ok(quote! { __lion_db_last_insert_id() }),
        "db_changes" => Ok(quote! { __lion_db_changes() }),
        "len" => { let value = a!(0); Ok(quote! { (#value.len() as i64) }) }
        "concat" => { let left = a!(0); let right = a!(1); Ok(quote! { format!("{}{}", #left, #right) }) }
        "trim" => { let value = a!(0); Ok(quote! { #value.trim().to_string() }) }
        "upper" => { let value = a!(0); Ok(quote! { #value.to_uppercase() }) }
        "lower" => { let value = a!(0); Ok(quote! { #value.to_lowercase() }) }
        "contains" => { let value = a!(0); let needle = str_ref(1, ctx)?; Ok(quote! { #value.contains(#needle) }) }
        "starts_with" => { let value = a!(0); let prefix = str_ref(1, ctx)?; Ok(quote! { #value.starts_with(#prefix) }) }
        "ends_with" => { let value = a!(0); let suffix = str_ref(1, ctx)?; Ok(quote! { #value.ends_with(#suffix) }) }
        "replace" => { let value = a!(0); let from = str_ref(1, ctx)?; let to = str_ref(2, ctx)?; Ok(quote! { #value.replace(#from, #to) }) }
        "split_first" => { let value = a!(0); let d = str_ref(1, ctx)?; Ok(quote! { #value.split_once(#d).map(|(l, _)| l.to_string()).unwrap_or_default() }) }
        "split_last" => { let value = a!(0); let d = str_ref(1, ctx)?; Ok(quote! {{ let __t = #value; let __d = #d; __t.rsplit_once(__d).map(|(_, r)| r.to_string()).unwrap_or_default() }}) }
        "substr" => { let s = a!(0); let a = a!(1); let b = a!(2); Ok(quote! {{ let __s = #s; let __a = #a as usize; let __b = #b as usize; __s.chars().skip(__a).take(__b - __a).collect::<String>() }}) }
        "repeat" => { let value = a!(0); let count = a!(1); Ok(quote! { #value.repeat(#count as usize) }) }
        "pad_left" => { let value = a!(0); let width = a!(1); let fill = a!(2); Ok(quote! {{ let __fill = #fill; let __width = #width as usize; let __value = #value; if __value.len() >= __width { __value } else { format!("{}{}", __fill.repeat(__width - __value.len()), __value) } }}) }
        "pad_right" => { let value = a!(0); let width = a!(1); let fill = a!(2); Ok(quote! {{ let __fill = #fill; let __width = #width as usize; let __value = #value; if __value.len() >= __width { __value } else { format!("{}{}", __value, __fill.repeat(__width - __value.len())) } }}) }
        "char_at" => { let value = a!(0); let index = a!(1); Ok(quote! { #value.chars().nth(#index as usize).map(|ch| ch.to_string()).unwrap_or_default() }) }
        "index_of" => { let value = a!(0); let needle = str_ref(1, ctx)?; Ok(quote! { #value.find(#needle).map(|index| index as i64).unwrap_or(-1) }) }
        "count_substr" => { let haystack = a!(0); let needle = str_ref(1, ctx)?; Ok(quote! {{ let __h = #haystack; let __n = #needle; if __n.is_empty() { 0i64 } else { __h.matches(__n).count() as i64 } }}) }
        "to_string" => { let value = a!(0); match args[0].ty { Type::String => Ok(quote! { #value }), Type::Array(_) => Ok(quote! { format!("{:?}", #value) }), _ => Ok(quote! { #value.to_string() }) } }
        "to_int" => { let value = a!(0); if args[0].ty == Type::Integer { Ok(quote! { #value }) } else { Ok(quote! { #value.parse::<i64>().expect("Lion to_int failed") }) } }
        "to_bool" => { let value = a!(0); Ok(quote! { #value.parse::<bool>().expect("Lion to_bool failed") }) }
        "abs" => { let value = a!(0); Ok(quote! { #value.abs() }) }
        "max" => { let left = a!(0); let right = a!(1); Ok(quote! { #left.max(#right) }) }
        "min" => { let left = a!(0); let right = a!(1); Ok(quote! { #left.min(#right) }) }
        "pow" => { let base = a!(0); let exp = a!(1); Ok(quote! { ((#base) as i64).pow((#exp) as u32) }) }
        "clamp" => { let value = a!(0); let min = a!(1); let max = a!(2); Ok(quote! { #value.clamp(#min, #max) }) }
        "env_get" => { let name = str_ref(0, ctx)?; Ok(quote! { __lion_env_get(#name) }) }
        "env_set" => { let name = str_ref(0, ctx)?; let value = str_ref(1, ctx)?; Ok(quote! { __lion_env_set(#name, #value) }) }
        "input" => Ok(quote! { __lion_input() }),
        "input_prompt" => { let prompt = str_ref(0, ctx)?; Ok(quote! { __lion_input_prompt(#prompt) }) }
        "exit" => { let code = a!(0); Ok(quote! { std::process::exit(#code as i32) }) }
        "args_get" => { let index = a!(0); Ok(quote! { __lion_args_get(#index) }) }
        "args_len" => Ok(quote! { __lion_args_len() }),
        "time_now" => Ok(quote! { __lion_time_now() }),
        "time_sleep" => { let ms = a!(0); Ok(quote! { __lion_time_sleep(#ms) }) }
        "time_format" => { let secs = a!(0); Ok(quote! { __lion_time_format(#secs) }) }
        "random_int" => { let min = a!(0); let max = a!(1); Ok(quote! { __lion_random_int(#min, #max) }) }
        "int_array" => Ok(quote! { Vec::<i64>::new() }),
        "str_array" => Ok(quote! { Vec::<String>::new() }),
        "bool_array" => Ok(quote! { Vec::<bool>::new() }),
        "push" => { let target = emit_mut_target(&args[0])?; let value = a!(1); Ok(quote! { #target.push(#value) }) }
        "pop" => { let target = emit_mut_target(&args[0])?; Ok(quote! { #target.pop().unwrap_or_default() }) }
        "range" => Err(CodegenError::Message("range() may only appear as a for-loop iterator".to_string())),
        _ => {
            let callee_ident = rust_user_fn_ident(callee);
            let args = args
                .iter()
                .map(|arg| emit_call_arg(arg, ctx))
                .collect::<Result<Vec<_>>>()?;
            Ok(quote! { #callee_ident(#(#args),*) })
        }
    }
}

fn emit_mut_target(expr: &MirExpr) -> Result<Ident> {
    match &expr.kind {
        MirExprKind::Ident(name) => Ok(rust_user_ident(name)),
        _ => Err(CodegenError::Message(
            "mutating array builtins require a variable name as the first argument".to_string(),
        )),
    }
}

fn emit_call_arg(expr: &MirExpr, ctx: &FunctionCtx<'_>) -> Result<TokenStream> {
    let rendered = emit_expr(expr, ctx)?;
    match expr.ty {
        Type::Array(_) => Ok(quote! { (#rendered).clone() }),
        _ => Ok(rendered),
    }
}

fn emit_str_ref(expr: &MirExpr, ctx: &FunctionCtx<'_>) -> Result<TokenStream> {
    match &expr.kind {
        MirExprKind::String(value) => {
            let literal = Literal::string(value);
            Ok(quote! { #literal })
        }
        _ => {
            let rendered = emit_expr(expr, ctx)?;
            match expr.ty {
                Type::String => Ok(quote! { (#rendered).as_str() }),
                _ => Ok(quote! { &(#rendered) }),
            }
        }
    }
}

fn rust_user_ident(name: &str) -> Ident {
    format_ident!("__lion_user_{name}")
}

pub fn rust_user_fn_ident(name: &str) -> Ident {
    rust_user_ident(name)
}

fn rust_type_tokens(ty: &Type) -> TokenStream {
    match ty {
        Type::String => quote! { String },
        Type::Integer => quote! { i64 },
        Type::Bool => quote! { bool },
        Type::Array(item) => {
            let item = rust_type_tokens(item);
            quote! { Vec<#item> }
        }
        Type::Unit => quote! { () },
    }
}
