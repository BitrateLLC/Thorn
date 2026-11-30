//! Serves frontend `dist` assets embedded into the binary when `--features embed-frontend` is enabled.

use axum::Json;
use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub const IS_EMBEDDED: bool = cfg!(feature = "embed-frontend");

pub async fn serve_embedded(uri: Uri) -> Response {
    let raw_path = uri.path();

    // Never serve SPA index.html for unknown /api/* routes.
    if raw_path == "/api" || raw_path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "endpoint not found" })),
        )
            .into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    let lookup = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };

    if let Some((_, bytes, mime)) = find_asset(lookup) {
        return asset_response(bytes, mime, lookup.starts_with("assets/"));
    }

    // If path looks like a missing static file (has an extension), return 404.
    let last_segment = lookup.rsplit('/').next().unwrap_or("");
    if last_segment.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }

    // SPA client-side route fallback -> index.html.
    if let Some((_, bytes, mime)) = find_asset("index.html") {
        return asset_response(bytes, mime, false);
    }

    StatusCode::NOT_FOUND.into_response()
}

fn find_asset(path: &str) -> Option<&'static (&'static str, &'static [u8], &'static str)> {
    EMBEDDED_FILES
        .binary_search_by_key(&path, |entry| entry.0)
        .ok()
        .map(|idx| &EMBEDDED_FILES[idx])
}

fn asset_response(bytes: &'static [u8], mime: &'static str, immutable: bool) -> Response {
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut resp = Response::new(Body::from(bytes));
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    resp
}
