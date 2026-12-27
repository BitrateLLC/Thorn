use crate::AppState;
use crate::modules::system::contracts::{SiteSettings, SiteSettingsView};
use crate::shared::errors::{AppError, AppResult};

const MAX_SITE_NAME_CHARS: usize = 40;
const MAX_SESSION_DAYS: u32 = 365;
const MAX_EMAIL_DOMAINS: usize = 200;

pub fn get_site_settings(state: &AppState) -> AppResult<SiteSettingsView> {
    let s = state.site.load()?;
    Ok(SiteSettingsView {
        register_open: s.register_open.unwrap_or(state.allow_register),
        site_name: s.site_name,
        sub_base: s.sub_base,
        session_days: s.session_days,
        login_lock: s.login_lock,
        register_email_domains: s.register_email_domains,
    })
}

pub fn update_site_settings(
    state: &AppState,
    req: SiteSettingsView,
) -> AppResult<SiteSettingsView> {
    let site_name = match req.site_name.trim() {
        "" => SiteSettings::default().site_name,
        name if name.chars().count() > MAX_SITE_NAME_CHARS => {
            return Err(AppError::bad_request(format!(
                "站点名称最多 {MAX_SITE_NAME_CHARS} 个字符"
            )));
        }
        name if name.chars().any(char::is_control) => {
            return Err(AppError::bad_request("站点名称不能包含换行等控制字符"));
        }
        name => name.to_string(),
    };
    if !(1..=MAX_SESSION_DAYS).contains(&req.session_days) {
        return Err(AppError::bad_request(format!(
            "登录会话有效期需在 1~{MAX_SESSION_DAYS} 天之间"
        )));
    }
    state.site.save(&SiteSettings {
        site_name,
        sub_base: normalize_base_url(&req.sub_base)?,
        session_days: req.session_days,
        login_lock: req.login_lock,
        register_open: Some(req.register_open),
        register_email_domains: normalize_domains(&req.register_email_domains)?,
    })?;
    get_site_settings(state)
}

/// Lower-cases and checks email domains, dropping a leading `@`, blanks and repeats.
fn normalize_domains(raw: &[String]) -> AppResult<Vec<String>> {
    let mut domains: Vec<String> = Vec::new();
    for entry in raw {
        let trimmed = entry.trim();
        let domain = trimmed
            .strip_prefix('@')
            .unwrap_or(trimmed)
            .to_ascii_lowercase();
        if domain.is_empty() || domains.contains(&domain) {
            continue;
        }
        let valid = domain.contains('.')
            && !domain.contains('[')
            && format!("a@{domain}").parse::<lettre::Address>().is_ok();
        if !valid {
            return Err(AppError::bad_request(format!(
                "「{trimmed}」不是有效的邮箱域名，例如 gmail.com"
            )));
        }
        domains.push(domain);
    }
    if domains.len() > MAX_EMAIL_DOMAINS {
        return Err(AppError::bad_request(format!(
            "邮箱白名单最多 {MAX_EMAIL_DOMAINS} 个域名"
        )));
    }
    Ok(domains)
}

/// Checks a base URL links are appended to and drops its trailing slashes; empty stays empty.
fn normalize_base_url(raw: &str) -> AppResult<String> {
    let url = raw.trim().trim_end_matches('/');
    if url.is_empty() {
        return Ok(String::new());
    }
    let valid = url.parse::<axum::http::Uri>().is_ok_and(|u| {
        matches!(u.scheme_str(), Some("http" | "https"))
            && u.authority()
                .is_some_and(|a| !a.host().is_empty() && !a.as_str().contains('@'))
            && u.query().is_none()
    }) && !url.contains('#');
    if !valid {
        return Err(AppError::bad_request(
            "订阅域名需以 http:// 或 https:// 开头，例如 https://sub.example.com",
        ));
    }
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::{normalize_base_url, normalize_domains};

    #[test]
    fn email_domains_are_checked_and_cleaned() {
        let clean = |list: &[&str]| {
            normalize_domains(&list.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        assert_eq!(
            clean(&[" Gmail.com ", "@gmail.com", "", "mail.example.co.uk"]).unwrap(),
            ["gmail.com", "mail.example.co.uk"]
        );
        for bad in ["gmail", "a@gmail.com", "gmail .com", "*.com", "[127.0.0.1]"] {
            assert!(clean(&[bad]).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn base_urls_are_checked_and_trimmed() {
        let ok = |s: &str| normalize_base_url(s).unwrap();
        assert_eq!(ok("  "), "");
        assert_eq!(ok("https://sub.example.com/"), "https://sub.example.com");
        assert_eq!(ok("http://1.2.3.4:8080"), "http://1.2.3.4:8080");
        assert_eq!(ok("https://a.example.com/x/"), "https://a.example.com/x");
        for bad in [
            "sub.example.com",
            "ftp://sub.example.com",
            "javascript:alert(1)",
            "https://",
            "https://user@sub.example.com",
            "https://sub.example.com?a=1",
            "https://sub.example.com#x",
            "https://sub example.com",
        ] {
            assert!(normalize_base_url(bad).is_err(), "{bad} was accepted");
        }
    }
}
