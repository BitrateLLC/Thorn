//! 系统设置 → 登录方式, and what login pages are told about it.

use super::contracts::{
    Flow, ProviderConfig, ProviderConfigView, PublicProvider, SigninMethodsView, SigninSettings,
    SigninSettingsView,
};
use crate::AppState;
use crate::modules::iam::features::mail_enabled;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::form::{FieldKind, check_fields, is_http_url, keep_secrets};
use std::collections::HashSet;

/// Where a provider sends the browser back to.
pub fn callback_url(public_url: &str, code: &str) -> String {
    format!("{public_url}/api/v1/auth/external/{code}/callback")
}

/// The origin pages are served from (`https://host[:port]`) and the bare host, which is
/// the passkey domain.
pub fn origin_and_host(public_url: &str) -> Option<(String, String)> {
    let (scheme, rest) = public_url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?.to_string(),
        None => authority.split(':').next()?.to_string(),
    };
    Some((format!("{scheme}://{authority}"), host.to_ascii_lowercase()))
}

pub fn load(state: &AppState) -> AppResult<SigninSettings> {
    state.signin.repo.load_settings()
}

pub fn get_settings(state: &AppState) -> AppResult<SigninSettingsView> {
    Ok(to_view(state, load(state)?))
}

fn to_view(state: &AppState, settings: SigninSettings) -> SigninSettingsView {
    let providers = settings
        .providers
        .into_iter()
        .map(|p| {
            let meta = state.signin.providers.get(&p.kind).map(|g| g.meta());
            let secrets: Vec<&str> = meta
                .iter()
                .flat_map(|m| m.fields.iter())
                .filter(|f| f.kind == FieldKind::Secret)
                .map(|f| f.key)
                .collect();
            let callback = meta
                .as_ref()
                .filter(|m| m.flow == Flow::Redirect && !settings.public_url.is_empty())
                .map(|_| callback_url(&settings.public_url, &p.code));
            ProviderConfigView {
                secrets_set: secrets
                    .iter()
                    .filter(|k| !p.get(k).is_empty())
                    .map(|k| k.to_string())
                    .collect(),
                config: p
                    .config
                    .into_iter()
                    .filter(|(k, _)| !secrets.contains(&k.as_str()))
                    .collect(),
                code: p.code,
                kind: p.kind,
                name: p.name,
                enabled: p.enabled,
                callback_url: callback,
            }
        })
        .collect();
    SigninSettingsView {
        public_url: settings.public_url,
        passkey: settings.passkey,
        email_code: settings.email_code,
        providers,
        kinds: state.signin.providers.metas(),
    }
}

fn valid_code(code: &str) -> bool {
    (1..=32).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub fn update_settings(state: &AppState, mut req: SigninSettings) -> AppResult<SigninSettingsView> {
    let old = load(state)?;
    req.public_url = req.public_url.trim().trim_end_matches('/').to_string();
    if !req.public_url.is_empty()
        && (!is_http_url(&req.public_url) || origin_and_host(&req.public_url).is_none())
    {
        return Err(AppError::bad_request(
            "面板地址要以 http:// 或 https:// 开头，例如 https://panel.example.com",
        ));
    }
    if req.passkey && req.public_url.is_empty() {
        return Err(AppError::bad_request("开启 Passkey 前请先填写面板地址"));
    }
    let mut seen = HashSet::new();
    for p in &mut req.providers {
        p.code = p.code.trim().to_ascii_lowercase();
        p.name = p.name.trim().to_string();
        if !valid_code(&p.code) {
            return Err(AppError::bad_request(format!(
                "登录方式代码「{}」只能用小写字母、数字、- 和 _，最长 32 个字符",
                p.code
            )));
        }
        if !seen.insert(p.code.clone()) {
            return Err(AppError::bad_request(format!(
                "登录方式代码「{}」重复了",
                p.code
            )));
        }
        let provider =
            state.signin.providers.get(&p.kind).ok_or_else(|| {
                AppError::bad_request(format!("不支持的登录方式类型：{}", p.kind))
            })?;
        let meta = provider.meta();
        if p.name.is_empty() {
            p.name = meta.label.to_string();
        }
        for v in p.config.values_mut() {
            *v = v.trim().to_string();
        }
        p.config
            .retain(|k, v| !v.is_empty() && meta.fields.iter().any(|f| f.key == k));
        let stored = old
            .providers
            .iter()
            .find(|o| o.code == p.code && o.kind == p.kind)
            .map(|o| &o.config);
        keep_secrets(&meta.fields, &p.name, stored, &mut p.config)
            .map_err(AppError::bad_request)?;
        if p.enabled {
            check_fields(&meta.fields, &p.name, &p.config).map_err(AppError::bad_request)?;
            if meta.flow == Flow::Redirect && req.public_url.is_empty() {
                return Err(AppError::bad_request(format!(
                    "{}：请先填写面板地址，回调地址由它生成",
                    p.name
                )));
            }
        }
    }
    // Links go with their provider: another one may take its code later, and the same id
    // there can be someone else's.
    let kept: Vec<&str> = req
        .providers
        .iter()
        .filter(|p| {
            old.providers
                .iter()
                .any(|o| o.code == p.code && o.kind == p.kind)
        })
        .map(|p| p.code.as_str())
        .collect();
    state.signin.repo.save_settings(&req, &kept)?;
    Ok(to_view(state, req))
}

pub fn public_provider(state: &AppState, p: &ProviderConfig) -> Option<PublicProvider> {
    let provider = state.signin.providers.get(&p.kind)?;
    Some(PublicProvider {
        code: p.code.clone(),
        kind: p.kind.clone(),
        name: p.name.clone(),
        flow: provider.meta().flow,
        telegram_bot_id: provider.public_hint(p),
    })
}

/// What the login pages offer besides a password.
pub fn methods(state: &AppState) -> AppResult<SigninMethodsView> {
    let settings = load(state)?;
    Ok(SigninMethodsView {
        passkey: settings.passkey && !settings.public_url.is_empty(),
        email_code: settings.email_code && mail_enabled(state),
        providers: settings
            .providers
            .iter()
            .filter(|p| p.enabled)
            .filter_map(|p| public_provider(state, p))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_passkey_domain_is_the_host_of_the_panel_address() {
        assert_eq!(
            origin_and_host("https://Panel.Example.com:8443/base"),
            Some((
                "https://Panel.Example.com:8443".into(),
                "panel.example.com".into()
            ))
        );
        assert_eq!(
            origin_and_host("http://[::1]:3000"),
            Some(("http://[::1]:3000".into(), "::1".into()))
        );
        assert_eq!(origin_and_host("https://user@evil"), None);
        assert_eq!(origin_and_host("panel.example.com"), None);
        assert!(valid_code("github-2") && !valid_code("Git Hub") && !valid_code(""));
    }
}
