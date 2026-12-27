use axum::http::{HeaderMap, HeaderValue, header};

/// The cookie `name` of a request.
pub fn get<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// Whether the browser reaches the panel over HTTPS, as the page itself says: a proxy in
/// front may well talk plain HTTP to us.
pub fn over_https(headers: &HeaderMap) -> bool {
    headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|o| o.starts_with("https://"))
}

/// Whether a request comes from one of the panel's own pages. Browsers say so by
/// themselves on HTTPS; other programs have no cookies to abuse.
pub fn same_origin(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .is_none_or(|v| v == HeaderValue::from_static("same-origin"))
}
