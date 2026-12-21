//! GitHub OAuth apps, on github.com or GitHub Enterprise Server.

use super::{
    AuthorizeRequest, BoxFuture, CallbackRequest, ClientAuth, ExternalAccount, IdentityProvider,
    callback_error, get_json, post_form, str_field, with_query,
};
use crate::modules::signin::contracts::{Flow, ProviderConfig, ProviderMeta};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::form::FieldSpec;
use serde_json::Value;

pub struct GitHub;

/// The web and API addresses: github.com, or an Enterprise server.
fn bases(config: &ProviderConfig) -> (String, String) {
    match config.get("base_url").trim_end_matches('/') {
        "" | "https://github.com" => ("https://github.com".into(), "https://api.github.com".into()),
        base => (base.to_string(), format!("{base}/api/v3")),
    }
}

/// The primary address, if GitHub verified it.
fn primary_email(emails: &Value) -> Option<String> {
    emails.as_array()?.iter().find_map(|e| {
        let yes = |k: &str| e.get(k).and_then(Value::as_bool) == Some(true);
        (yes("primary") && yes("verified"))
            .then(|| str_field(e, "email"))
            .filter(|s| !s.is_empty())
    })
}

impl IdentityProvider for GitHub {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            kind: "github",
            label: "GitHub",
            flow: Flow::Redirect,
            help: "在 GitHub → Settings → Developer settings → OAuth Apps 新建应用，把下方回调地址填进 Authorization callback URL。",
            fields: vec![
                FieldSpec::text("client_id", "Client ID").required(),
                FieldSpec::secret("client_secret", "Client Secret").required(),
                FieldSpec::url("base_url", "GitHub 地址")
                    .placeholder("https://github.com")
                    .help("GitHub Enterprise Server 才需要填"),
            ],
        }
    }

    fn authorize<'a>(
        &'a self,
        req: AuthorizeRequest<'a>,
    ) -> BoxFuture<'a, AppResult<Option<String>>> {
        Box::pin(async move {
            let (web, _) = bases(req.config);
            Ok(Some(with_query(
                &format!("{web}/login/oauth/authorize"),
                &[
                    ("client_id", req.config.get("client_id")),
                    ("redirect_uri", req.redirect_uri),
                    ("scope", "read:user user:email"),
                    ("state", req.state),
                    ("code_challenge", req.code_challenge),
                    ("code_challenge_method", "S256"),
                    ("allow_signup", "false"),
                ],
            )))
        })
    }

    fn finish<'a>(&'a self, req: CallbackRequest<'a>) -> BoxFuture<'a, AppResult<ExternalAccount>> {
        Box::pin(async move {
            if let Some(err) = callback_error(req.params) {
                return Err(err);
            }
            let code = req
                .params
                .get("code")
                .ok_or_else(|| AppError::bad_request("回调里缺少 code"))?;
            let (web, api) = bases(req.config);
            let tokens = post_form(
                req.http,
                "换取 GitHub 令牌",
                &format!("{web}/login/oauth/access_token"),
                &[
                    ("code", code),
                    ("redirect_uri", req.redirect_uri),
                    ("code_verifier", req.code_verifier),
                ],
                ClientAuth::Post(req.config.get("client_id"), req.config.get("client_secret")),
            )
            .await?;
            let token = str_field(&tokens, "access_token");
            if token.is_empty() {
                let why = str_field(&tokens, "error_description");
                return Err(AppError::bad_request(format!("GitHub 登录失败：{why}")));
            }
            let user = get_json(
                req.http,
                "读取 GitHub 用户",
                &format!("{api}/user"),
                Some(&token),
            )
            .await?;
            let emails = get_json(
                req.http,
                "读取 GitHub 邮箱",
                &format!("{api}/user/emails"),
                Some(&token),
            )
            .await?;
            let login = str_field(&user, "login");
            Ok(ExternalAccount {
                subject: str_field(&user, "id"),
                email: primary_email(&emails),
                display_name: Some(str_field(&user, "name"))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| login.clone()),
                username_hint: login,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_verified_primary_address_counts() {
        let emails = json!([
            {"email": "old@example.com", "primary": false, "verified": true},
            {"email": "me@example.com", "primary": true, "verified": true},
        ]);
        assert_eq!(primary_email(&emails).as_deref(), Some("me@example.com"));
        let unverified = json!([{"email": "me@example.com", "primary": true, "verified": false}]);
        assert_eq!(primary_email(&unverified), None);
        let config = |base: &str| ProviderConfig {
            code: "gh".into(),
            kind: "github".into(),
            name: "GitHub".into(),
            enabled: true,
            config: [("base_url".to_string(), base.to_string())].into(),
        };
        assert_eq!(bases(&config("")).1, "https://api.github.com");
        assert_eq!(
            bases(&config("https://git.corp/")).1,
            "https://git.corp/api/v3"
        );
    }
}
