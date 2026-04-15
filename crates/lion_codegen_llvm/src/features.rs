use lion_mir::{MirExpr, MirExprKind, MirProgram, MirVisitor};
use lion_types::Builtin;

#[derive(Debug, Default, Clone)]
pub struct FeatureSet {
    pub read_text: bool,
    pub write_text: bool,
    pub append_text: bool,
    pub file_ops: bool,
    pub http_get: bool,
    pub http_post: bool,
    pub json_get: bool,
    pub http_get_json: bool,
    pub server: bool,
    pub util_input: bool,
    pub util_env: bool,
    pub util_time: bool,
    pub util_random: bool,
    pub http_extended: bool,
    pub json_advanced: bool,
    pub sqlite: bool,
}

pub fn detect_features(program: &MirProgram) -> FeatureSet {
    let mut detector = FeatureDetector::default();
    detector.visit_program(program);
    detector.features
}

#[derive(Default)]
struct FeatureDetector {
    features: FeatureSet,
}

impl MirVisitor for FeatureDetector {
    fn visit_expr(&mut self, expr: &MirExpr) {
        if let MirExprKind::Call { callee, .. } = &expr.kind {
            match Builtin::parse(callee) {
                Some(Builtin::ReadText) => self.features.read_text = true,
                Some(Builtin::WriteText) => self.features.write_text = true,
                Some(Builtin::AppendText) => self.features.append_text = true,
                Some(Builtin::FileExists | Builtin::DeleteFile) => self.features.file_ops = true,
                Some(Builtin::HttpGet) => self.features.http_get = true,
                Some(Builtin::HttpPost) => self.features.http_post = true,
                Some(Builtin::JsonGet) => self.features.json_get = true,
                Some(Builtin::HttpGetJson) => {
                    self.features.http_get = true;
                    self.features.json_get = true;
                    self.features.http_get_json = true;
                }
                Some(
                    Builtin::HttpPut
                    | Builtin::HttpDelete
                    | Builtin::HttpGetStatus
                    | Builtin::HttpPostJson
                    | Builtin::HttpPutJson
                    | Builtin::HttpPatch,
                ) => self.features.http_extended = true,
                Some(Builtin::HttpGetJsonPath) => {
                    self.features.http_get = true;
                    self.features.json_advanced = true;
                }
                Some(
                    Builtin::JsonGetInt
                    | Builtin::JsonGetBool
                    | Builtin::JsonArrayLen
                    | Builtin::JsonArrayItem
                    | Builtin::JsonKeys
                    | Builtin::JsonHasKey
                    | Builtin::JsonStr
                    | Builtin::JsonIntVal
                    | Builtin::JsonMerge
                    | Builtin::JsonPretty
                    | Builtin::JsonPath
                    | Builtin::JsonPathInt
                    | Builtin::JsonPathBool,
                ) => self.features.json_advanced = true,
                Some(
                    Builtin::ServerBind
                    | Builtin::ServerNext
                    | Builtin::ServerPath
                    | Builtin::ServerMethod
                    | Builtin::ServerBody
                    | Builtin::ServerHeader
                    | Builtin::ServerReply
                    | Builtin::ServerReplyJson
                    | Builtin::ServerReplyHtml
                    | Builtin::ServerReplyWithType
                    | Builtin::ServerQuery,
                ) => self.features.server = true,
                Some(Builtin::DbQueryJson) => {
                    self.features.sqlite = true;
                    self.features.json_advanced = true;
                }
                Some(
                    Builtin::DbOpen
                    | Builtin::DbClose
                    | Builtin::DbExec
                    | Builtin::DbExecParam
                    | Builtin::DbExecIntParam
                    | Builtin::DbQueryStr
                    | Builtin::DbQueryInt
                    | Builtin::DbQueryParam
                    | Builtin::DbQueryIntParam
                    | Builtin::DbRows
                    | Builtin::DbLastInsertId
                    | Builtin::DbChanges,
                ) => self.features.sqlite = true,
                Some(Builtin::Input | Builtin::InputPrompt) => self.features.util_input = true,
                Some(Builtin::EnvGet | Builtin::EnvSet | Builtin::ArgsGet | Builtin::ArgsLen) => {
                    self.features.util_env = true
                }
                Some(Builtin::TimeNow | Builtin::TimeSleep | Builtin::TimeFormat) => {
                    self.features.util_time = true
                }
                Some(Builtin::RandomInt) => self.features.util_random = true,
                _ => {}
            }
        }

        lion_mir::walk_expr(self, expr);
    }
}
