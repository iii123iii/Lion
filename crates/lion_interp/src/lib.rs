use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use lion_ast::{BinOp, UnaryOp};
use lion_hir::Builtin;
use lion_mir::{LocalId, MirFunction, MirInst, MirProgram, MirTerminator};
use lion_runtime::{self, LionDb, LionServer};
use lion_types::Type;

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Bool(bool),
    Str(String),
    Array(Vec<Value>),
    Server(LionServer),
    Db(LionDb),
    Unit,
}

impl Value {
    fn default_for(ty: &Type) -> Self {
        match ty {
            Type::Integer => Self::Int(0),
            Type::Bool => Self::Bool(false),
            Type::String => Self::Str(String::new()),
            Type::Array(_) => Self::Array(Vec::new()),
            Type::Server => Self::Server(LionServer::default()),
            Type::Db => Self::Db(LionDb::default()),
            Type::Unit | Type::Error => Self::Unit,
        }
    }

    fn expect_int(&self) -> Result<i64> {
        match self {
            Self::Int(value) => Ok(*value),
            other => bail!("expected integer, got {}", other.kind_name()),
        }
    }

    fn expect_bool(&self) -> Result<bool> {
        match self {
            Self::Bool(value) => Ok(*value),
            other => bail!("expected bool, got {}", other.kind_name()),
        }
    }

    fn expect_str(&self) -> Result<&str> {
        match self {
            Self::Str(value) => Ok(value),
            other => bail!("expected string, got {}", other.kind_name()),
        }
    }

    fn expect_array(&self) -> Result<&[Value]> {
        match self {
            Self::Array(values) => Ok(values),
            other => bail!("expected array, got {}", other.kind_name()),
        }
    }

    fn expect_array_mut(&mut self) -> Result<&mut Vec<Value>> {
        match self {
            Self::Array(values) => Ok(values),
            other => bail!("expected array, got {}", other.kind_name()),
        }
    }

    fn kind_name(&self) -> &'static str {
        match self {
            Self::Int(_) => "int",
            Self::Bool(_) => "bool",
            Self::Str(_) => "str",
            Self::Array(_) => "array",
            Self::Server(_) => "server",
            Self::Db(_) => "db",
            Self::Unit => "unit",
        }
    }
}

pub fn run_program(program: &MirProgram) -> Result<()> {
    let functions = program
        .functions
        .iter()
        .map(|function| (function.id, function))
        .collect::<HashMap<_, _>>();
    let main = program
        .functions
        .iter()
        .find(|function| function.name == "main")
        .context("no main function found")?;
    let _ = eval_function(&functions, main, Vec::new())?;
    Ok(())
}

fn eval_function(
    functions: &HashMap<lion_hir::FnId, &MirFunction>,
    function: &MirFunction,
    args: Vec<Value>,
) -> Result<Value> {
    let mut locals = function
        .locals
        .iter()
        .map(|local| Value::default_for(&local.ty))
        .collect::<Vec<_>>();
    for (param, value) in function.params.iter().zip(args) {
        locals[param.0] = value;
    }

    let mut current_block = function.entry;
    loop {
        let block = &function.blocks[current_block.0];
        for inst in &block.insts {
            eval_inst(functions, function, &mut locals, inst)?;
        }

        match &block.terminator {
            MirTerminator::Goto(next) => current_block = *next,
            MirTerminator::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                current_block = if locals[cond.0].expect_bool()? {
                    *then_bb
                } else {
                    *else_bb
                };
            }
            MirTerminator::Return(Some(local)) => return Ok(locals[local.0].clone()),
            MirTerminator::Return(None) | MirTerminator::Unreachable => return Ok(Value::Unit),
        }
    }
}

fn eval_inst(
    functions: &HashMap<lion_hir::FnId, &MirFunction>,
    function: &MirFunction,
    locals: &mut [Value],
    inst: &MirInst,
) -> Result<()> {
    match inst {
        MirInst::ConstString { dst, value, .. } => locals[dst.0] = Value::Str(value.clone()),
        MirInst::ConstInt { dst, value, .. } => locals[dst.0] = Value::Int(*value),
        MirInst::ConstBool { dst, value, .. } => locals[dst.0] = Value::Bool(*value),
        MirInst::Copy { dst, src, .. } => locals[dst.0] = locals[src.0].clone(),
        MirInst::Array { dst, items, .. } => {
            locals[dst.0] = Value::Array(items.iter().map(|item| locals[item.0].clone()).collect())
        }
        MirInst::Index {
            dst, target, index, ..
        } => {
            let index = locals[index.0].expect_int()? as usize;
            let value = locals[target.0]
                .expect_array()?
                .get(index)
                .cloned()
                .unwrap_or_else(|| Value::default_for(&function.locals[dst.0].ty));
            locals[dst.0] = value;
        }
        MirInst::BinOp {
            dst,
            op,
            left,
            right,
            ..
        } => {
            locals[dst.0] = eval_binop(
                op,
                &locals[left.0],
                &locals[right.0],
                &function.locals[dst.0].ty,
            )?;
        }
        MirInst::UnaryOp { dst, op, src, .. } => {
            locals[dst.0] = eval_unaryop(op, &locals[src.0])?;
        }
        MirInst::BuiltinCall {
            dst, builtin, args, ..
        } => {
            locals[dst.0] =
                eval_builtin(function, &function.locals[dst.0].ty, locals, *builtin, args)?;
        }
        MirInst::UserCall {
            dst, callee, args, ..
        } => {
            let callee = functions
                .get(callee)
                .copied()
                .with_context(|| format!("unknown function id {}", callee.0))?;
            let values = args.iter().map(|arg| locals[arg.0].clone()).collect();
            locals[dst.0] = eval_function(functions, callee, values)?;
        }
    }
    Ok(())
}

fn eval_binop(op: &BinOp, left: &Value, right: &Value, dst_ty: &Type) -> Result<Value> {
    Ok(match op {
        BinOp::Add => match dst_ty {
            Type::Integer => Value::Int(left.expect_int()? + right.expect_int()?),
            Type::String => Value::Str(format!("{}{}", left.expect_str()?, right.expect_str()?)),
            other => bail!("unsupported '+' destination type {other:?}"),
        },
        BinOp::Sub => Value::Int(left.expect_int()? - right.expect_int()?),
        BinOp::Mul => Value::Int(left.expect_int()? * right.expect_int()?),
        BinOp::Div => Value::Int(left.expect_int()? / right.expect_int()?),
        BinOp::Mod => Value::Int(left.expect_int()? % right.expect_int()?),
        BinOp::Eq => Value::Bool(value_eq(left, right)?),
        BinOp::NotEq => Value::Bool(!value_eq(left, right)?),
        BinOp::Lt => Value::Bool(left.expect_int()? < right.expect_int()?),
        BinOp::Gt => Value::Bool(left.expect_int()? > right.expect_int()?),
        BinOp::LtEq => Value::Bool(left.expect_int()? <= right.expect_int()?),
        BinOp::GtEq => Value::Bool(left.expect_int()? >= right.expect_int()?),
        BinOp::And => Value::Bool(left.expect_bool()? && right.expect_bool()?),
        BinOp::Or => Value::Bool(left.expect_bool()? || right.expect_bool()?),
    })
}

fn eval_unaryop(op: &UnaryOp, src: &Value) -> Result<Value> {
    Ok(match op {
        UnaryOp::Neg => Value::Int(-src.expect_int()?),
        UnaryOp::Not => Value::Bool(!src.expect_bool()?),
    })
}

fn value_eq(left: &Value, right: &Value) -> Result<bool> {
    Ok(match (left, right) {
        (Value::Int(left), Value::Int(right)) => left == right,
        (Value::Bool(left), Value::Bool(right)) => left == right,
        (Value::Str(left), Value::Str(right)) => left == right,
        (Value::Unit, Value::Unit) => true,
        (Value::Array(left), Value::Array(right)) => {
            if left.len() != right.len() {
                false
            } else {
                left.iter()
                    .zip(right.iter())
                    .all(|(left, right)| value_eq(left, right).unwrap_or(false))
            }
        }
        _ => false,
    })
}

fn eval_builtin(
    _function: &MirFunction,
    dst_ty: &Type,
    locals: &mut [Value],
    builtin: Builtin,
    args: &[LocalId],
) -> Result<Value> {
    let value = |index: usize| locals[args[index].0].clone();
    let string = |index: usize| locals[args[index].0].expect_str().map(str::to_owned);
    let int = |index: usize| locals[args[index].0].expect_int();

    Ok(match builtin {
        Builtin::Print => {
            match &locals[args[0].0] {
                Value::Array(items) => println!("{}", render_array(items)),
                Value::Str(text) => println!("{text}"),
                Value::Int(value) => println!("{value}"),
                Value::Bool(value) => println!("{value}"),
                Value::Unit => println!("()"),
                Value::Server(_) => println!("<server>"),
                Value::Db(_) => println!("<db>"),
            }
            Value::Unit
        }
        Builtin::ReadText => Value::Str(lion_runtime::read_text(string(0)?.as_str())),
        Builtin::WriteText => {
            lion_runtime::write_text(string(0)?.as_str(), string(1)?.as_str());
            Value::Unit
        }
        Builtin::AppendText => {
            lion_runtime::append_text(string(0)?.as_str(), string(1)?.as_str());
            Value::Unit
        }
        Builtin::FileExists => Value::Bool(lion_runtime::file_exists(string(0)?.as_str())),
        Builtin::DeleteFile => {
            lion_runtime::delete_file(string(0)?.as_str());
            Value::Unit
        }
        Builtin::HttpGet => Value::Str(lion_runtime::http_get(string(0)?.as_str())),
        Builtin::HttpPost => Value::Str(lion_runtime::http_post(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpPut => Value::Str(lion_runtime::http_put(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpDelete => Value::Str(lion_runtime::http_delete(string(0)?.as_str())),
        Builtin::HttpGetStatus => Value::Int(lion_runtime::http_get_status(string(0)?.as_str())),
        Builtin::HttpPostJson => Value::Str(lion_runtime::http_post_json(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpPutJson => Value::Str(lion_runtime::http_put_json(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpPatch => Value::Str(lion_runtime::http_patch(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpGetJson => Value::Str(lion_runtime::http_get_json(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::HttpGetJsonPath => Value::Str(lion_runtime::http_get_json_path(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonGet => Value::Str(lion_runtime::json_get(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonGetInt => Value::Int(lion_runtime::json_get_int(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonGetBool => Value::Bool(lion_runtime::json_get_bool(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonArrayLen => Value::Int(lion_runtime::json_array_len(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonArrayItem => Value::Str(lion_runtime::json_array_item(
            string(0)?.as_str(),
            string(1)?.as_str(),
            int(2)?,
        )),
        Builtin::JsonKeys => Value::Str(lion_runtime::json_keys(string(0)?.as_str(), int(1)?)),
        Builtin::JsonHasKey => Value::Bool(lion_runtime::json_has_key(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonStr => Value::Str(lion_runtime::json_str(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonIntVal => Value::Str(lion_runtime::json_int_val(string(0)?.as_str(), int(1)?)),
        Builtin::JsonMerge => Value::Str(lion_runtime::json_merge(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonPretty => Value::Str(lion_runtime::json_pretty(string(0)?.as_str())),
        Builtin::JsonPath => Value::Str(lion_runtime::json_path(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonPathInt => Value::Int(lion_runtime::json_path_int(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::JsonPathBool => Value::Bool(lion_runtime::json_path_bool(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::ServerBind => {
            let server = lion_runtime::server_bind(string(0)?.as_str(), int(1)?);
            Value::Server(server)
        }
        Builtin::ServerNext => Value::Bool(lion_runtime::server_next_global()),
        Builtin::ServerPath => Value::Str(lion_runtime::server_path_global()),
        Builtin::ServerMethod => Value::Str(lion_runtime::server_method_global()),
        Builtin::ServerBody => Value::Str(lion_runtime::server_body_global()),
        Builtin::ServerHeader => {
            Value::Str(lion_runtime::server_header_global(string(0)?.as_str()))
        }
        Builtin::ServerReply => {
            lion_runtime::server_reply_global(int(0)?, string(1)?.as_str());
            Value::Unit
        }
        Builtin::ServerReplyJson => {
            lion_runtime::server_reply_json_global(int(0)?, string(1)?.as_str());
            Value::Unit
        }
        Builtin::ServerReplyHtml => {
            lion_runtime::server_reply_html_global(int(0)?, string(1)?.as_str());
            Value::Unit
        }
        Builtin::ServerReplyWithType => {
            lion_runtime::server_reply_with_type_global(
                int(0)?,
                string(1)?.as_str(),
                string(2)?.as_str(),
            );
            Value::Unit
        }
        Builtin::ServerQuery => Value::Str(lion_runtime::server_query_global(string(0)?.as_str())),
        Builtin::DbOpen => {
            let db = lion_runtime::db_open(string(0)?.as_str());
            Value::Db(db)
        }
        Builtin::DbClose => {
            lion_runtime::db_close_global();
            Value::Unit
        }
        Builtin::DbExec => {
            lion_runtime::db_exec_global(string(0)?.as_str());
            Value::Unit
        }
        Builtin::DbExecParam => {
            lion_runtime::db_exec_param_global(string(0)?.as_str(), string(1)?.as_str());
            Value::Unit
        }
        Builtin::DbExecIntParam => {
            lion_runtime::db_exec_int_param_global(string(0)?.as_str(), int(1)?);
            Value::Unit
        }
        Builtin::DbQueryStr => Value::Str(lion_runtime::db_query_str_global(string(0)?.as_str())),
        Builtin::DbQueryInt => Value::Int(lion_runtime::db_query_int_global(string(0)?.as_str())),
        Builtin::DbQueryParam => Value::Str(lion_runtime::db_query_param_global(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::DbQueryIntParam => Value::Int(lion_runtime::db_query_int_param_global(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::DbRows => Value::Int(lion_runtime::db_rows_global(string(0)?.as_str())),
        Builtin::DbQueryJson => Value::Str(lion_runtime::db_query_json_global(string(0)?.as_str())),
        Builtin::DbLastInsertId => Value::Int(lion_runtime::db_last_insert_id_global()),
        Builtin::DbChanges => Value::Int(lion_runtime::db_changes_global()),
        Builtin::Len => {
            let value = &locals[args[0].0];
            Value::Int(match value {
                Value::Str(text) => text.len() as i64,
                Value::Array(values) => values.len() as i64,
                other => bail!("len expects string or array, got {}", other.kind_name()),
            })
        }
        Builtin::Concat => Value::Str(lion_runtime::concat(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::Trim => Value::Str(lion_runtime::trim(string(0)?.as_str())),
        Builtin::Contains => Value::Bool(lion_runtime::contains(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::StartsWith => Value::Bool(lion_runtime::starts_with(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::EndsWith => Value::Bool(lion_runtime::ends_with(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::Upper => Value::Str(lion_runtime::upper(string(0)?.as_str())),
        Builtin::Lower => Value::Str(lion_runtime::lower(string(0)?.as_str())),
        Builtin::Replace => Value::Str(lion_runtime::replace(
            string(0)?.as_str(),
            string(1)?.as_str(),
            string(2)?.as_str(),
        )),
        Builtin::SplitFirst => Value::Str(lion_runtime::split_first(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::SplitLast => Value::Str(lion_runtime::split_last(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::Substr => Value::Str(lion_runtime::substr(string(0)?.as_str(), int(1)?, int(2)?)),
        Builtin::Repeat => Value::Str(lion_runtime::repeat(string(0)?.as_str(), int(1)?)),
        Builtin::PadLeft => Value::Str(lion_runtime::pad_left(
            string(0)?.as_str(),
            int(1)?,
            string(2)?.as_str(),
        )),
        Builtin::PadRight => Value::Str(lion_runtime::pad_right(
            string(0)?.as_str(),
            int(1)?,
            string(2)?.as_str(),
        )),
        Builtin::CharAt => Value::Str(lion_runtime::char_at(string(0)?.as_str(), int(1)?)),
        Builtin::IndexOf => Value::Int(lion_runtime::index_of(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::CountSubstr => Value::Int(lion_runtime::count_substr(
            string(0)?.as_str(),
            string(1)?.as_str(),
        )),
        Builtin::ToString => match &locals[args[0].0] {
            Value::Str(text) => Value::Str(text.clone()),
            Value::Int(value) => Value::Str(value.to_string()),
            Value::Bool(value) => Value::Str(value.to_string()),
            Value::Array(values) => Value::Str(render_array(values)),
            Value::Unit => Value::Str(String::new()),
            Value::Server(server) => Value::Str(format!("{server:?}")),
            Value::Db(db) => Value::Str(format!("{db:?}")),
        },
        Builtin::ToInt => match &locals[args[0].0] {
            Value::Int(value) => Value::Int(*value),
            Value::Str(text) => Value::Int(text.parse().unwrap_or(0)),
            other => bail!(
                "to_int expects string or integer, got {}",
                other.kind_name()
            ),
        },
        Builtin::ToBool => Value::Bool(
            stringified_value(&locals[args[0].0])
                .parse()
                .unwrap_or(false),
        ),
        Builtin::Abs => Value::Int(lion_runtime::abs(int(0)?)),
        Builtin::Max => Value::Int(lion_runtime::max(int(0)?, int(1)?)),
        Builtin::Min => Value::Int(lion_runtime::min(int(0)?, int(1)?)),
        Builtin::Pow => Value::Int(lion_runtime::pow(int(0)?, int(1)?)),
        Builtin::Clamp => Value::Int(lion_runtime::clamp(int(0)?, int(1)?, int(2)?)),
        Builtin::EnvGet => Value::Str(lion_runtime::env_get(string(0)?.as_str())),
        Builtin::EnvSet => {
            lion_runtime::env_set(string(0)?.as_str(), string(1)?.as_str());
            Value::Unit
        }
        Builtin::Input => Value::Str(lion_runtime::input()),
        Builtin::InputPrompt => Value::Str(lion_runtime::input_prompt(string(0)?.as_str())),
        Builtin::ArgsGet => Value::Str(lion_runtime::args_get(int(0)?)),
        Builtin::ArgsLen => Value::Int(lion_runtime::args_len()),
        Builtin::TimeNow => Value::Int(lion_runtime::time_now()),
        Builtin::TimeSleep => {
            lion_runtime::time_sleep(int(0)?);
            Value::Unit
        }
        Builtin::TimeFormat => Value::Str(lion_runtime::time_format(int(0)?)),
        Builtin::RandomInt => Value::Int(lion_runtime::random_int(int(0)?, int(1)?)),
        Builtin::Range => {
            let values = if args.len() == 1 {
                (0..int(0)?).map(Value::Int).collect()
            } else {
                (int(0)?..int(1)?).map(Value::Int).collect()
            };
            Value::Array(values)
        }
        Builtin::Exit => lion_runtime::exit(int(0)?),
        Builtin::IntArray => Value::Array(Vec::new()),
        Builtin::StrArray => Value::Array(Vec::new()),
        Builtin::BoolArray => Value::Array(Vec::new()),
        Builtin::Push => {
            let pushed = value(1);
            let dst = &mut locals[args[0].0];
            dst.expect_array_mut()?.push(pushed);
            Value::Unit
        }
        Builtin::Pop => {
            let default = Value::default_for(dst_ty);
            let dst = &mut locals[args[0].0];
            dst.expect_array_mut()?.pop().unwrap_or(default)
        }
    })
}

fn stringified_value(value: &Value) -> String {
    match value {
        Value::Str(text) => text.clone(),
        Value::Int(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Array(values) => render_array(values),
        Value::Server(server) => format!("{server:?}"),
        Value::Db(db) => format!("{db:?}"),
        Value::Unit => String::new(),
    }
}

fn render_array(values: &[Value]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(render_value)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn render_value(value: &Value) -> String {
    match value {
        Value::Int(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Str(value) => value.clone(),
        Value::Array(values) => render_array(values),
        Value::Server(server) => format!("{server:?}"),
        Value::Db(db) => format!("{db:?}"),
        Value::Unit => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, render_array, stringified_value};

    #[test]
    fn stringifies_arrays_with_user_facing_values() {
        let value = Value::Array(vec![
            Value::Int(3),
            Value::Bool(false),
            Value::Array(vec![Value::Int(8), Value::Str("lion".to_string())]),
        ]);

        assert_eq!(stringified_value(&value), "[3, false, [8, lion]]");
    }

    #[test]
    fn renders_arrays_without_internal_enum_wrappers() {
        let values = vec![Value::Int(1), Value::Int(2), Value::Int(3)];

        assert_eq!(render_array(&values), "[1, 2, 3]");
    }
}
