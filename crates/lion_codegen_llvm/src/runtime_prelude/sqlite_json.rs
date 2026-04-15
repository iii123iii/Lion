use super::*;

pub(crate) fn __lion_db_query_json(sql: &str) -> String {
    let db = __LION_DB.lock().expect("Lion DB state lock poisoned");
    let conn = db.conn.as_ref().expect("call db_open first");
    let mut stmt = conn
        .prepare_cached(sql)
        .expect("db_query_json prepare failed");
    let names: Vec<String> = stmt
        .column_names()
        .iter()
        .map(|name: &&str| (*name).to_owned())
        .collect();
    let mut rows = stmt.query([]).expect("db_query_json query failed");
    let Some(row): Option<&rusqlite::Row<'_>> =
        rows.next().expect("db_query_json row fetch failed")
    else {
        return String::new();
    };
    let mut map = serde_json::Map::new();
    for (index, name) in names.iter().enumerate() {
        let index: usize = index;
        let value = match row.get_ref(index) {
            Ok(rusqlite::types::ValueRef::Null) => serde_json::Value::Null,
            Ok(rusqlite::types::ValueRef::Integer(value)) => serde_json::json!(value),
            Ok(rusqlite::types::ValueRef::Real(value)) => serde_json::json!(value),
            Ok(rusqlite::types::ValueRef::Text(value)) => {
                serde_json::Value::String(String::from_utf8_lossy(value).to_string())
            }
            Ok(rusqlite::types::ValueRef::Blob(_)) => {
                serde_json::Value::String("<blob>".to_string())
            }
            Err(_) => serde_json::Value::Null,
        };
        map.insert(name.to_owned(), value);
    }
    serde_json::Value::Object(map).to_string()
}
