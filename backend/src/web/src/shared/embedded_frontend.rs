//! Serves frontend `dist` assets embedded into the binary when `--features embed-frontend` is enabled.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

use crate::modules::system::repositories::SiteSettingsRepository;
use crate::shared::text::escape_html;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const INDEX: &str = "index.html";
const ADMIN_INDEX: &str = "admin/index.html";

/// The front end is two apps: the admin console under `/admin`, and the public site with
/// the user center everywhere else.
fn page_of(path: &str) -> &'static str {
    if path == "admin" || path.starts_with("admin/") {
        ADMIN_INDEX
    } else {
        INDEX
    }
}

pub const IS_EMBEDDED: bool = cfg!(feature = "embed-frontend");

pub fn serve_embedded(uri: &Uri, headers: &HeaderMap, site: &SiteSettingsRepository) -> Response {
    let raw_path = uri.path();

    // Never serve SPA index.html for unknown /api/* routes.
    if raw_path == "/api" || raw_path.starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }

    let lookup = raw_path.trim_start_matches('/');
    if lookup == INDEX || lookup == ADMIN_INDEX {
        return page_response(page_of(lookup), site);
    }
    if let Some((_, bytes, mime)) = find_asset(lookup) {
        let mut resp = asset_response(bytes, mime, lookup.starts_with("assets/"));
        // The build leaves compressed copies next to scripts and styles.
        let compressed = [("br", ".br"), ("gzip", ".gz")]
            .into_iter()
            .filter(|(coding, _)| accepts(headers, coding))
            .find_map(|(coding, ext)| Some((coding, find_asset(&format!("{lookup}{ext}"))?.1)));
        if let Some((coding, bytes)) = compressed {
            *resp.body_mut() = Body::from(bytes);
            resp.headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static(coding));
        }
        resp.headers_mut()
            .insert(header::VARY, HeaderValue::from_static("accept-encoding"));
        return resp;
    }

    // If path looks like a missing static file (has an extension), return 404.
    let last_segment = lookup.rsplit('/').next().unwrap_or("");
    if last_segment.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Any other address is a page of one of the apps, which finds out itself what to show.
    page_response(page_of(lookup), site)
}

/// The page with the name of the site as its title, so that tabs and link previews show it
/// before any script runs.
fn page_response(file: &str, site: &SiteSettingsRepository) -> Response {
    let Some((_, bytes, mime)) = find_asset(file) else {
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

/// Whether the browser takes this content coding; `;q=0` rules one out.
fn accepts(headers: &HeaderMap, coding: &str) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|item| {
            let mut parts = item.split(';').map(str::trim);
            let named = parts.next().is_some_and(|c| c.eq_ignore_ascii_case(coding));
            named
                && !parts
                    .filter_map(|p| p.strip_prefix("q="))
                    .any(|q| q.parse() == Ok(0.0))
        })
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

    #[test]
    fn the_admin_console_is_its_own_page() {
        assert_eq!(page_of("admin"), ADMIN_INDEX);
        assert_eq!(page_of("admin/idc/pools"), ADMIN_INDEX);
        assert_eq!(page_of(""), INDEX);
        assert_eq!(page_of("administrator"), INDEX);
    }

    #[test]
    fn compressed_copies_go_only_to_browsers_that_take_them() {
        let takes = |value: &'static str, coding| {
            let mut headers = HeaderMap::new();
            headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static(value));
            accepts(&headers, coding)
        };
        assert!(takes("gzip, deflate, br, zstd", "br"));
        assert!(takes("GZIP;q=0.5", "gzip"));
        assert!(!takes("gzip, deflate", "br"));
        assert!(!takes("br;q=0, gzip", "br"));
        assert!(!accepts(&HeaderMap::new(), "gzip"));
    }
}
