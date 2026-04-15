use super::*;

pub(crate) fn __lion_http_find_header_end(response: &[u8]) -> Option<usize> {
    response.windows(4).position(|window| window == b"\r\n\r\n")
}

pub(crate) fn __lion_http_decode_chunked(body: &[u8]) -> Option<Vec<u8>> {
    let mut offset = 0usize;
    let mut decoded = Vec::new();
    loop {
        let line_end = body[offset..]
            .windows(2)
            .position(|window| window == b"\r\n")?
            + offset;
        let size_line = std::str::from_utf8(&body[offset..line_end]).ok()?;
        let size_hex = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_hex, 16).ok()?;
        offset = line_end + 2;
        if body.len() < offset + size + 2 {
            return None;
        }
        decoded.extend_from_slice(&body[offset..offset + size]);
        offset += size;
        if &body[offset..offset + 2] != b"\r\n" {
            return None;
        }
        offset += 2;
        if size == 0 {
            return Some(decoded);
        }
    }
}

pub(crate) fn __lion_http_request(method: &str, url: &str, body: Option<&str>) -> String {
    let stripped = url
        .strip_prefix("http://")
        .expect("Lion HTTP builtins currently support http:// URLs only");
    let (authority, path) = match stripped.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (stripped, "/".to_string()),
    };
    let address = if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{}:80", authority)
    };
    let mut stream = TcpStream::connect(&address).expect("Lion HTTP could not connect");
    let req_body = body.unwrap_or("");
    let request = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        method,
        path,
        authority,
        req_body.len(),
        req_body
    );
    stream
        .write_all(request.as_bytes())
        .expect("Lion HTTP write failed");
    let mut response = Vec::new();
    stream.read_to_end(&mut response).expect("Lion HTTP read failed");
    let Some(header_end) = __lion_http_find_header_end(&response) else {
        return String::from_utf8_lossy(&response).to_string();
    };
    let header_bytes = &response[..header_end];
    let body_bytes = &response[header_end + 4..];
    let header_text = String::from_utf8_lossy(header_bytes);
    let is_chunked = header_text.lines().skip(1).any(|line| {
        line.split_once(':')
            .map(|(name, value)| {
                name.trim().eq_ignore_ascii_case("Transfer-Encoding")
                    && value.to_ascii_lowercase().contains("chunked")
            })
            .unwrap_or(false)
    });
    let body = if is_chunked {
        __lion_http_decode_chunked(body_bytes).unwrap_or_else(|| body_bytes.to_vec())
    } else {
        body_bytes.to_vec()
    };
    String::from_utf8_lossy(&body).to_string()
}

pub(crate) fn __lion_http_get(url: &str) -> String {
    __lion_http_request("GET", url, None)
}

pub(crate) fn __lion_http_post(url: &str, body: &str) -> String {
    __lion_http_request("POST", url, Some(body))
}
