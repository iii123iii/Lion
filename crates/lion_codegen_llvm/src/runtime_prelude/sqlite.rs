use super::*;

pub(crate) struct __LionDbState {
    pub(crate) conn: Option<rusqlite::Connection>,
}

impl Default for __LionDbState {
    fn default() -> Self {
        Self { conn: None }
    }
}

pub(crate) static __LION_DB: LazyLock<Mutex<__LionDbState>> =
    LazyLock::new(|| Mutex::new(__LionDbState::default()));

pub(crate) fn __lion_db_open(path: &str) {
    let conn = rusqlite::Connection::open(path).expect("db_open failed");
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
        .ok();
    __LION_DB
        .lock()
        .expect("Lion DB state lock poisoned")
        .conn = Some(conn);
}

pub(crate) fn __lion_db_close() {
    __LION_DB.lock().expect("Lion DB state lock poisoned").conn = None;
}

pub(crate) fn __lion_db_exec(sql: &str) {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .execute_batch(sql)
        .expect("db_exec failed");
}

pub(crate) fn __lion_db_exec_param(sql: &str, param: &str) {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .execute(sql, [param])
        .expect("db_exec_param failed");
}

pub(crate) fn __lion_db_exec_int_param(sql: &str, param: i64) {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .execute(sql, [param])
        .expect("db_exec_int_param failed");
}

pub(crate) fn __lion_db_query_str(sql: &str) -> String {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .query_row(sql, [], |row| row.get::<_, String>(0))
        .unwrap_or_default()
}

pub(crate) fn __lion_db_query_int(sql: &str) -> i64 {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .query_row(sql, [], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
}

pub(crate) fn __lion_db_query_param(sql: &str, param: &str) -> String {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .query_row(sql, [param], |row| row.get::<_, String>(0))
        .unwrap_or_default()
}

pub(crate) fn __lion_db_query_int_param(sql: &str, param: &str) -> i64 {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .query_row(sql, [param], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
}

pub(crate) fn __lion_db_rows(sql: &str) -> i64 {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    db.conn
        .as_ref()
        .expect("call db_open first")
        .query_row(sql, [], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
}

pub(crate) fn __lion_db_last_insert_id() -> i64 {
    __LION_DB
        .lock()
        .expect("Lion DB state lock poisoned")
        .conn
        .as_ref()
        .expect("call db_open first")
        .last_insert_rowid()
}

pub(crate) fn __lion_db_changes() -> i64 {
    __LION_DB
        .lock()
        .expect("Lion DB state lock poisoned")
        .conn
        .as_ref()
        .expect("call db_open first")
        .changes() as i64
}
