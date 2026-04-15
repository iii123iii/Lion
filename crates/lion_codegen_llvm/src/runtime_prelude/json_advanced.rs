use super::*;

pub(crate) static __LION_JSON_CACHE: LazyLock<Mutex<Option<(String, serde_json::Value)>>> =
    LazyLock::new(|| Mutex::new(None));

pub(crate) fn __lion_parse_json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

pub(crate) fn __lion_with_json<T>(text: &str, f: impl FnOnce(&serde_json::Value) -> T) -> T {
    let mut cache = __LION_JSON_CACHE
        .lock()
        .expect("Lion JSON cache lock poisoned");
    let entry = cache.get_or_insert_with(|| (text.to_string(), __lion_parse_json(text)));
    if entry.0 != text {
        *entry = (text.to_string(), __lion_parse_json(text));
    }
    f(&entry.1)
}

pub(crate) fn __lion_json_get_adv(text: &str, key: &str) -> String {
    __lion_with_json(text, |value| match value.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    })
}

pub(crate) fn __lion_json_get_int(text: &str, key: &str) -> i64 {
    __lion_with_json(text, |value| {
        value.get(key).and_then(|value| value.as_i64()).unwrap_or(0)
    })
}

pub(crate) fn __lion_json_get_bool(text: &str, key: &str) -> bool {
    __lion_with_json(text, |value| {
        value
            .get(key)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    })
}

pub(crate) fn __lion_json_array_len(text: &str, key: &str) -> i64 {
    __lion_with_json(text, |value| {
        value
            .get(key)
            .and_then(|value| value.as_array())
            .map(|array| array.len() as i64)
            .unwrap_or(0)
    })
}

pub(crate) fn __lion_json_array_item(text: &str, key: &str, index: i64) -> String {
    if index < 0 { return String::new(); }
    __lion_with_json(text, |value| {
        match value
            .get(key)
            .and_then(|value| value.as_array())
            .and_then(|array| array.get(index as usize))
        {
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(value) => value.to_string(),
            None => String::new(),
        }
    })
}

pub(crate) fn __lion_json_keys(text: &str, index: i64) -> String {
    if index < 0 { return String::new(); }
    __lion_with_json(text, |value| {
        if let serde_json::Value::Object(map) = value {
            map.keys().nth(index as usize).cloned().unwrap_or_default()
        } else {
            String::new()
        }
    })
}

pub(crate) fn __lion_json_has_key(text: &str, key: &str) -> bool {
    __lion_with_json(text, |value| value.get(key).is_some())
}

pub(crate) fn __lion_json_str(key: &str, value: &str) -> String {
    let mut map = serde_json::Map::new();
    map.insert(key.to_string(), serde_json::Value::String(value.to_string()));
    serde_json::Value::Object(map).to_string()
}

pub(crate) fn __lion_json_int_val(key: &str, value: i64) -> String {
    let mut map = serde_json::Map::new();
    map.insert(key.to_string(), serde_json::json!(value));
    serde_json::Value::Object(map).to_string()
}

pub(crate) fn __lion_json_merge(a: &str, b: &str) -> String {
    let mut left = __lion_parse_json(a);
    if let (serde_json::Value::Object(left_map), serde_json::Value::Object(right_map)) =
        (&mut left, __lion_parse_json(b))
    {
        for (key, value) in right_map {
            left_map.insert(key, value);
        }
    }
    left.to_string()
}

pub(crate) fn __lion_json_pretty(text: &str) -> String {
    __lion_with_json(text, |value| {
        serde_json::to_string_pretty(value).unwrap_or_default()
    })
}

pub(crate) fn __lion_json_path_value<'a>(
    value: &'a serde_json::Value,
    path: &str,
) -> Option<&'a serde_json::Value> {
    let mut current = value;
    if path.is_empty() {
        return Some(current);
    }
    for segment in path.split('.') {
        if segment.is_empty() {
            continue;
        }
        if let Ok(index) = segment.parse::<usize>() {
            current = current.as_array()?.get(index)?;
        } else {
            current = current.get(segment)?;
        }
    }
    Some(current)
}

pub(crate) fn __lion_json_path(text: &str, path: &str) -> String {
    __lion_with_json(text, |parsed| match __lion_json_path_value(parsed, path) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    })
}

pub(crate) fn __lion_json_path_int(text: &str, path: &str) -> i64 {
    __lion_with_json(text, |parsed| {
        __lion_json_path_value(parsed, path)
            .and_then(|value| value.as_i64())
            .unwrap_or(0)
    })
}

pub(crate) fn __lion_json_path_bool(text: &str, path: &str) -> bool {
    __lion_with_json(text, |parsed| {
        __lion_json_path_value(parsed, path)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    })
}
