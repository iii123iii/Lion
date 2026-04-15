use super::*;

pub(crate) fn __lion_ureq_body(r: Result<ureq::Response, ureq::Error>) -> String {
    match r {
        Ok(resp) => resp.into_string().unwrap_or_default(),
        Err(ureq::Error::Status(_, resp)) => resp.into_string().unwrap_or_default(),
        Err(_) => String::new(),
    }
}

pub(crate) fn __lion_http_put(url: &str, body: &str) -> String {
    __lion_ureq_body(ureq::put(url).send_string(body))
}

pub(crate) fn __lion_http_delete(url: &str) -> String {
    __lion_ureq_body(ureq::delete(url).call())
}

pub(crate) fn __lion_http_get_status(url: &str) -> i64 {
    match ureq::get(url).call() {
        Ok(response) => response.status() as i64,
        Err(ureq::Error::Status(code, _)) => code as i64,
        Err(_) => 0,
    }
}

pub(crate) fn __lion_http_post_json(url: &str, body: &str) -> String {
    __lion_ureq_body(
        ureq::post(url)
            .set("Content-Type", "application/json")
            .send_string(body),
    )
}

pub(crate) fn __lion_http_put_json(url: &str, body: &str) -> String {
    __lion_ureq_body(
        ureq::put(url)
            .set("Content-Type", "application/json")
            .send_string(body),
    )
}

pub(crate) fn __lion_http_patch(url: &str, body: &str) -> String {
    __lion_ureq_body(ureq::request("PATCH", url).send_string(body))
}
