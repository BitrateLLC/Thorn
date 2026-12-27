//! Checks for text typed into admin forms, and text in HTML.
use crate::shared::errors::{AppError, AppResult};

/// Trimmed `raw`, at most `max` characters; may be empty. `what` names it in the error.
pub fn optional_text(raw: &str, what: &str, max: usize) -> AppResult<String> {
    let text = raw.trim();
    if text.chars().count() > max {
        return Err(AppError::bad_request(format!("{what}最多 {max} 个字")));
    }
    Ok(text.to_string())
}

/// As [`optional_text`], but not empty.
pub fn required_text(raw: &str, what: &str, max: usize) -> AppResult<String> {
    let text = optional_text(raw, what, max)?;
    if text.is_empty() {
        return Err(AppError::bad_request(format!("请填写{what}")));
    }
    Ok(text)
}

/// `s` as it can stand in HTML, also in an attribute.
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
