use std::fmt::Debug;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RuntimeMode {
    Standalone,
    RuntimeLinked,
}

impl RuntimeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standalone => "standalone",
            Self::RuntimeLinked => "runtime-linked",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LionServer {
    inner: Arc<Mutex<ServerState>>,
}

#[derive(Debug, Default)]
struct ServerState {
    listener: Option<TcpListener>,
    stream: Option<TcpStream>,
    method: String,
    path: String,
    body: String,
    headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct LionDb {
    inner: Arc<Mutex<Option<rusqlite::Connection>>>,
}

static GLOBAL_SERVER: OnceLock<Mutex<Option<LionServer>>> = OnceLock::new();
static GLOBAL_DB: OnceLock<Mutex<Option<LionDb>>> = OnceLock::new();

pub fn print_value<T: Debug>(value: T) {
    println!("{value:?}");
}

pub fn read_text(path: &str) -> String {
    fs::read_to_string(path).expect("read_text failed")
}

pub fn write_text(path: &str, contents: &str) {
    fs::write(path, contents).expect("write_text failed");
}

pub fn append_text(path: &str, contents: &str) {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .expect("append_text failed");
    file.write_all(contents.as_bytes())
        .expect("append_text failed");
}

pub fn file_exists(path: &str) -> bool {
    Path::new(path).exists()
}

pub fn delete_file(path: &str) {
    let _ = fs::remove_file(path);
}

pub fn http_get(url: &str) -> String {
    match ureq::get(url).call() {
        Ok(res) => res.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub fn http_post(url: &str, body: &str) -> String {
    match ureq::post(url).send_string(body) {
        Ok(res) => res.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub fn http_put(url: &str, body: &str) -> String {
    match ureq::put(url).send_string(body) {
        Ok(res) => res.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub fn http_delete(url: &str) -> String {
    match ureq::delete(url).call() {
        Ok(res) => res.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub fn http_get_status(url: &str) -> i64 {
    ureq::get(url)
        .call()
        .map(|res| res.status() as i64)
        .unwrap_or(0)
}

pub fn http_post_json(url: &str, body: &str) -> String {
    http_post(url, body)
}
pub fn http_put_json(url: &str, body: &str) -> String {
    http_put(url, body)
}
pub fn http_patch(url: &str, body: &str) -> String {
    match ureq::request("PATCH", url).send_string(body) {
        Ok(res) => res.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}
pub fn http_get_json(url: &str, key: &str) -> String {
    json_get(&http_get(url), key)
}
pub fn http_get_json_path(url: &str, path: &str) -> String {
    json_path(&http_get(url), path)
}

pub fn json_get(text: &str, key: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get(key).cloned())
        .map(stringify_json_value)
        .unwrap_or_default()
}

pub fn json_get_int(text: &str, key: &str) -> i64 {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get(key).and_then(|v| v.as_i64()))
        .unwrap_or(0)
}

pub fn json_get_bool(text: &str, key: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get(key).and_then(|v| v.as_bool()))
        .unwrap_or(false)
}

pub fn json_array_len(text: &str, key: &str) -> i64 {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get(key)
                .and_then(|v| v.as_array())
                .map(|a| a.len() as i64)
        })
        .unwrap_or(0)
}

pub fn json_array_item(text: &str, key: &str, index: i64) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get(key)
                .and_then(|v| v.as_array())
                .and_then(|a| a.get(index as usize))
                .cloned()
        })
        .map(stringify_json_value)
        .unwrap_or_default()
}

pub fn json_keys(text: &str, index: i64) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .as_object()
                .and_then(|obj| obj.keys().nth(index as usize).cloned())
        })
        .unwrap_or_default()
}

pub fn json_has_key(text: &str, key: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get(key).cloned())
        .is_some()
}

pub fn json_str(key: &str, value: &str) -> String {
    serde_json::json!({ key: value }).to_string()
}
pub fn json_int_val(key: &str, value: i64) -> String {
    serde_json::json!({ key: value }).to_string()
}
pub fn json_merge(left: &str, right: &str) -> String {
    let mut left_value = serde_json::from_str::<serde_json::Value>(left).unwrap_or_default();
    let right_value = serde_json::from_str::<serde_json::Value>(right).unwrap_or_default();
    if let (Some(left), Some(right)) = (left_value.as_object_mut(), right_value.as_object()) {
        for (key, value) in right {
            left.insert(key.clone(), value.clone());
        }
    }
    left_value.to_string()
}
pub fn json_pretty(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_default()
}
pub fn json_path(text: &str, path: &str) -> String {
    json_path_value(text, path)
        .map(stringify_json_value)
        .unwrap_or_default()
}
pub fn json_path_int(text: &str, path: &str) -> i64 {
    json_path_value(text, path)
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}
pub fn json_path_bool(text: &str, path: &str) -> bool {
    json_path_value(text, path)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn server_bind(host: &str, port: i64) -> LionServer {
    let listener = TcpListener::bind(format!("{host}:{port}")).expect("server_bind failed");
    let server = LionServer::default();
    server.inner.lock().expect("server lock").listener = Some(listener);
    *global_server_slot().lock().expect("global server lock") = Some(server.clone());
    server
}

pub fn server_next(server: LionServer) -> bool {
    let accepted = {
        let state = server.inner.lock().expect("server lock");
        state
            .listener
            .as_ref()
            .and_then(|listener| listener.accept().ok())
    };
    let Some((stream, _)) = accepted else {
        return false;
    };
    let clone = stream.try_clone().expect("clone stream");
    let mut reader = BufReader::new(clone);
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return false;
    }
    let parts: Vec<&str> = first.trim().splitn(3, ' ').collect();
    let method = parts.first().copied().unwrap_or("GET").to_string();
    let path = parts.get(1).copied().unwrap_or("/").to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.trim().split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            if key == "content-length" {
                content_length = value.parse().unwrap_or(0);
            }
            headers.push((key, value));
        }
    }
    let mut body_bytes = vec![0u8; content_length];
    let _ = reader.read_exact(&mut body_bytes);
    let mut state = server.inner.lock().expect("server lock");
    state.stream = Some(stream);
    state.method = method;
    state.path = path;
    state.body = String::from_utf8_lossy(&body_bytes).to_string();
    state.headers = headers;
    true
}

pub fn server_path(server: LionServer) -> String {
    server.inner.lock().expect("server lock").path.clone()
}
pub fn server_method(server: LionServer) -> String {
    server.inner.lock().expect("server lock").method.clone()
}
pub fn server_body(server: LionServer) -> String {
    server.inner.lock().expect("server lock").body.clone()
}
pub fn server_header(server: LionServer, name: &str) -> String {
    let name = name.to_ascii_lowercase();
    server
        .inner
        .lock()
        .expect("server lock")
        .headers
        .iter()
        .find(|(key, _)| key == &name)
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}
pub fn server_query(server: LionServer, name: &str) -> String {
    let path = server_path(server);
    let Some((_, query)) = path.split_once('?') else {
        return String::new();
    };
    for part in query.split('&') {
        if let Some((key, value)) = part.split_once('=') {
            if key == name {
                return value.to_string();
            }
        }
    }
    String::new()
}
pub fn server_reply(server: LionServer, status: i64, body: &str) {
    server_reply_with_type(server, status, "text/plain", body);
}
pub fn server_reply_json(server: LionServer, status: i64, body: &str) {
    server_reply_with_type(server, status, "application/json", body);
}
pub fn server_reply_html(server: LionServer, status: i64, body: &str) {
    server_reply_with_type(server, status, "text/html", body);
}
pub fn server_reply_with_type(server: LionServer, status: i64, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if let Some(stream) = server.inner.lock().expect("server lock").stream.as_mut() {
        let _ = stream.write_all(response.as_bytes());
    }
}

pub fn server_next_global() -> bool {
    global_server().map(server_next).unwrap_or(false)
}

pub fn server_path_global() -> String {
    global_server().map(server_path).unwrap_or_default()
}

pub fn server_method_global() -> String {
    global_server().map(server_method).unwrap_or_default()
}

pub fn server_body_global() -> String {
    global_server().map(server_body).unwrap_or_default()
}

pub fn server_header_global(name: &str) -> String {
    global_server()
        .map(|server| server_header(server, name))
        .unwrap_or_default()
}

pub fn server_query_global(name: &str) -> String {
    global_server()
        .map(|server| server_query(server, name))
        .unwrap_or_default()
}

pub fn server_reply_global(status: i64, body: &str) {
    if let Some(server) = global_server() {
        server_reply(server, status, body);
    }
}

pub fn server_reply_json_global(status: i64, body: &str) {
    if let Some(server) = global_server() {
        server_reply_json(server, status, body);
    }
}

pub fn server_reply_html_global(status: i64, body: &str) {
    if let Some(server) = global_server() {
        server_reply_html(server, status, body);
    }
}

pub fn server_reply_with_type_global(status: i64, content_type: &str, body: &str) {
    if let Some(server) = global_server() {
        server_reply_with_type(server, status, content_type, body);
    }
}

pub fn db_open(path: &str) -> LionDb {
    let db = LionDb::default();
    *db.inner.lock().expect("db lock") =
        Some(rusqlite::Connection::open(path).expect("db_open failed"));
    *global_db_slot().lock().expect("global db lock") = Some(db.clone());
    db
}
pub fn db_close(db: LionDb) {
    *db.inner.lock().expect("db lock") = None;
}
pub fn db_exec(db: LionDb, sql: &str) {
    with_db(&db, |conn| conn.execute_batch(sql).expect("db_exec failed"));
}
pub fn db_exec_param(db: LionDb, sql: &str, param: &str) {
    with_db(&db, |conn| {
        conn.execute(sql, [param]).expect("db_exec_param failed");
    });
}
pub fn db_exec_int_param(db: LionDb, sql: &str, param: i64) {
    with_db(&db, |conn| {
        conn.execute(sql, [param])
            .expect("db_exec_int_param failed");
    });
}
pub fn db_query_str(db: LionDb, sql: &str) -> String {
    with_db_ret(&db, |conn| {
        conn.query_row(sql, [], |row| row.get::<_, String>(0))
            .unwrap_or_default()
    })
}
pub fn db_query_int(db: LionDb, sql: &str) -> i64 {
    with_db_ret(&db, |conn| {
        conn.query_row(sql, [], |row| row.get::<_, i64>(0))
            .unwrap_or(0)
    })
}
pub fn db_query_param(db: LionDb, sql: &str, param: &str) -> String {
    with_db_ret(&db, |conn| {
        conn.query_row(sql, [param], |row| row.get::<_, String>(0))
            .unwrap_or_default()
    })
}
pub fn db_query_int_param(db: LionDb, sql: &str, param: &str) -> i64 {
    with_db_ret(&db, |conn| {
        conn.query_row(sql, [param], |row| row.get::<_, i64>(0))
            .unwrap_or(0)
    })
}
pub fn db_rows(db: LionDb, sql: &str) -> i64 {
    db_query_int(db, sql)
}
pub fn db_query_json(db: LionDb, sql: &str) -> String {
    with_db_ret(&db, |conn| {
        conn.query_row(sql, [], |row| row.get::<_, String>(0))
            .unwrap_or_default()
    })
}
pub fn db_last_insert_id(db: LionDb) -> i64 {
    with_db_ret(&db, |conn| conn.last_insert_rowid())
}
pub fn db_changes(db: LionDb) -> i64 {
    with_db_ret(&db, |conn| conn.changes() as i64)
}

pub fn db_close_global() {
    if let Some(db) = global_db() {
        db_close(db);
    }
}

pub fn db_exec_global(sql: &str) {
    if let Some(db) = global_db() {
        db_exec(db, sql);
    }
}
pub fn db_exec_param_global(sql: &str, param: &str) {
    if let Some(db) = global_db() {
        db_exec_param(db, sql, param);
    }
}
pub fn db_exec_int_param_global(sql: &str, param: i64) {
    if let Some(db) = global_db() {
        db_exec_int_param(db, sql, param);
    }
}
pub fn db_query_str_global(sql: &str) -> String {
    global_db()
        .map(|db| db_query_str(db, sql))
        .unwrap_or_default()
}
pub fn db_query_int_global(sql: &str) -> i64 {
    global_db().map(|db| db_query_int(db, sql)).unwrap_or(0)
}
pub fn db_query_param_global(sql: &str, param: &str) -> String {
    global_db()
        .map(|db| db_query_param(db, sql, param))
        .unwrap_or_default()
}
pub fn db_query_int_param_global(sql: &str, param: &str) -> i64 {
    global_db()
        .map(|db| db_query_int_param(db, sql, param))
        .unwrap_or(0)
}
pub fn db_rows_global(sql: &str) -> i64 {
    global_db().map(|db| db_rows(db, sql)).unwrap_or(0)
}
pub fn db_query_json_global(sql: &str) -> String {
    global_db()
        .map(|db| db_query_json(db, sql))
        .unwrap_or_default()
}
pub fn db_last_insert_id_global() -> i64 {
    global_db().map(db_last_insert_id).unwrap_or(0)
}
pub fn db_changes_global() -> i64 {
    global_db().map(db_changes).unwrap_or(0)
}

pub fn len_value<T>(value: &T) -> i64
where
    T: LenValue,
{
    value.len_value()
}
pub fn concat(left: &str, right: &str) -> String {
    let mut out = String::with_capacity(left.len() + right.len());
    out.push_str(left);
    out.push_str(right);
    out
}
pub fn concat3(first: &str, second: &str, third: &str) -> String {
    let mut out = String::with_capacity(first.len() + second.len() + third.len());
    out.push_str(first);
    out.push_str(second);
    out.push_str(third);
    out
}
pub fn concat_many(parts: &[&str]) -> String {
    let mut out = String::with_capacity(parts.iter().map(|part| part.len()).sum());
    for part in parts {
        out.push_str(part);
    }
    out
}
pub fn join_str_array(items: &[String], sep: &str) -> String {
    items.join(sep)
}
pub fn trim(value: &str) -> String {
    value.trim().to_string()
}
pub fn contains(value: &str, needle: &str) -> bool {
    value.contains(needle)
}
pub fn starts_with(value: &str, prefix: &str) -> bool {
    value.starts_with(prefix)
}
pub fn ends_with(value: &str, suffix: &str) -> bool {
    value.ends_with(suffix)
}
pub fn upper(value: &str) -> String {
    value.to_uppercase()
}
pub fn lower(value: &str) -> String {
    value.to_lowercase()
}
pub fn replace(value: &str, from: &str, to: &str) -> String {
    value.replace(from, to)
}
pub fn split_first(value: &str, delim: &str) -> String {
    value
        .split_once(delim)
        .map(|(left, _)| left.to_string())
        .unwrap_or_default()
}
pub fn split_last(value: &str, delim: &str) -> String {
    value
        .rsplit_once(delim)
        .map(|(_, right)| right.to_string())
        .unwrap_or_default()
}
pub fn substr(value: &str, start: i64, end: i64) -> String {
    value
        .chars()
        .skip(start as usize)
        .take((end - start).max(0) as usize)
        .collect()
}
pub fn repeat(value: &str, count: i64) -> String {
    value.repeat(count.max(0) as usize)
}
pub fn pad_left(value: &str, width: i64, fill: &str) -> String {
    if value.len() >= width as usize {
        value.to_string()
    } else {
        format!("{}{}", fill.repeat(width as usize - value.len()), value)
    }
}
pub fn pad_right(value: &str, width: i64, fill: &str) -> String {
    if value.len() >= width as usize {
        value.to_string()
    } else {
        format!("{}{}", value, fill.repeat(width as usize - value.len()))
    }
}
pub fn char_at(value: &str, index: i64) -> String {
    value
        .chars()
        .nth(index as usize)
        .map(|ch| ch.to_string())
        .unwrap_or_default()
}
pub fn index_of(value: &str, needle: &str) -> i64 {
    value.find(needle).map(|index| index as i64).unwrap_or(-1)
}
pub fn count_substr(value: &str, needle: &str) -> i64 {
    if needle.is_empty() {
        0
    } else {
        value.matches(needle).count() as i64
    }
}
pub fn to_string_value<T: Debug>(value: T) -> String {
    format!("{value:?}")
}
pub fn to_int<T: ToString>(value: T) -> i64 {
    value.to_string().parse().unwrap_or(0)
}
pub fn to_bool(value: &str) -> bool {
    value.parse().unwrap_or(false)
}
pub fn abs(value: i64) -> i64 {
    value.abs()
}
pub fn max(left: i64, right: i64) -> i64 {
    left.max(right)
}
pub fn min(left: i64, right: i64) -> i64 {
    left.min(right)
}
pub fn pow(base: i64, exp: i64) -> i64 {
    base.pow(exp.max(0) as u32)
}
pub fn clamp(value: i64, min_value: i64, max_value: i64) -> i64 {
    value.clamp(min_value, max_value)
}
pub fn env_get(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}
pub fn env_set(name: &str, value: &str) {
    unsafe {
        std::env::set_var(name, value);
    }
}
pub fn input() -> String {
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim_end().to_string()
}
pub fn input_prompt(prompt: &str) -> String {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    input()
}
pub fn args_get(index: i64) -> String {
    std::env::args().nth(index as usize).unwrap_or_default()
}
pub fn args_len() -> i64 {
    std::env::args().count() as i64
}
pub fn time_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub fn time_sleep(ms: i64) {
    std::thread::sleep(std::time::Duration::from_millis(ms.max(0) as u64));
}
pub fn time_format(secs: i64) -> String {
    secs.to_string()
}
pub fn random_int(min: i64, max: i64) -> i64 {
    min + (time_now() % (max - min + 1).max(1))
}
pub fn range(start: i64, end: Option<String>) -> Vec<i64> {
    match end.and_then(|value| value.parse::<i64>().ok()) {
        Some(end) => (start..end).collect(),
        None => (0..start).collect(),
    }
}
pub fn exit(code: i64) -> ! {
    std::process::exit(code as i32)
}
pub fn int_array() -> Vec<i64> {
    Vec::new()
}
pub fn str_array() -> Vec<String> {
    Vec::new()
}
pub fn bool_array() -> Vec<bool> {
    Vec::new()
}
pub fn push<T>(items: &mut Vec<T>, value: T) {
    items.push(value);
}
pub fn pop<T: Default>(items: &mut Vec<T>) -> T {
    items.pop().unwrap_or_default()
}

pub trait LenValue {
    fn len_value(&self) -> i64;
}
impl LenValue for String {
    fn len_value(&self) -> i64 {
        self.len() as i64
    }
}
impl<T> LenValue for Vec<T> {
    fn len_value(&self) -> i64 {
        self.len() as i64
    }
}

fn stringify_json_value(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(value) => value,
        other => other.to_string(),
    }
}

fn json_path_value(text: &str, path: &str) -> Option<serde_json::Value> {
    let mut value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    for segment in path.split('.') {
        value = value.get(segment)?.clone();
    }
    Some(value)
}

fn with_db(db: &LionDb, f: impl FnOnce(&rusqlite::Connection)) {
    let guard = db.inner.lock().expect("db lock");
    let conn = guard.as_ref().expect("db not open");
    f(conn);
}

fn with_db_ret<T>(db: &LionDb, f: impl FnOnce(&rusqlite::Connection) -> T) -> T {
    let guard = db.inner.lock().expect("db lock");
    let conn = guard.as_ref().expect("db not open");
    f(conn)
}

fn global_server_slot() -> &'static Mutex<Option<LionServer>> {
    GLOBAL_SERVER.get_or_init(|| Mutex::new(None))
}

fn global_server() -> Option<LionServer> {
    global_server_slot()
        .lock()
        .expect("global server lock")
        .clone()
}

fn global_db_slot() -> &'static Mutex<Option<LionDb>> {
    GLOBAL_DB.get_or_init(|| Mutex::new(None))
}

fn global_db() -> Option<LionDb> {
    global_db_slot().lock().expect("global db lock").clone()
}
