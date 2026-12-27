//! Serves frontend `dist` assets embedded into the binary when `--features embed-frontend` is enabled.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use crate::modules::system::repositories::SiteSettingsRepository;
use crate::shared::text::escape_html;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const INDEX: &str = "index.html";

pub const IS_EMBEDDED: bool = cfg!(feature = "embed-frontend");

pub fn serve_embedded(uri: &Uri, site: &SiteSettingsRepository) -> Response {
    let raw_path = uri.path();

    // Never serve SPA index.html for unknown /api/* routes.
    if raw_path == "/api" || raw_path.starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }

    let trimmed = raw_path.trim_start_matches('/');
    let lookup = if trimmed.is_empty() { INDEX } else { trimmed };

    if lookup == INDEX {
        return index_response(site);
    }
    if let Some((_, bytes, mime)) = find_asset(lookup) {
        return asset_response(bytes, mime, lookup.starts_with("assets/"));
    }

    // If path looks like a missing static file (has an extension), return 404.
    let last_segment = lookup.rsplit('/').next().unwrap_or("");
    if last_segment.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }

    // SPA client-side route fallback -> index.html.
    index_response(site)
}

/// The page with the name of the site as its title, so that tabs and link previews show it
/// before any script runs.
fn index_response(site: &SiteSettingsRepository) -> Response {
    let Some((_, bytes, mime)) = find_asset(INDEX) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let name = site.load().unwrap_or_default().site_name;
    let page = with_title(&String::from_utf8_lossy(bytes), &name);
    respond(Body::from(page), mime, "no-cache")
}

fn with_title(page: &str, title: &str) -> String {
    let Some((before, rest)) = page.split_once("<title>") else {
        return page.to_string();
    };
    let Some((_, after)) = rest.split_once("</title>") else {
        return page.to_string();
    };
    format!("{before}<title>{}</title>{after}", escape_html(title))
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
    respond(Body::from(bytes), mime, cache)
}

fn respond(body: Body, mime: &'static str, cache: &'static str) -> Response {
    let mut resp = Response::new(body);
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_is_the_name_of_the_site() {
        let page = "<head><title>Thorn</title></head><body>x</body>";
        assert_eq!(
            with_title(page, "A & <b>"),
            "<head><title>A &amp; &lt;b&gt;</title></head><body>x</body>"
        );
        assert_eq!(with_title("<body></body>", "A"), "<body></body>");
    }
}
