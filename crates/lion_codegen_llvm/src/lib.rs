mod error;
mod output;

pub use error::{CodegenError, Result};
pub use output::{EmitOutput, GeneratedRustFile};

use std::collections::HashMap;

use lion_ast::{BinOp, UnaryOp};
use lion_hir::{Builtin, FnId};
use lion_mir::{BasicBlock, LocalId, MirFunction, MirInst, MirLocalKind, MirProgram, MirTerminator};
use lion_types::Type;

enum LocalDef<'a> {
    ConstInt(i64),
    BuiltinLen(LocalId),
    _Inst(&'a MirInst),
}

pub fn emit_crate(program: &MirProgram) -> Result<EmitOutput> {
    Ok(EmitOutput {
        crate_files: vec![
            GeneratedRustFile {
                relative_path: "src/main.rs".to_string(),
                source: emit_main_file(),
            },
            GeneratedRustFile {
                relative_path: "src/user_code.rs".to_string(),
                source: emit_user_code_file(program),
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

fn emit_user_code_file(program: &MirProgram) -> String {
    let mut out = String::new();
    out.push_str("use lion_runtime::*;\n\n");
    for function in &program.functions {
        out.push_str(&emit_function(function));
        out.push('\n');
    }
    out
}

fn emit_function(function: &MirFunction) -> String {
    let params = function
        .params
        .iter()
        .map(|local| {
            let local = &function.locals[local.0];
            format!("mut {}: {}", rust_local(local.id), rust_type(&local.ty))
        })
        .collect::<Vec<_>>()
        .join(", ");

    let defs = collect_defs(function);
    let mut out = String::new();
    if function.name == "main" {
        out.push_str("pub(crate) fn __lion_user_main()");
    } else {
        out.push_str(&format!(
            "pub(crate) fn {}({}) -> {}",
            rust_fn_name(function.id),
            params,
            rust_type(&function.return_type)
        ));
    }
    out.push_str(" {\n");

    for local in &function.locals {
        if local.kind == MirLocalKind::Param {
            continue;
        }
        out.push_str(&format!(
            "    let mut {}: {} = {};\n",
            rust_local(local.id),
            rust_type(&local.ty),
            default_value(&local.ty)
        ));
    }
    out.push_str(&format!("    let mut __bb: usize = {};\n", function.entry.0));
    out.push_str("    loop {\n");
    out.push_str("        match __bb {\n");
    for block in &function.blocks {
        out.push_str(&emit_block(function, block, &defs));
    }
    out.push_str("            _ => panic!(\"invalid basic block {}\", __bb),\n");
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

fn collect_defs<'a>(function: &'a MirFunction) -> HashMap<LocalId, LocalDef<'a>> {
    let mut defs = HashMap::new();
    for block in &function.blocks {
        for inst in &block.insts {
            match inst {
                MirInst::ConstInt { dst, value, .. } => {
                    defs.insert(*dst, LocalDef::ConstInt(*value));
                }
                MirInst::BuiltinCall {
                    dst,
                    builtin: Builtin::Len,
                    args,
                    ..
                } if args.len() == 1 => {
                    defs.insert(*dst, LocalDef::BuiltinLen(args[0]));
                }
                MirInst::ConstString { dst, .. }
                | MirInst::ConstBool { dst, .. }
                | MirInst::Copy { dst, .. }
                | MirInst::Array { dst, .. }
                | MirInst::BuiltinCall { dst, .. }
                | MirInst::UserCall { dst, .. }
                | MirInst::Index { dst, .. }
                | MirInst::BinOp { dst, .. }
                | MirInst::UnaryOp { dst, .. } => {
                    defs.insert(inst_dst(inst).unwrap_or(*dst), LocalDef::_Inst(inst));
                }
            }
        }
    }
    defs
}

fn inst_dst(inst: &MirInst) -> Option<LocalId> {
    Some(match inst {
        MirInst::ConstString { dst, .. }
        | MirInst::ConstInt { dst, .. }
        | MirInst::ConstBool { dst, .. }
        | MirInst::Copy { dst, .. }
        | MirInst::Array { dst, .. }
        | MirInst::BuiltinCall { dst, .. }
        | MirInst::UserCall { dst, .. }
        | MirInst::Index { dst, .. }
        | MirInst::BinOp { dst, .. }
        | MirInst::UnaryOp { dst, .. } => *dst,
    })
}

fn emit_block(
    function: &MirFunction,
    block: &BasicBlock,
    defs: &HashMap<LocalId, LocalDef<'_>>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("            {} => {{\n", block.id.0));
    for inst in &block.insts {
        out.push_str("                ");
        out.push_str(&emit_inst(function, inst, defs));
        out.push('\n');
    }
    out.push_str("                ");
    out.push_str(&emit_terminator(function, &block.terminator));
    out.push('\n');
    out.push_str("            }\n");
    out
}

fn emit_inst(
    function: &MirFunction,
    inst: &MirInst,
    defs: &HashMap<LocalId, LocalDef<'_>>,
) -> String {
    match inst {
        MirInst::ConstString { dst, value, .. } => {
            format!("{} = {:?}.to_string();", rust_local(*dst), value)
        }
        MirInst::ConstInt { dst, value, .. } => format!("{} = {};", rust_local(*dst), value),
        MirInst::ConstBool { dst, value, .. } => format!("{} = {};", rust_local(*dst), value),
        MirInst::Copy { dst, src, .. } => {
            format!("{} = {};", rust_local(*dst), clone_expr(function, *src))
        }
        MirInst::Array { dst, items, .. } => {
            let items = items
                .iter()
                .map(|item| clone_expr(function, *item))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} = vec![{}];", rust_local(*dst), items)
        }
        MirInst::BuiltinCall {
            dst, builtin, args, ..
        } => emit_builtin_assign(function, *dst, *builtin, args, defs),
        MirInst::UserCall {
            dst, callee, args, ..
        } => {
            let callee = rust_fn_name(*callee);
            let args = args
                .iter()
                .map(|arg| clone_expr(function, *arg))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{} = {}({});", rust_local(*dst), callee, args)
        }
        MirInst::Index {
            dst, target, index, ..
        } => {
            let access = format!("{}[{} as usize]", rust_local(*target), rust_local(*index));
            let value = if is_copy_type(&function.locals[dst.0].ty) {
                access
            } else {
                format!("{access}.clone()")
            };
            format!("{} = {};", rust_local(*dst), value)
        }
        MirInst::BinOp {
            dst,
            op,
            left,
            right,
            ..
        } => {
            let expr = emit_binop(function, *dst, op, *left, *right, defs);
            format!("{} = {};", rust_local(*dst), expr)
        }
        MirInst::UnaryOp { dst, op, src, .. } => {
            let expr = match op {
                UnaryOp::Neg => format!("-{}", rust_local(*src)),
                UnaryOp::Not => format!("!{}", rust_local(*src)),
            };
            format!("{} = {};", rust_local(*dst), expr)
        }
    }
}

fn emit_builtin_assign(
    function: &MirFunction,
    dst: LocalId,
    builtin: Builtin,
    args: &[LocalId],
    _defs: &HashMap<LocalId, LocalDef<'_>>,
) -> String {
    let dst_name = rust_local(dst);
    let a = |index: usize| clone_expr(function, args[index]);
    let s = |index: usize| str_ref_expr(function, args[index]);
    let local = |index: usize| rust_local(args[index]);

    match builtin {
        Builtin::Print => {
            let value = local(0);
            let print = if matches!(function.locals[args[0].0].ty, Type::Array(_)) {
                format!("println!(\"{{:?}}\", {value});")
            } else {
                format!("println!(\"{{}}\", {value});")
            };
            format!("{print} {dst_name} = ();")
        }
        Builtin::ReadText => format!("{dst_name} = read_text({});", s(0)),
        Builtin::WriteText => format!("{dst_name} = write_text({}, {});", s(0), s(1)),
        Builtin::AppendText => format!("{dst_name} = append_text({}, {});", s(0), s(1)),
        Builtin::FileExists => format!("{dst_name} = file_exists({});", s(0)),
        Builtin::DeleteFile => format!("{dst_name} = delete_file({});", s(0)),
        Builtin::HttpGet => format!("{dst_name} = http_get({});", s(0)),
        Builtin::HttpPost => format!("{dst_name} = http_post({}, {});", s(0), s(1)),
        Builtin::HttpPut => format!("{dst_name} = http_put({}, {});", s(0), s(1)),
        Builtin::HttpDelete => format!("{dst_name} = http_delete({});", s(0)),
        Builtin::HttpGetStatus => format!("{dst_name} = http_get_status({});", s(0)),
        Builtin::HttpPostJson => format!("{dst_name} = http_post_json({}, {});", s(0), s(1)),
        Builtin::HttpPutJson => format!("{dst_name} = http_put_json({}, {});", s(0), s(1)),
        Builtin::HttpPatch => format!("{dst_name} = http_patch({}, {});", s(0), s(1)),
        Builtin::HttpGetJson => format!("{dst_name} = http_get_json({}, {});", s(0), s(1)),
        Builtin::HttpGetJsonPath => {
            format!("{dst_name} = http_get_json_path({}, {});", s(0), s(1))
        }
        Builtin::JsonGet => format!("{dst_name} = json_get({}, {});", s(0), s(1)),
        Builtin::JsonGetInt => format!("{dst_name} = json_get_int({}, {});", s(0), s(1)),
        Builtin::JsonGetBool => format!("{dst_name} = json_get_bool({}, {});", s(0), s(1)),
        Builtin::JsonArrayLen => format!("{dst_name} = json_array_len({}, {});", s(0), s(1)),
        Builtin::JsonArrayItem => {
            format!("{dst_name} = json_array_item({}, {}, {});", s(0), s(1), local(2))
        }
        Builtin::JsonKeys => format!("{dst_name} = json_keys({}, {});", s(0), local(1)),
        Builtin::JsonHasKey => format!("{dst_name} = json_has_key({}, {});", s(0), s(1)),
        Builtin::JsonStr => format!("{dst_name} = json_str({}, {});", s(0), s(1)),
        Builtin::JsonIntVal => format!("{dst_name} = json_int_val({}, {});", s(0), local(1)),
        Builtin::JsonMerge => format!("{dst_name} = json_merge({}, {});", s(0), s(1)),
        Builtin::JsonPretty => format!("{dst_name} = json_pretty({});", s(0)),
        Builtin::JsonPath => format!("{dst_name} = json_path({}, {});", s(0), s(1)),
        Builtin::JsonPathInt => format!("{dst_name} = json_path_int({}, {});", s(0), s(1)),
        Builtin::JsonPathBool => format!("{dst_name} = json_path_bool({}, {});", s(0), s(1)),
        Builtin::ServerBind => format!("{dst_name} = server_bind({}, {});", s(0), local(1)),
        Builtin::ServerNext => format!("{dst_name} = server_next_global();"),
        Builtin::ServerPath => format!("{dst_name} = server_path_global();"),
        Builtin::ServerMethod => format!("{dst_name} = server_method_global();"),
        Builtin::ServerBody => format!("{dst_name} = server_body_global();"),
        Builtin::ServerHeader => format!("{dst_name} = server_header_global({});", s(0)),
        Builtin::ServerReply => {
            format!("{dst_name} = server_reply_global({}, {});", local(0), s(1))
        }
        Builtin::ServerReplyJson => {
            format!("{dst_name} = server_reply_json_global({}, {});", local(0), s(1))
        }
        Builtin::ServerReplyHtml => {
            format!("{dst_name} = server_reply_html_global({}, {});", local(0), s(1))
        }
        Builtin::ServerReplyWithType => format!(
            "{dst_name} = server_reply_with_type_global({}, {}, {});",
            local(0),
            s(1),
            s(2)
        ),
        Builtin::ServerQuery => format!("{dst_name} = server_query_global({});", s(0)),
        Builtin::DbOpen => format!("{dst_name} = db_open({});", s(0)),
        Builtin::DbClose => format!("{dst_name} = db_close_global();"),
        Builtin::DbExec => format!("{dst_name} = db_exec_global({});", s(0)),
        Builtin::DbExecParam => format!("{dst_name} = db_exec_param_global({}, {});", s(0), s(1)),
        Builtin::DbExecIntParam => {
            format!("{dst_name} = db_exec_int_param_global({}, {});", s(0), local(1))
        }
        Builtin::DbQueryStr => format!("{dst_name} = db_query_str_global({});", s(0)),
        Builtin::DbQueryInt => format!("{dst_name} = db_query_int_global({});", s(0)),
        Builtin::DbQueryParam => format!("{dst_name} = db_query_param_global({}, {});", s(0), s(1)),
        Builtin::DbQueryIntParam => {
            format!("{dst_name} = db_query_int_param_global({}, {});", s(0), s(1))
        }
        Builtin::DbRows => format!("{dst_name} = db_rows_global({});", s(0)),
        Builtin::DbQueryJson => format!("{dst_name} = db_query_json_global({});", s(0)),
        Builtin::DbLastInsertId => format!("{dst_name} = db_last_insert_id_global();"),
        Builtin::DbChanges => format!("{dst_name} = db_changes_global();"),
        Builtin::Len => format!("{dst_name} = len_value(&{});", local(0)),
        Builtin::Concat => format!("{dst_name} = concat({}, {});", s(0), s(1)),
        Builtin::Trim => format!("{dst_name} = trim({});", s(0)),
        Builtin::Contains => format!("{dst_name} = contains({}, {});", s(0), s(1)),
        Builtin::StartsWith => format!("{dst_name} = starts_with({}, {});", s(0), s(1)),
        Builtin::EndsWith => format!("{dst_name} = ends_with({}, {});", s(0), s(1)),
        Builtin::Upper => format!("{dst_name} = upper({});", s(0)),
        Builtin::Lower => format!("{dst_name} = lower({});", s(0)),
        Builtin::Replace => format!("{dst_name} = replace({}, {}, {});", s(0), s(1), s(2)),
        Builtin::SplitFirst => format!("{dst_name} = split_first({}, {});", s(0), s(1)),
        Builtin::SplitLast => format!("{dst_name} = split_last({}, {});", s(0), s(1)),
        Builtin::Substr => format!("{dst_name} = substr({}, {}, {});", s(0), local(1), local(2)),
        Builtin::Repeat => format!("{dst_name} = repeat({}, {});", s(0), local(1)),
        Builtin::PadLeft => format!("{dst_name} = pad_left({}, {}, {});", s(0), local(1), s(2)),
        Builtin::PadRight => {
            format!("{dst_name} = pad_right({}, {}, {});", s(0), local(1), s(2))
        }
        Builtin::CharAt => format!("{dst_name} = char_at({}, {});", s(0), local(1)),
        Builtin::IndexOf => format!("{dst_name} = index_of({}, {});", s(0), s(1)),
        Builtin::CountSubstr => format!("{dst_name} = count_substr({}, {});", s(0), s(1)),
        Builtin::ToString => match &function.locals[args[0].0].ty {
            Type::String => format!("{dst_name} = {}.clone();", local(0)),
            Type::Array(_) => format!("{dst_name} = format!(\"{{:?}}\", {});", local(0)),
            _ => format!("{dst_name} = {}.to_string();", local(0)),
        },
        Builtin::ToInt => match &function.locals[args[0].0].ty {
            Type::Integer => format!("{dst_name} = {};", local(0)),
            _ => format!(
                "{dst_name} = {}.parse::<i64>().expect(\"Lion to_int failed\");",
                local(0)
            ),
        },
        Builtin::ToBool => {
            format!(
                "{dst_name} = {}.parse::<bool>().expect(\"Lion to_bool failed\");",
                local(0)
            )
        }
        Builtin::Abs => format!("{dst_name} = {}.abs();", local(0)),
        Builtin::Max => format!("{dst_name} = {}.max({});", local(0), local(1)),
        Builtin::Min => format!("{dst_name} = {}.min({});", local(0), local(1)),
        Builtin::Pow => format!("{dst_name} = ({} as i64).pow({} as u32);", local(0), local(1)),
        Builtin::Clamp => format!("{dst_name} = {}.clamp({}, {});", local(0), local(1), local(2)),
        Builtin::EnvGet => format!("{dst_name} = env_get({});", s(0)),
        Builtin::EnvSet => format!("{dst_name} = env_set({}, {});", s(0), s(1)),
        Builtin::Input => format!("{dst_name} = input();"),
        Builtin::InputPrompt => format!("{dst_name} = input_prompt({});", s(0)),
        Builtin::ArgsGet => format!("{dst_name} = args_get({});", local(0)),
        Builtin::ArgsLen => format!("{dst_name} = args_len();"),
        Builtin::TimeNow => format!("{dst_name} = time_now();"),
        Builtin::TimeSleep => format!("{dst_name} = time_sleep({});", local(0)),
        Builtin::TimeFormat => format!("{dst_name} = time_format({});", local(0)),
        Builtin::RandomInt => format!("{dst_name} = random_int({}, {});", local(0), local(1)),
        Builtin::Range => format!(
            "{dst_name} = if {} == 1 {{ (0..{}).collect() }} else {{ ({}..{}).collect() }};",
            args.len(),
            local(0),
            local(0),
            local(1)
        ),
        Builtin::Exit => format!("{dst_name} = exit({});", local(0)),
        Builtin::IntArray => format!("{dst_name} = Vec::<i64>::new();"),
        Builtin::StrArray => format!("{dst_name} = Vec::<String>::new();"),
        Builtin::BoolArray => format!("{dst_name} = Vec::<bool>::new();"),
        Builtin::Push => format!(
            "push(&mut {}, {}); {} = ();",
            local(0),
            a(1),
            dst_name
        ),
        Builtin::Pop => format!(
            "{dst_name} = pop(&mut {});",
            local(0)
        ),
    }
}

fn emit_binop(
    function: &MirFunction,
    dst: LocalId,
    op: &BinOp,
    left: LocalId,
    right: LocalId,
    defs: &HashMap<LocalId, LocalDef<'_>>,
) -> String {
    if let Some(expr) = emit_is_empty_cmp(function, op, left, right, defs) {
        return expr;
    }

    if matches!(op, BinOp::Add) && function.locals[dst.0].ty == Type::String {
        let parts = concat_parts(function, left, right, defs);
        if parts.len() > 2 {
            return format!("concat_many(&[{}])", parts.join(", "));
        }
        return format!(
            "concat({}, {})",
            str_ref_expr(function, left),
            str_ref_expr(function, right)
        );
    }

    let left = rust_local(left);
    let right = rust_local(right);
    match op {
        BinOp::Add => format!("{left} + {right}"),
        BinOp::Sub => format!("{left} - {right}"),
        BinOp::Mul => format!("{left} * {right}"),
        BinOp::Div => format!("{left} / {right}"),
        BinOp::Mod => format!("{left} % {right}"),
        BinOp::Eq => format!("{left} == {right}"),
        BinOp::NotEq => format!("{left} != {right}"),
        BinOp::Lt => format!("{left} < {right}"),
        BinOp::Gt => format!("{left} > {right}"),
        BinOp::LtEq => format!("{left} <= {right}"),
        BinOp::GtEq => format!("{left} >= {right}"),
        BinOp::And => format!("{left} && {right}"),
        BinOp::Or => format!("{left} || {right}"),
    }
}

fn emit_is_empty_cmp(
    function: &MirFunction,
    op: &BinOp,
    left: LocalId,
    right: LocalId,
    defs: &HashMap<LocalId, LocalDef<'_>>,
) -> Option<String> {
    let (len_local, negate) = match (defs.get(&left), defs.get(&right), op) {
        (Some(LocalDef::BuiltinLen(source)), Some(LocalDef::ConstInt(0)), BinOp::Eq) => {
            (*source, false)
        }
        (Some(LocalDef::BuiltinLen(source)), Some(LocalDef::ConstInt(0)), BinOp::NotEq) => {
            (*source, true)
        }
        (Some(LocalDef::ConstInt(0)), Some(LocalDef::BuiltinLen(source)), BinOp::Eq) => {
            (*source, false)
        }
        (Some(LocalDef::ConstInt(0)), Some(LocalDef::BuiltinLen(source)), BinOp::NotEq) => {
            (*source, true)
        }
        _ => return None,
    };

    let source_ty = &function.locals[len_local.0].ty;
    if !matches!(source_ty, Type::String | Type::Array(_)) {
        return None;
    }

    let expr = format!("{}.is_empty()", rust_local(len_local));
    Some(if negate { format!("!{expr}") } else { expr })
}

fn concat_parts(
    function: &MirFunction,
    left: LocalId,
    right: LocalId,
    defs: &HashMap<LocalId, LocalDef<'_>>,
) -> Vec<String> {
    let mut parts = Vec::new();
    collect_concat_parts(function, left, defs, &mut parts);
    collect_concat_parts(function, right, defs, &mut parts);
    parts
}

fn collect_concat_parts(
    function: &MirFunction,
    local: LocalId,
    defs: &HashMap<LocalId, LocalDef<'_>>,
    parts: &mut Vec<String>,
) {
    if let Some(LocalDef::_Inst(MirInst::BinOp {
        op: BinOp::Add,
        left,
        right,
        ..
    })) = defs.get(&local)
    {
        if function.locals[local.0].ty == Type::String {
            collect_concat_parts(function, *left, defs, parts);
            collect_concat_parts(function, *right, defs, parts);
            return;
        }
    }

    parts.push(str_ref_expr(function, local));
}

fn emit_terminator(function: &MirFunction, terminator: &MirTerminator) -> String {
    match terminator {
        MirTerminator::Goto(block) => format!("__bb = {}; continue;", block.0),
        MirTerminator::Branch {
            cond,
            then_bb,
            else_bb,
        } => format!(
            "if {} {{ __bb = {}; }} else {{ __bb = {}; }} continue;",
            rust_local(*cond),
            then_bb.0,
            else_bb.0
        ),
        MirTerminator::Return(Some(local)) => {
            if function.name == "main" {
                "return;".to_string()
            } else {
                format!("return {};", clone_expr(function, *local))
            }
        }
        MirTerminator::Return(None) => "return;".to_string(),
        MirTerminator::Unreachable => "return;".to_string(),
    }
}

fn rust_local(local: LocalId) -> String {
    format!("__l{}", local.0)
}

fn rust_fn_name(id: FnId) -> String {
    format!("__lion_user_fn{}", id.0)
}

fn clone_expr(function: &MirFunction, local: LocalId) -> String {
    if is_copy_type(&function.locals[local.0].ty) {
        rust_local(local)
    } else {
        format!("{}.clone()", rust_local(local))
    }
}

fn str_ref_expr(function: &MirFunction, local: LocalId) -> String {
    match &function.locals[local.0].ty {
        Type::String => format!("{}.as_str()", rust_local(local)),
        _ => format!("&{}", rust_local(local)),
    }
}

fn is_copy_type(ty: &Type) -> bool {
    matches!(ty, Type::Integer | Type::Bool)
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

fn default_value(ty: &Type) -> &'static str {
    match ty {
        Type::String => "String::new()",
        Type::Integer => "0",
        Type::Bool => "false",
        Type::Server => "LionServer::default()",
        Type::Db => "LionDb::default()",
        Type::Array(_) => "Vec::new()",
        Type::Unit | Type::Error => "()",
    }
}
