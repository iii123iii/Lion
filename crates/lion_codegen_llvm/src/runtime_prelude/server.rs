use super::*;

struct __LionServerState {
    listener: Option<TcpListener>,
    stream: Option<ServerStream>,
    method: String,
    path: String,
    body: String,
    headers: Vec<(String, String)>,
}

impl Default for __LionServerState {
    fn default() -> Self {
        Self {
            listener: None,
            stream: None,
            method: String::new(),
            path: String::new(),
            body: String::new(),
            headers: Vec::new(),
        }
    }
}

pub(crate) static __LION_SERVER_STATE: LazyLock<Mutex<__LionServerState>> =
    LazyLock::new(|| Mutex::new(__LionServerState::default()));

pub(crate) fn __lion_server_bind(host: &str, port: i64) {
    let address = format!("{host}:{port}");
    let listener = TcpListener::bind(&address).expect("server_bind: could not bind");
    println!("Lion server listening on http://{address}");
    __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .listener = Some(listener);
}

pub(crate) fn __lion_server_next() -> bool {
    let accepted = {
        let state = __LION_SERVER_STATE
            .lock()
            .expect("Lion server state lock poisoned");
        state
            .listener
            .as_ref()
            .expect("call server_bind first")
            .accept()
            .ok()
    };
    let Some((stream, _)) = accepted else {
        return false;
    };
    let clone = stream.try_clone().expect("server stream clone failed");
    let mut reader = BufReader::new(clone);
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        __LION_SERVER_STATE
            .lock()
            .expect("Lion server state lock poisoned")
            .stream = None;
        return false;
    }
    let parts: Vec<&str> = first.trim().splitn(3, ' ').collect();
    if parts.len() < 2 {
        __LION_SERVER_STATE
            .lock()
            .expect("Lion server state lock poisoned")
            .stream = None;
        return false;
    }
    let method = parts.first().copied().unwrap_or("GET").to_string();
    let path = parts.get(1).copied().unwrap_or("/").to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let lowered = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            if lowered == "content-length" {
                content_length = value.parse().unwrap_or(0);
            }
            headers.push((lowered, value));
        }
    }
    let mut body_bytes = vec![0u8; content_length];
    if reader.read_exact(&mut body_bytes).is_err() {
        __LION_SERVER_STATE
            .lock()
            .expect("Lion server state lock poisoned")
            .stream = None;
        return false;
    }
    let body = String::from_utf8_lossy(&body_bytes).to_string();
    let mut state = __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned");
    state.method = method;
    state.path = path;
    state.body = body;
    state.headers = headers;
    state.stream = Some(stream);
    true
}

pub(crate) fn __lion_server_path() -> String {
    __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .path
        .clone()
}

pub(crate) fn __lion_server_method() -> String {
    __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .method
        .clone()
}

pub(crate) fn __lion_server_body() -> String {
    __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .body
        .clone()
}

pub(crate) fn __lion_server_header(name: &str) -> String {
    let expected = name.trim().to_ascii_lowercase();
    __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .headers
        .iter()
        .find(|(k, _)| k == &expected)
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

pub(crate) fn __lion_server_query(name: &str) -> String {
    fn __lion_percent_decode(value: &str) -> String {
        let bytes = value.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut index = 0usize;
        while index < bytes.len() {
            match bytes[index] {
                b'+' => {
                    decoded.push(b' ');
                    index += 1;
                }
                b'%' if index + 2 < bytes.len() => {
                    let hex = &value[index + 1..index + 3];
                    match u8::from_str_radix(hex, 16) {
                        Ok(byte) => {
                            decoded.push(byte);
                            index += 3;
                        }
                        Err(_) => {
                            decoded.push(bytes[index]);
                            index += 1;
                        }
                    }
                }
                byte => {
                    decoded.push(byte);
                    index += 1;
                }
            }
        }
        String::from_utf8_lossy(&decoded).to_string()
    }

    let path = __lion_server_path();
    let Some((_, query)) = path.split_once('?') else {
        return String::new();
    };
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=') {
            if key == name {
                return __lion_percent_decode(value);
            }
        } else if pair == name {
            return String::new();
        }
    }
    String::new()
}

pub(crate) fn __lion_server_send(status: i64, content_type: &str, body: &str) {
    let status_text = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let response = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if let Some(stream) = __LION_SERVER_STATE
        .lock()
        .expect("Lion server state lock poisoned")
        .stream
        .as_mut()
    {
        stream.write_all(response.as_bytes()).ok();
    }
}

pub(crate) fn __lion_server_reply(status: i64, body: &str) {
    __lion_server_send(status, "text/plain", body);
}

pub(crate) fn __lion_server_reply_json(status: i64, body: &str) {
    __lion_server_send(status, "application/json", body);
}

pub(crate) fn __lion_server_reply_html(status: i64, body: &str) {
    __lion_server_send(status, "text/html", body);
}

pub(crate) fn __lion_server_reply_with_type(status: i64, content_type: &str, body: &str) {
    __lion_server_send(status, content_type, body);
}
