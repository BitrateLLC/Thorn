//! Headers that tell browsers what the panel's pages may do and where they may show up.

use axum::extract::Request;
use axum::http::{HeaderName, HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

/// Scripts come from the panel itself, Turnstile and Telegram's login; one that got into a
/// page some other way does not run. No other site may show the panel in a frame.
const POLICY: &str = "default-src 'self'; \
    script-src 'self' https://challenges.cloudflare.com https://telegram.org; \
    style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: https: http:; \
    font-src 'self' data:; \
    connect-src 'self' https://oauth.telegram.org; \
    worker-src 'self' blob:; \
    frame-src 'self' https://challenges.cloudflare.com https://oauth.telegram.org; \
    object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

pub async fn headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    let page = headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"text/html"));
    let mut set = |name: HeaderName, value: &'static str| {
        headers.insert(name, HeaderValue::from_static(value));
    };
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    // Addresses can hold secrets, such as the one in an unsubscribe link: other sites only
    // learn the domain, which Telegram's login goes by.
    set(header::REFERRER_POLICY, "strict-origin-when-cross-origin");
    if page {
        set(header::CONTENT_SECURITY_POLICY, POLICY);
        set(header::X_FRAME_OPTIONS, "DENY");
    }
    resp
}
