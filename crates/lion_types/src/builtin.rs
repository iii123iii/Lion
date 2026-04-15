use crate::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Print,
    ReadText,
    WriteText,
    AppendText,
    FileExists,
    DeleteFile,
    HttpGet,
    HttpPost,
    HttpPut,
    HttpDelete,
    HttpGetStatus,
    HttpPostJson,
    HttpPutJson,
    HttpPatch,
    HttpGetJson,
    HttpGetJsonPath,
    JsonGet,
    JsonGetInt,
    JsonGetBool,
    JsonArrayLen,
    JsonArrayItem,
    JsonKeys,
    JsonHasKey,
    JsonStr,
    JsonIntVal,
    JsonMerge,
    JsonPretty,
    JsonPath,
    JsonPathInt,
    JsonPathBool,
    ServerBind,
    ServerNext,
    ServerPath,
    ServerMethod,
    ServerBody,
    ServerHeader,
    ServerReply,
    ServerReplyJson,
    ServerReplyHtml,
    ServerReplyWithType,
    ServerQuery,
    DbOpen,
    DbClose,
    DbExec,
    DbExecParam,
    DbExecIntParam,
    DbQueryStr,
    DbQueryInt,
    DbQueryParam,
    DbQueryIntParam,
    DbRows,
    DbQueryJson,
    DbLastInsertId,
    DbChanges,
    Len,
    Concat,
    Trim,
    Contains,
    StartsWith,
    EndsWith,
    Upper,
    Lower,
    Replace,
    SplitFirst,
    SplitLast,
    Substr,
    Repeat,
    PadLeft,
    PadRight,
    CharAt,
    IndexOf,
    CountSubstr,
    ToString,
    ToInt,
    ToBool,
    Abs,
    Max,
    Min,
    Pow,
    Clamp,
    EnvGet,
    EnvSet,
    Input,
    InputPrompt,
    ArgsGet,
    ArgsLen,
    TimeNow,
    TimeSleep,
    TimeFormat,
    RandomInt,
    Range,
    Exit,
    IntArray,
    StrArray,
    BoolArray,
    Push,
    Pop,
}

impl Builtin {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "print" => Self::Print,
            "read_text" => Self::ReadText,
            "write_text" => Self::WriteText,
            "append_text" => Self::AppendText,
            "file_exists" => Self::FileExists,
            "delete_file" => Self::DeleteFile,
            "http_get" => Self::HttpGet,
            "http_post" => Self::HttpPost,
            "http_put" => Self::HttpPut,
            "http_delete" => Self::HttpDelete,
            "http_get_status" => Self::HttpGetStatus,
            "http_post_json" => Self::HttpPostJson,
            "http_put_json" => Self::HttpPutJson,
            "http_patch" => Self::HttpPatch,
            "http_get_json" => Self::HttpGetJson,
            "http_get_json_path" => Self::HttpGetJsonPath,
            "json_get" => Self::JsonGet,
            "json_get_int" => Self::JsonGetInt,
            "json_get_bool" => Self::JsonGetBool,
            "json_array_len" => Self::JsonArrayLen,
            "json_array_item" => Self::JsonArrayItem,
            "json_keys" => Self::JsonKeys,
            "json_has_key" => Self::JsonHasKey,
            "json_str" => Self::JsonStr,
            "json_int_val" => Self::JsonIntVal,
            "json_merge" => Self::JsonMerge,
            "json_pretty" => Self::JsonPretty,
            "json_path" => Self::JsonPath,
            "json_path_int" => Self::JsonPathInt,
            "json_path_bool" => Self::JsonPathBool,
            "server_bind" => Self::ServerBind,
            "server_next" => Self::ServerNext,
            "server_path" => Self::ServerPath,
            "server_method" => Self::ServerMethod,
            "server_body" => Self::ServerBody,
            "server_header" => Self::ServerHeader,
            "server_reply" => Self::ServerReply,
            "server_reply_json" => Self::ServerReplyJson,
            "server_reply_html" => Self::ServerReplyHtml,
            "server_reply_with_type" => Self::ServerReplyWithType,
            "server_query" => Self::ServerQuery,
            "db_open" => Self::DbOpen,
            "db_close" => Self::DbClose,
            "db_exec" => Self::DbExec,
            "db_exec_param" => Self::DbExecParam,
            "db_exec_int_param" => Self::DbExecIntParam,
            "db_query_str" => Self::DbQueryStr,
            "db_query_int" => Self::DbQueryInt,
            "db_query_param" => Self::DbQueryParam,
            "db_query_int_param" => Self::DbQueryIntParam,
            "db_rows" => Self::DbRows,
            "db_query_json" => Self::DbQueryJson,
            "db_last_insert_id" => Self::DbLastInsertId,
            "db_changes" => Self::DbChanges,
            "len" => Self::Len,
            "concat" => Self::Concat,
            "trim" => Self::Trim,
            "contains" => Self::Contains,
            "starts_with" => Self::StartsWith,
            "ends_with" => Self::EndsWith,
            "upper" => Self::Upper,
            "lower" => Self::Lower,
            "replace" => Self::Replace,
            "split_first" => Self::SplitFirst,
            "split_last" => Self::SplitLast,
            "substr" => Self::Substr,
            "repeat" => Self::Repeat,
            "pad_left" => Self::PadLeft,
            "pad_right" => Self::PadRight,
            "char_at" => Self::CharAt,
            "index_of" => Self::IndexOf,
            "count_substr" => Self::CountSubstr,
            "to_string" => Self::ToString,
            "to_int" => Self::ToInt,
            "to_bool" => Self::ToBool,
            "abs" => Self::Abs,
            "max" => Self::Max,
            "min" => Self::Min,
            "pow" => Self::Pow,
            "clamp" => Self::Clamp,
            "env_get" => Self::EnvGet,
            "env_set" => Self::EnvSet,
            "input" => Self::Input,
            "input_prompt" => Self::InputPrompt,
            "args_get" => Self::ArgsGet,
            "args_len" => Self::ArgsLen,
            "time_now" => Self::TimeNow,
            "time_sleep" => Self::TimeSleep,
            "time_format" => Self::TimeFormat,
            "random_int" => Self::RandomInt,
            "range" => Self::Range,
            "exit" => Self::Exit,
            "int_array" => Self::IntArray,
            "str_array" => Self::StrArray,
            "bool_array" => Self::BoolArray,
            "push" => Self::Push,
            "pop" => Self::Pop,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::ReadText => "read_text",
            Self::WriteText => "write_text",
            Self::AppendText => "append_text",
            Self::FileExists => "file_exists",
            Self::DeleteFile => "delete_file",
            Self::HttpGet => "http_get",
            Self::HttpPost => "http_post",
            Self::HttpPut => "http_put",
            Self::HttpDelete => "http_delete",
            Self::HttpGetStatus => "http_get_status",
            Self::HttpPostJson => "http_post_json",
            Self::HttpPutJson => "http_put_json",
            Self::HttpPatch => "http_patch",
            Self::HttpGetJson => "http_get_json",
            Self::HttpGetJsonPath => "http_get_json_path",
            Self::JsonGet => "json_get",
            Self::JsonGetInt => "json_get_int",
            Self::JsonGetBool => "json_get_bool",
            Self::JsonArrayLen => "json_array_len",
            Self::JsonArrayItem => "json_array_item",
            Self::JsonKeys => "json_keys",
            Self::JsonHasKey => "json_has_key",
            Self::JsonStr => "json_str",
            Self::JsonIntVal => "json_int_val",
            Self::JsonMerge => "json_merge",
            Self::JsonPretty => "json_pretty",
            Self::JsonPath => "json_path",
            Self::JsonPathInt => "json_path_int",
            Self::JsonPathBool => "json_path_bool",
            Self::ServerBind => "server_bind",
            Self::ServerNext => "server_next",
            Self::ServerPath => "server_path",
            Self::ServerMethod => "server_method",
            Self::ServerBody => "server_body",
            Self::ServerHeader => "server_header",
            Self::ServerReply => "server_reply",
            Self::ServerReplyJson => "server_reply_json",
            Self::ServerReplyHtml => "server_reply_html",
            Self::ServerReplyWithType => "server_reply_with_type",
            Self::ServerQuery => "server_query",
            Self::DbOpen => "db_open",
            Self::DbClose => "db_close",
            Self::DbExec => "db_exec",
            Self::DbExecParam => "db_exec_param",
            Self::DbExecIntParam => "db_exec_int_param",
            Self::DbQueryStr => "db_query_str",
            Self::DbQueryInt => "db_query_int",
            Self::DbQueryParam => "db_query_param",
            Self::DbQueryIntParam => "db_query_int_param",
            Self::DbRows => "db_rows",
            Self::DbQueryJson => "db_query_json",
            Self::DbLastInsertId => "db_last_insert_id",
            Self::DbChanges => "db_changes",
            Self::Len => "len",
            Self::Concat => "concat",
            Self::Trim => "trim",
            Self::Contains => "contains",
            Self::StartsWith => "starts_with",
            Self::EndsWith => "ends_with",
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Replace => "replace",
            Self::SplitFirst => "split_first",
            Self::SplitLast => "split_last",
            Self::Substr => "substr",
            Self::Repeat => "repeat",
            Self::PadLeft => "pad_left",
            Self::PadRight => "pad_right",
            Self::CharAt => "char_at",
            Self::IndexOf => "index_of",
            Self::CountSubstr => "count_substr",
            Self::ToString => "to_string",
            Self::ToInt => "to_int",
            Self::ToBool => "to_bool",
            Self::Abs => "abs",
            Self::Max => "max",
            Self::Min => "min",
            Self::Pow => "pow",
            Self::Clamp => "clamp",
            Self::EnvGet => "env_get",
            Self::EnvSet => "env_set",
            Self::Input => "input",
            Self::InputPrompt => "input_prompt",
            Self::ArgsGet => "args_get",
            Self::ArgsLen => "args_len",
            Self::TimeNow => "time_now",
            Self::TimeSleep => "time_sleep",
            Self::TimeFormat => "time_format",
            Self::RandomInt => "random_int",
            Self::Range => "range",
            Self::Exit => "exit",
            Self::IntArray => "int_array",
            Self::StrArray => "str_array",
            Self::BoolArray => "bool_array",
            Self::Push => "push",
            Self::Pop => "pop",
        }
    }

    pub fn simple_return_type(self) -> Option<Type> {
        Some(match self {
            Self::Print
            | Self::WriteText
            | Self::AppendText
            | Self::DeleteFile
            | Self::ServerBind
            | Self::ServerReply
            | Self::ServerReplyJson
            | Self::ServerReplyHtml
            | Self::ServerReplyWithType
            | Self::DbOpen
            | Self::DbClose
            | Self::DbExec
            | Self::DbExecParam
            | Self::DbExecIntParam
            | Self::EnvSet
            | Self::TimeSleep
            | Self::Exit
            | Self::Push => Type::Unit,
            Self::ReadText
            | Self::HttpGet
            | Self::HttpPost
            | Self::HttpPut
            | Self::HttpDelete
            | Self::HttpPostJson
            | Self::HttpPutJson
            | Self::HttpPatch
            | Self::HttpGetJson
            | Self::HttpGetJsonPath
            | Self::JsonGet
            | Self::JsonArrayItem
            | Self::JsonKeys
            | Self::JsonStr
            | Self::JsonIntVal
            | Self::JsonMerge
            | Self::JsonPretty
            | Self::JsonPath
            | Self::ServerPath
            | Self::ServerMethod
            | Self::ServerBody
            | Self::ServerHeader
            | Self::ServerQuery
            | Self::DbQueryStr
            | Self::DbQueryParam
            | Self::DbQueryJson
            | Self::Concat
            | Self::Trim
            | Self::Upper
            | Self::Lower
            | Self::Replace
            | Self::SplitFirst
            | Self::SplitLast
            | Self::Substr
            | Self::Repeat
            | Self::PadLeft
            | Self::PadRight
            | Self::CharAt
            | Self::ToString
            | Self::EnvGet
            | Self::Input
            | Self::InputPrompt
            | Self::ArgsGet
            | Self::TimeFormat => Type::String,
            Self::HttpGetStatus
            | Self::JsonGetInt
            | Self::JsonArrayLen
            | Self::JsonPathInt
            | Self::DbQueryInt
            | Self::DbQueryIntParam
            | Self::DbRows
            | Self::DbLastInsertId
            | Self::DbChanges
            | Self::Len
            | Self::ToInt
            | Self::Abs
            | Self::Max
            | Self::Min
            | Self::Pow
            | Self::Clamp
            | Self::RandomInt
            | Self::TimeNow
            | Self::ArgsLen
            | Self::IndexOf
            | Self::CountSubstr => Type::Integer,
            Self::FileExists
            | Self::JsonGetBool
            | Self::JsonHasKey
            | Self::JsonPathBool
            | Self::ServerNext
            | Self::Contains
            | Self::StartsWith
            | Self::EndsWith
            | Self::ToBool => Type::Bool,
            Self::IntArray => Type::Array(Box::new(Type::Integer)),
            Self::StrArray => Type::Array(Box::new(Type::String)),
            Self::BoolArray => Type::Array(Box::new(Type::Bool)),
            Self::Range | Self::Pop => return None,
        })
    }
}
