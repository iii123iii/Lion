mod error;
mod output;

pub use error::{CodegenError, Result};
pub use output::{EmitOutput, GeneratedRustFile};

use std::collections::HashMap;

use lion_ast::{BinOp, UnaryOp};
use lion_hir::{BindingId, FnId};
use lion_types::{
    Builtin, Type, TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind,
};

#[derive(Debug, Clone)]
struct BindingInfo {
    id: BindingId,
    name: String,
    ty: Type,
}

#[derive(Debug, Clone, Default)]
struct FunctionCtx {
    bindings: HashMap<BindingId, BindingInfo>,
}

#[derive(Debug, Clone, Default)]
struct ModuleCtx {
    function_names: HashMap<FnId, String>,
}

#[derive(Debug, Clone, Default)]
struct EmitHints {
    current_expr_uses: HashMap<BindingId, usize>,
    future_stmt_uses: HashMap<BindingId, usize>,
    allow_last_use_move: bool,
}

pub fn emit_crate(module: &TypedModule) -> Result<EmitOutput> {
    Ok(EmitOutput {
        crate_files: vec![
            GeneratedRustFile {
                relative_path: "src/main.rs".to_string(),
                source: emit_main_file(),
            },
            GeneratedRustFile {
                relative_path: "src/user_code.rs".to_string(),
                source: emit_user_code_file(module),
            },
        ],
        crate_root: "src/main.rs".to_string(),
        needs_lion_runtime: true,
        needs_ureq: false,
        needs_serde_json: false,
        needs_rusqlite: false,
    })
}

fn emit_main_file() -> String {
    [
        "mod user_code;",
        "",
        "fn main() {",
        "    user_code::__lion_user_main();",
        "}",
        "",
    ]
    .join("\n")
}

fn emit_user_code_file(module: &TypedModule) -> String {
    let module_ctx = ModuleCtx {
        function_names: module
            .functions
            .iter()
            .map(|function| (function.id, rust_fn_name(&function.name)))
            .collect(),
    };
    let mut out = String::new();
    out.push_str("use lion_runtime::*;\n\n");
    for function in &module.functions {
        out.push_str(&emit_function(function, &module_ctx));
        out.push('\n');
    }
    out
}

fn emit_function(function: &TypedFunction, module_ctx: &ModuleCtx) -> String {
    let mut ctx = FunctionCtx::default();
    let params = function
        .params
        .iter()
        .map(|param| {
            let name = rust_ident(&param.name);
            ctx.bindings.insert(
                param.binding,
                BindingInfo {
                    id: param.binding,
                    name: name.clone(),
                    ty: param.ty.clone(),
                },
            );
            format!("{name}: {}", rust_type(&param.ty))
        })
        .collect::<Vec<_>>()
        .join(", ");

    let mut out = String::new();
    if function.name == "main" {
        out.push_str("pub(crate) fn __lion_user_main() {\n");
    } else {
        out.push_str(&format!(
            "pub(crate) fn {}({}) -> {} {{\n",
            module_ctx.function_names[&function.id],
            params,
            rust_type(&function.return_type)
        ));
    }

    emit_block(&function.body, function, module_ctx, &mut ctx, 1, &mut out);
    out.push_str("}\n");
    out
}

fn emit_block(
    body: &[TypedStmt],
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &mut FunctionCtx,
    indent: usize,
    out: &mut String,
) {
    let stmt_uses = body.iter().map(count_stmt_uses).collect::<Vec<_>>();
    let mut remaining_uses = HashMap::new();
    for counts in &stmt_uses {
        merge_counts(&mut remaining_uses, counts);
    }

    for (stmt, stmt_counts) in body.iter().zip(stmt_uses.iter()) {
        subtract_counts(&mut remaining_uses, stmt_counts);
        emit_stmt(
            stmt,
            function,
            module_ctx,
            ctx,
            indent,
            out,
            &remaining_uses,
        );
    }
}

fn emit_stmt(
    stmt: &TypedStmt,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &mut FunctionCtx,
    indent: usize,
    out: &mut String,
    future_stmt_uses: &HashMap<BindingId, usize>,
) {
    match &stmt.kind {
        TypedStmtKind::Let {
            binding,
            name,
            mutable,
            ty,
            value,
        } => {
            let hints = simple_expr_hints(value, future_stmt_uses);
            let rust_name = rust_ident(name);
            line(
                out,
                indent,
                &format!(
                    "let {}{} = {};",
                    if *mutable { "mut " } else { "" },
                    rust_name,
                    emit_owned_expr(value, function, module_ctx, ctx, &hints)
                ),
            );
            ctx.bindings.insert(
                *binding,
                BindingInfo {
                    id: *binding,
                    name: rust_name,
                    ty: ty.clone(),
                },
            );
        }
        TypedStmtKind::Assign { binding, value } => {
            let hints = simple_expr_hints(value, future_stmt_uses);
            let binding = ctx
                .bindings
                .get(binding)
                .unwrap_or_else(|| panic!("missing binding {:?}", binding));
            line(
                out,
                indent,
                &format!(
                    "{} = {};",
                    binding.name,
                    emit_owned_expr(value, function, module_ctx, ctx, &hints)
                ),
            );
        }
        TypedStmtKind::Print(expr) => {
            let hints = simple_expr_hints(expr, future_stmt_uses);
            line(
                out,
                indent,
                &emit_print_stmt(expr, function, module_ctx, ctx, &hints),
            )
        }
        TypedStmtKind::Return(None) => line(out, indent, "return;"),
        TypedStmtKind::Return(Some(expr)) => {
            let hints = return_expr_hints(expr);
            if function.name == "main" || function.return_type == Type::Unit {
                line(
                    out,
                    indent,
                    &format!(
                        "let _ = {};",
                        emit_owned_expr(expr, function, module_ctx, ctx, &hints)
                    ),
                );
                line(out, indent, "return;");
            } else {
                line(
                    out,
                    indent,
                    &format!(
                        "return {};",
                        emit_owned_expr(expr, function, module_ctx, ctx, &hints)
                    ),
                );
            }
        }
        TypedStmtKind::Expr(expr) => {
            let hints = simple_expr_hints(expr, future_stmt_uses);
            line(
                out,
                indent,
                &format!(
                    "{};",
                    emit_owned_expr(expr, function, module_ctx, ctx, &hints)
                ),
            );
        }
        TypedStmtKind::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            let no_hints = EmitHints::default();
            line(
                out,
                indent,
                &format!(
                    "if {} {{",
                    emit_owned_expr(condition, function, module_ctx, ctx, &no_hints)
                ),
            );
            let mut then_ctx = ctx.clone();
            emit_block(
                then_body,
                function,
                module_ctx,
                &mut then_ctx,
                indent + 1,
                out,
            );
            line(out, indent, "}");

            for (elif_cond, elif_body) in elif_branches {
                let no_hints = EmitHints::default();
                line(
                    out,
                    indent,
                    &format!(
                        "else if {} {{",
                        emit_owned_expr(elif_cond, function, module_ctx, ctx, &no_hints)
                    ),
                );
                let mut elif_ctx = ctx.clone();
                emit_block(
                    elif_body,
                    function,
                    module_ctx,
                    &mut elif_ctx,
                    indent + 1,
                    out,
                );
                line(out, indent, "}");
            }

            if let Some(else_body) = else_body {
                line(out, indent, "else {");
                let mut else_ctx = ctx.clone();
                emit_block(
                    else_body,
                    function,
                    module_ctx,
                    &mut else_ctx,
                    indent + 1,
                    out,
                );
                line(out, indent, "}");
            }
        }
        TypedStmtKind::While { condition, body } => {
            let no_hints = EmitHints::default();
            line(
                out,
                indent,
                &format!(
                    "while {} {{",
                    emit_owned_expr(condition, function, module_ctx, ctx, &no_hints)
                ),
            );
            let mut loop_ctx = ctx.clone();
            emit_block(body, function, module_ctx, &mut loop_ctx, indent + 1, out);
            line(out, indent, "}");
        }
        TypedStmtKind::For {
            binding,
            name,
            item_ty,
            iter,
            body,
        } => {
            let no_hints = EmitHints::default();
            line(
                out,
                indent,
                &format!(
                    "for {} in {} {{",
                    rust_ident(name),
                    emit_for_iter(iter, function, module_ctx, ctx, &no_hints)
                ),
            );
            let mut loop_ctx = ctx.clone();
            loop_ctx.bindings.insert(
                *binding,
                BindingInfo {
                    id: *binding,
                    name: rust_ident(name),
                    ty: item_ty.clone(),
                },
            );
            emit_block(body, function, module_ctx, &mut loop_ctx, indent + 1, out);
            line(out, indent, "}");
        }
        TypedStmtKind::Break => line(out, indent, "break;"),
        TypedStmtKind::Continue => line(out, indent, "continue;"),
    }
}

fn emit_print_stmt(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    if matches!(&expr.ty, Type::Array(_)) {
        let rendered = emit_collection_expr(expr, function, module_ctx, ctx, hints);
        format!("println!(\"{{:?}}\", {rendered});")
    } else {
        let rendered = emit_owned_expr(expr, function, module_ctx, ctx, hints);
        format!("println!(\"{{}}\", {rendered});")
    }
}

fn emit_for_iter(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    if let TypedExprKind::BuiltinCall {
        builtin: Builtin::Range,
        args,
    } = &expr.kind
    {
        return match args.as_slice() {
            [end] => format!(
                "0..({})",
                emit_owned_expr(end, function, module_ctx, ctx, hints)
            ),
            [start, end] => format!(
                "({})..({})",
                emit_owned_expr(start, function, module_ctx, ctx, hints),
                emit_owned_expr(end, function, module_ctx, ctx, hints)
            ),
            _ => unreachable!("range arity checked during typing"),
        };
    }

    let rendered = emit_collection_expr(expr, function, module_ctx, ctx, hints);
    match &expr.ty {
        Type::Array(item) if is_copy_type(item) => format!("({rendered}).iter().copied()"),
        Type::Array(_) => format!("({rendered}).iter().cloned()"),
        other => panic!("unsupported for iterator type: {other:?}"),
    }
}

fn emit_owned_expr(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    match &expr.kind {
        TypedExprKind::String(value) => format!("{:?}.to_string()", value),
        TypedExprKind::Integer(value) => value.to_string(),
        TypedExprKind::Bool(value) => value.to_string(),
        TypedExprKind::Array(items) => format!(
            "vec![{}]",
            items
                .iter()
                .map(|item| emit_owned_expr(item, function, module_ctx, ctx, hints))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::Binding(binding) => emit_binding_expr(*binding, ctx, hints),
        TypedExprKind::UserCall { callee, args } => format!(
            "{}({})",
            module_ctx.function_names[callee],
            args.iter()
                .map(|arg| emit_owned_expr(arg, function, module_ctx, ctx, hints))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::BuiltinCall { builtin, args } => {
            emit_builtin_call(*builtin, args, function, module_ctx, ctx, hints)
        }
        TypedExprKind::Index { target, index } => {
            emit_index_expr(target, index, function, module_ctx, ctx, hints)
        }
        TypedExprKind::BinOp { op, left, right } => {
            emit_binop_expr(op, left, right, function, module_ctx, ctx, hints)
        }
        TypedExprKind::UnaryOp { op, expr } => {
            let inner = emit_owned_expr(expr, function, module_ctx, ctx, hints);
            match op {
                UnaryOp::Neg => format!("(-({inner}))"),
                UnaryOp::Not => format!("(!({inner}))"),
            }
        }
    }
}
fn emit_binding_expr(binding: BindingId, ctx: &FunctionCtx, hints: &EmitHints) -> String {
    let binding = ctx
        .bindings
        .get(&binding)
        .unwrap_or_else(|| panic!("missing binding {:?}", binding));
    if is_copy_type(&binding.ty) {
        binding.name.clone()
    } else if can_move_binding(binding, hints) {
        binding.name.clone()
    } else {
        format!("{}.clone()", binding.name)
    }
}

fn emit_place_expr(expr: &TypedExpr, ctx: &FunctionCtx) -> String {
    match &expr.kind {
        TypedExprKind::Binding(binding) => ctx
            .bindings
            .get(binding)
            .unwrap_or_else(|| panic!("missing binding {:?}", binding))
            .name
            .clone(),
        other => panic!("expected place expression, got {other:?}"),
    }
}

fn emit_ref_expr(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    match &expr.kind {
        TypedExprKind::Binding(binding) => format!(
            "&{}",
            ctx.bindings
                .get(binding)
                .unwrap_or_else(|| panic!("missing binding {:?}", binding))
                .name
        ),
        _ => format!(
            "&({})",
            emit_owned_expr(expr, function, module_ctx, ctx, hints)
        ),
    }
}

fn emit_str_ref_expr(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    match &expr.kind {
        TypedExprKind::String(value) => format!("{:?}", value),
        TypedExprKind::Binding(binding) => {
            let binding = ctx
                .bindings
                .get(binding)
                .unwrap_or_else(|| panic!("missing binding {:?}", binding));
            match binding.ty {
                Type::String => format!("{}.as_str()", binding.name),
                _ => format!("&{}", binding.name),
            }
        }
        _ => format!(
            "&({})",
            emit_owned_expr(expr, function, module_ctx, ctx, hints)
        ),
    }
}

fn emit_collection_expr(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    match &expr.kind {
        TypedExprKind::Binding(binding) => ctx
            .bindings
            .get(binding)
            .unwrap_or_else(|| panic!("missing binding {:?}", binding))
            .name
            .clone(),
        _ => emit_owned_expr(expr, function, module_ctx, ctx, hints),
    }
}

fn emit_index_expr(
    target: &TypedExpr,
    index: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    let target_expr = emit_collection_expr(target, function, module_ctx, ctx, hints);
    let index = emit_owned_expr(index, function, module_ctx, ctx, hints);
    if is_copy_type(target_item_type_from_expr(target)) {
        format!("({target_expr})[{index} as usize]")
    } else {
        format!("({target_expr})[{index} as usize].clone()")
    }
}

fn target_item_type_from_expr(target: &TypedExpr) -> &Type {
    match &target.ty {
        Type::Array(item) => item,
        other => panic!("cannot index non-array type {other:?}"),
    }
}

fn emit_binop_expr(
    op: &BinOp,
    left: &TypedExpr,
    right: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    if let Some(expr) = emit_is_empty_cmp(op, left, right, function, module_ctx, ctx, hints) {
        return expr;
    }

    if matches!(op, BinOp::Add) && left.ty == Type::String {
        let parts = concat_parts(left, function, module_ctx, ctx, hints)
            .into_iter()
            .chain(concat_parts(right, function, module_ctx, ctx, hints))
            .collect::<Vec<_>>();
        if parts.len() > 2 {
            return format!("concat_many(&[{}])", parts.join(", "));
        }
        return format!(
            "concat({}, {})",
            emit_str_ref_expr(left, function, module_ctx, ctx, hints),
            emit_str_ref_expr(right, function, module_ctx, ctx, hints)
        );
    }

    let left = emit_owned_expr(left, function, module_ctx, ctx, hints);
    let right = emit_owned_expr(right, function, module_ctx, ctx, hints);
    match op {
        BinOp::Add => format!("({left} + {right})"),
        BinOp::Sub => format!("({left} - {right})"),
        BinOp::Mul => format!("({left} * {right})"),
        BinOp::Div => format!("({left} / {right})"),
        BinOp::Mod => format!("({left} % {right})"),
        BinOp::Eq => format!("({left} == {right})"),
        BinOp::NotEq => format!("({left} != {right})"),
        BinOp::Lt => format!("({left} < {right})"),
        BinOp::Gt => format!("({left} > {right})"),
        BinOp::LtEq => format!("({left} <= {right})"),
        BinOp::GtEq => format!("({left} >= {right})"),
        BinOp::And => format!("({left} && {right})"),
        BinOp::Or => format!("({left} || {right})"),
    }
}

fn emit_is_empty_cmp(
    op: &BinOp,
    left: &TypedExpr,
    right: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> Option<String> {
    match (op, &left.kind, &right.kind) {
        (
            BinOp::Eq | BinOp::NotEq,
            TypedExprKind::BuiltinCall {
                builtin: Builtin::Len,
                args,
            },
            TypedExprKind::Integer(0),
        ) if args.len() == 1 => {
            let expr = format!(
                "({}).is_empty()",
                emit_collection_expr(&args[0], function, module_ctx, ctx, hints)
            );
            Some(if matches!(op, BinOp::Eq) {
                expr
            } else {
                format!("!{expr}")
            })
        }
        (
            BinOp::Eq | BinOp::NotEq,
            TypedExprKind::Integer(0),
            TypedExprKind::BuiltinCall {
                builtin: Builtin::Len,
                args,
            },
        ) if args.len() == 1 => {
            let expr = format!(
                "({}).is_empty()",
                emit_collection_expr(&args[0], function, module_ctx, ctx, hints)
            );
            Some(if matches!(op, BinOp::Eq) {
                expr
            } else {
                format!("!{expr}")
            })
        }
        _ => None,
    }
}

fn concat_parts(
    expr: &TypedExpr,
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> Vec<String> {
    match &expr.kind {
        TypedExprKind::BinOp {
            op: BinOp::Add,
            left,
            right,
        } if expr.ty == Type::String => {
            let mut parts = concat_parts(left, function, module_ctx, ctx, hints);
            parts.extend(concat_parts(right, function, module_ctx, ctx, hints));
            parts
        }
        _ => vec![emit_str_ref_expr(expr, function, module_ctx, ctx, hints)],
    }
}

fn emit_builtin_call(
    builtin: Builtin,
    args: &[TypedExpr],
    function: &TypedFunction,
    module_ctx: &ModuleCtx,
    ctx: &FunctionCtx,
    hints: &EmitHints,
) -> String {
    let a = |index: usize| emit_owned_expr(&args[index], function, module_ctx, ctx, hints);
    let s = |index: usize| emit_str_ref_expr(&args[index], function, module_ctx, ctx, hints);
    let r = |index: usize| emit_ref_expr(&args[index], function, module_ctx, ctx, hints);

    match builtin {
        Builtin::Print => {
            let value = a(0);
            if matches!(args[0].ty, Type::Array(_)) {
                format!("{{ println!(\"{{:?}}\", {value}); }}")
            } else {
                format!("{{ println!(\"{{}}\", {value}); }}")
            }
        }
        Builtin::ReadText => format!("read_text({})", s(0)),
        Builtin::WriteText => format!("{{ write_text({}, {}); }}", s(0), s(1)),
        Builtin::AppendText => format!("{{ append_text({}, {}); }}", s(0), s(1)),
        Builtin::FileExists => format!("file_exists({})", s(0)),
        Builtin::DeleteFile => format!("{{ delete_file({}); }}", s(0)),
        Builtin::HttpGet => format!("http_get({})", s(0)),
        Builtin::HttpPost => format!("http_post({}, {})", s(0), s(1)),
        Builtin::HttpPut => format!("http_put({}, {})", s(0), s(1)),
        Builtin::HttpDelete => format!("http_delete({})", s(0)),
        Builtin::HttpGetStatus => format!("http_get_status({})", s(0)),
        Builtin::HttpPostJson => format!("http_post_json({}, {})", s(0), s(1)),
        Builtin::HttpPutJson => format!("http_put_json({}, {})", s(0), s(1)),
        Builtin::HttpPatch => format!("http_patch({}, {})", s(0), s(1)),
        Builtin::HttpGetJson => format!("http_get_json({}, {})", s(0), s(1)),
        Builtin::HttpGetJsonPath => format!("http_get_json_path({}, {})", s(0), s(1)),
        Builtin::JsonGet => format!("json_get({}, {})", s(0), s(1)),
        Builtin::JsonGetInt => format!("json_get_int({}, {})", s(0), s(1)),
        Builtin::JsonGetBool => format!("json_get_bool({}, {})", s(0), s(1)),
        Builtin::JsonArrayLen => format!("json_array_len({}, {})", s(0), s(1)),
        Builtin::JsonArrayItem => format!("json_array_item({}, {}, {})", s(0), s(1), a(2)),
        Builtin::JsonKeys => format!("json_keys({}, {})", s(0), a(1)),
        Builtin::JsonHasKey => format!("json_has_key({}, {})", s(0), s(1)),
        Builtin::JsonStr => format!("json_str({}, {})", s(0), s(1)),
        Builtin::JsonIntVal => format!("json_int_val({}, {})", s(0), a(1)),
        Builtin::JsonMerge => format!("json_merge({}, {})", s(0), s(1)),
        Builtin::JsonPretty => format!("json_pretty({})", s(0)),
        Builtin::JsonPath => format!("json_path({}, {})", s(0), s(1)),
        Builtin::JsonPathInt => format!("json_path_int({}, {})", s(0), s(1)),
        Builtin::JsonPathBool => format!("json_path_bool({}, {})", s(0), s(1)),
        Builtin::ServerBind => format!("server_bind({}, {})", s(0), a(1)),
        Builtin::ServerNext => "server_next_global()".to_string(),
        Builtin::ServerPath => "server_path_global()".to_string(),
        Builtin::ServerMethod => "server_method_global()".to_string(),
        Builtin::ServerBody => "server_body_global()".to_string(),
        Builtin::ServerHeader => format!("server_header_global({})", s(0)),
        Builtin::ServerReply => format!("{{ server_reply_global({}, {}); }}", a(0), s(1)),
        Builtin::ServerReplyJson => {
            format!("{{ server_reply_json_global({}, {}); }}", a(0), s(1))
        }
        Builtin::ServerReplyHtml => {
            format!("{{ server_reply_html_global({}, {}); }}", a(0), s(1))
        }
        Builtin::ServerReplyWithType => format!(
            "{{ server_reply_with_type_global({}, {}, {}); }}",
            a(0),
            s(1),
            s(2)
        ),
        Builtin::ServerQuery => format!("server_query_global({})", s(0)),
        Builtin::DbOpen => format!("db_open({})", s(0)),
        Builtin::DbClose => "{ db_close_global(); }".to_string(),
        Builtin::DbExec => format!("{{ db_exec_global({}); }}", s(0)),
        Builtin::DbExecParam => format!("{{ db_exec_param_global({}, {}); }}", s(0), s(1)),
        Builtin::DbExecIntParam => {
            format!("{{ db_exec_int_param_global({}, {}); }}", s(0), a(1))
        }
        Builtin::DbQueryStr => format!("db_query_str_global({})", s(0)),
        Builtin::DbQueryInt => format!("db_query_int_global({})", s(0)),
        Builtin::DbQueryParam => format!("db_query_param_global({}, {})", s(0), s(1)),
        Builtin::DbQueryIntParam => format!("db_query_int_param_global({}, {})", s(0), s(1)),
        Builtin::DbRows => format!("db_rows_global({})", s(0)),
        Builtin::DbQueryJson => format!("db_query_json_global({})", s(0)),
        Builtin::DbLastInsertId => "db_last_insert_id_global()".to_string(),
        Builtin::DbChanges => "db_changes_global()".to_string(),
        Builtin::Len => format!("len_value({})", r(0)),
        Builtin::Concat => format!("concat({}, {})", s(0), s(1)),
        Builtin::Trim => format!("trim({})", s(0)),
        Builtin::Contains => format!("contains({}, {})", s(0), s(1)),
        Builtin::StartsWith => format!("starts_with({}, {})", s(0), s(1)),
        Builtin::EndsWith => format!("ends_with({}, {})", s(0), s(1)),
        Builtin::Upper => format!("upper({})", s(0)),
        Builtin::Lower => format!("lower({})", s(0)),
        Builtin::Replace => format!("replace({}, {}, {})", s(0), s(1), s(2)),
        Builtin::SplitFirst => format!("split_first({}, {})", s(0), s(1)),
        Builtin::SplitLast => format!("split_last({}, {})", s(0), s(1)),
        Builtin::Substr => format!("substr({}, {}, {})", s(0), a(1), a(2)),
        Builtin::Repeat => format!("repeat({}, {})", s(0), a(1)),
        Builtin::PadLeft => format!("pad_left({}, {}, {})", s(0), a(1), s(2)),
        Builtin::PadRight => format!("pad_right({}, {}, {})", s(0), a(1), s(2)),
        Builtin::CharAt => format!("char_at({}, {})", s(0), a(1)),
        Builtin::IndexOf => format!("index_of({}, {})", s(0), s(1)),
        Builtin::CountSubstr => format!("count_substr({}, {})", s(0), s(1)),
        Builtin::ToString => match args[0].ty {
            Type::String => a(0),
            Type::Array(_) => format!(
                "format!(\"{{:?}}\", {})",
                emit_collection_expr(&args[0], function, module_ctx, ctx, hints)
            ),
            _ => format!("{}.to_string()", a(0)),
        },
        Builtin::ToInt => match args[0].ty {
            Type::Integer => a(0),
            _ => format!("{}.parse::<i64>().unwrap_or(0)", a(0)),
        },
        Builtin::ToBool => format!("{}.parse::<bool>().unwrap_or(false)", a(0)),
        Builtin::Abs => format!("{}.abs()", a(0)),
        Builtin::Max => format!("{}.max({})", a(0), a(1)),
        Builtin::Min => format!("{}.min({})", a(0), a(1)),
        Builtin::Pow => format!("({} as i64).pow({}.max(0) as u32)", a(0), a(1)),
        Builtin::Clamp => format!("{}.clamp({}, {})", a(0), a(1), a(2)),
        Builtin::EnvGet => format!("env_get({})", s(0)),
        Builtin::EnvSet => format!("{{ env_set({}, {}); }}", s(0), s(1)),
        Builtin::Input => "input()".to_string(),
        Builtin::InputPrompt => format!("input_prompt({})", s(0)),
        Builtin::ArgsGet => format!("args_get({})", a(0)),
        Builtin::ArgsLen => "args_len()".to_string(),
        Builtin::TimeNow => "time_now()".to_string(),
        Builtin::TimeSleep => format!("{{ time_sleep({}); }}", a(0)),
        Builtin::TimeFormat => format!("time_format({})", a(0)),
        Builtin::RandomInt => format!("random_int({}, {})", a(0), a(1)),
        Builtin::Range => match args {
            [_end] => format!("(0..{}).collect::<Vec<i64>>()", a(0)),
            [_start, end] => {
                format!(
                    "({}..{}).collect::<Vec<i64>>()",
                    a(0),
                    emit_owned_expr(end, function, module_ctx, ctx, hints)
                )
            }
            _ => unreachable!("range arity checked during typing"),
        },
        Builtin::Exit => format!("exit({})", a(0)),
        Builtin::IntArray => "Vec::<i64>::new()".to_string(),
        Builtin::StrArray => "Vec::<String>::new()".to_string(),
        Builtin::BoolArray => "Vec::<bool>::new()".to_string(),
        Builtin::Push => format!(
            "{{ push(&mut {}, {}); }}",
            emit_place_expr(&args[0], ctx),
            a(1)
        ),
        Builtin::Pop => format!("pop(&mut {})", emit_place_expr(&args[0], ctx)),
    }
}

fn rust_fn_name(name: &str) -> String {
    if name == "main" {
        "__lion_user_main".to_string()
    } else {
        rust_ident(name)
    }
}

fn rust_ident(name: &str) -> String {
    match name {
        "as" | "break" | "const" | "continue" | "crate" | "else" | "enum" | "extern" | "false"
        | "fn" | "for" | "if" | "impl" | "in" | "let" | "loop" | "match" | "mod" | "move"
        | "mut" | "pub" | "ref" | "return" | "self" | "Self" | "static" | "struct" | "super"
        | "trait" | "true" | "type" | "unsafe" | "use" | "where" | "while" | "async" | "await"
        | "dyn" => format!("r#{name}"),
        _ => name.to_string(),
    }
}

fn rust_type(ty: &Type) -> String {
    match ty {
        Type::String => "String".to_string(),
        Type::Integer => "i64".to_string(),
        Type::Bool => "bool".to_string(),
        Type::Server => "LionServer".to_string(),
        Type::Db => "LionDb".to_string(),
        Type::Array(item) => format!("Vec<{}>", rust_type(item)),
        Type::Unit | Type::Error => "()".to_string(),
    }
}

fn is_copy_type(ty: &Type) -> bool {
    matches!(ty, Type::Integer | Type::Bool)
}

fn line(out: &mut String, indent: usize, text: &str) {
    out.push_str(&"    ".repeat(indent));
    out.push_str(text);
    out.push('\n');
}

fn simple_expr_hints(expr: &TypedExpr, future_stmt_uses: &HashMap<BindingId, usize>) -> EmitHints {
    EmitHints {
        current_expr_uses: count_expr_uses(expr),
        future_stmt_uses: future_stmt_uses.clone(),
        allow_last_use_move: true,
    }
}

fn return_expr_hints(expr: &TypedExpr) -> EmitHints {
    EmitHints {
        current_expr_uses: count_expr_uses(expr),
        future_stmt_uses: HashMap::new(),
        allow_last_use_move: true,
    }
}

fn can_move_binding(binding: &BindingInfo, hints: &EmitHints) -> bool {
    hints.allow_last_use_move
        && hints.current_expr_uses.get(&binding.id) == Some(&1)
        && !hints.future_stmt_uses.contains_key(&binding.id)
}

fn merge_counts(into: &mut HashMap<BindingId, usize>, from: &HashMap<BindingId, usize>) {
    for (binding, count) in from {
        *into.entry(*binding).or_insert(0) += count;
    }
}

fn subtract_counts(from: &mut HashMap<BindingId, usize>, counts: &HashMap<BindingId, usize>) {
    for (binding, count) in counts {
        let next = from
            .get(binding)
            .copied()
            .unwrap_or(0)
            .saturating_sub(*count);
        if next == 0 {
            from.remove(binding);
        } else {
            from.insert(*binding, next);
        }
    }
}

fn count_stmt_uses(stmt: &TypedStmt) -> HashMap<BindingId, usize> {
    let mut counts = HashMap::new();
    match &stmt.kind {
        TypedStmtKind::Let { value, .. }
        | TypedStmtKind::Assign { value, .. }
        | TypedStmtKind::Print(value)
        | TypedStmtKind::Expr(value) => merge_counts(&mut counts, &count_expr_uses(value)),
        TypedStmtKind::Return(Some(value)) => merge_counts(&mut counts, &count_expr_uses(value)),
        TypedStmtKind::Return(None) | TypedStmtKind::Break | TypedStmtKind::Continue => {}
        TypedStmtKind::If {
            condition,
            then_body,
            elif_branches,
            else_body,
        } => {
            merge_counts(&mut counts, &count_expr_uses(condition));
            merge_counts(&mut counts, &count_block_uses(then_body));
            for (elif_cond, elif_body) in elif_branches {
                merge_counts(&mut counts, &count_expr_uses(elif_cond));
                merge_counts(&mut counts, &count_block_uses(elif_body));
            }
            if let Some(else_body) = else_body {
                merge_counts(&mut counts, &count_block_uses(else_body));
            }
        }
        TypedStmtKind::While { condition, body } => {
            merge_counts(&mut counts, &count_expr_uses(condition));
            merge_counts(&mut counts, &count_block_uses(body));
        }
        TypedStmtKind::For { iter, body, .. } => {
            merge_counts(&mut counts, &count_expr_uses(iter));
            merge_counts(&mut counts, &count_block_uses(body));
        }
    }
    counts
}

fn count_block_uses(body: &[TypedStmt]) -> HashMap<BindingId, usize> {
    let mut counts = HashMap::new();
    for stmt in body {
        merge_counts(&mut counts, &count_stmt_uses(stmt));
    }
    counts
}

fn count_expr_uses(expr: &TypedExpr) -> HashMap<BindingId, usize> {
    let mut counts = HashMap::new();
    match &expr.kind {
        TypedExprKind::Binding(binding) => {
            counts.insert(*binding, 1);
        }
        TypedExprKind::Array(items) => {
            for item in items {
                merge_counts(&mut counts, &count_expr_uses(item));
            }
        }
        TypedExprKind::UserCall { args, .. } | TypedExprKind::BuiltinCall { args, .. } => {
            for arg in args {
                merge_counts(&mut counts, &count_expr_uses(arg));
            }
        }
        TypedExprKind::Index { target, index } => {
            merge_counts(&mut counts, &count_expr_uses(target));
            merge_counts(&mut counts, &count_expr_uses(index));
        }
        TypedExprKind::BinOp { left, right, .. } => {
            merge_counts(&mut counts, &count_expr_uses(left));
            merge_counts(&mut counts, &count_expr_uses(right));
        }
        TypedExprKind::UnaryOp { expr, .. } => merge_counts(&mut counts, &count_expr_uses(expr)),
        TypedExprKind::String(_) | TypedExprKind::Integer(_) | TypedExprKind::Bool(_) => {}
    }
    counts
}
