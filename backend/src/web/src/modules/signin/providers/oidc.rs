//! OpenID Connect: any provider with discovery (Keycloak, Authentik, Authelia, Zitadel,
//! Casdoor, Logto, GitLab, Gitea/Forgejo, Microsoft Entra ID), and Google.

use super::{
    AuthorizeRequest, BoxFuture, CallbackRequest, ClientAuth, ExternalAccount, IdentityProvider,
    callback_error, get_json, post_form, str_field, with_query,
};
use crate::modules::signin::contracts::{Flow, ProviderMeta};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::form::FieldSpec;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;

pub struct Oidc {
    kind: &'static str,
    label: &'static str,
    /// Google's issuer is always the same, so its form has no issuer field.
    fixed_issuer: Option<&'static str>,
}

impl Oidc {
    pub fn generic() -> Self {
        Self {
            kind: "oidc",
            label: "OpenID Connect（SSO）",
            fixed_issuer: None,
        }
    }

    pub fn google() -> Self {
        Self {
            kind: "google",
            label: "Google",
            fixed_issuer: Some("https://accounts.google.com"),
        }
    }

    fn issuer<'a>(&self, configured: &'a str) -> &'a str {
        self.fixed_issuer
            .unwrap_or(configured)
            .trim_end_matches('/')
    }
}

struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    userinfo_endpoint: Option<String>,
    /// Whether the token endpoint takes the secret in the body; otherwise HTTP Basic.
    post_auth: bool,
}

async fn discover(http: &reqwest::Client, issuer: &str) -> AppResult<Discovery> {
    let url = format!("{issuer}/.well-known/openid-configuration");
    let doc = get_json(http, "读取 OIDC 配置", &url, None).await?;
    let get = |k: &str| str_field(&doc, k);
    let (authorization_endpoint, token_endpoint) =
        (get("authorization_endpoint"), get("token_endpoint"));
    if authorization_endpoint.is_empty() || token_endpoint.is_empty() {
        return Err(AppError::bad_request("OIDC 配置里缺少授权或令牌地址"));
    }
    let methods = doc
        .get("token_endpoint_auth_methods_supported")
        .and_then(Value::as_array);
    // Without the list, the spec's default is client_secret_basic.
    let post_auth = methods.is_some_and(|m| m.iter().any(|v| v == "client_secret_post"));
    Ok(Discovery {
        issuer: get("issuer"),
        authorization_endpoint,
        token_endpoint,
        userinfo_endpoint: Some(get("userinfo_endpoint")).filter(|s| !s.is_empty()),
        post_auth,
    })
}

/// The claims of an ID token, checked the way OIDC Core 3.1.3.7 allows for a token
/// received straight from the token endpoint over TLS: the signature is not checked,
/// the issuer, audience, expiry and nonce are.
pub fn id_token_claims(
    token: &str,
    issuer: &str,
    client_id: &str,
    nonce: &str,
    now: i64,
) -> Result<Value, &'static str> {
    let payload = token.split('.').nth(1).ok_or("ID Token 格式不对")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| "ID Token 格式不对")?;
    let claims: Value = serde_json::from_slice(&bytes).map_err(|_| "ID Token 格式不对")?;
    if claims
        .get("iss")
        .and_then(Value::as_str)
        .map(|s| s.trim_end_matches('/'))
        != Some(issuer.trim_end_matches('/'))
    {
        return Err("ID Token 的签发方不对");
    }
    let aud_ok = match claims.get("aud") {
        Some(Value::String(a)) => a == client_id,
        Some(Value::Array(list)) => list.iter().any(|a| a == client_id),
        _ => false,
    };
    if !aud_ok {
        return Err("ID Token 不是签给这个 Client ID 的");
    }
    if claims
        .get("exp")
        .and_then(Value::as_i64)
        .is_none_or(|exp| exp + 60 < now)
    {
        return Err("ID Token 已过期");
    }
    if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
        return Err("ID Token 的 nonce 不匹配");
    }
    if str_field(&claims, "sub").is_empty() {
        return Err("ID Token 缺少 sub");
    }
    Ok(claims)
}

/// The account in a set of claims (ID token, merged with userinfo).
pub fn account_from_claims(claims: &Value) -> ExternalAccount {
    let verified = match claims.get("email_verified") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    };
    let email = str_field(claims, "email");
    let username_hint = [
        str_field(claims, "preferred_username"),
        str_field(claims, "nickname"),
        email.split('@').next().unwrap_or("").to_string(),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    ExternalAccount {
        subject: str_field(claims, "sub"),
        email: (verified && !email.is_empty()).then_some(email),
        display_name: str_field(claims, "name"),
        username_hint,
    }
}

impl IdentityProvider for Oidc {
    fn meta(&self) -> ProviderMeta {
        let mut fields = Vec::new();
        if self.fixed_issuer.is_none() {
            fields.push(
                FieldSpec::url("issuer", "Issuer 地址")
                    .required()
                    .placeholder("https://sso.example.com/realms/main")
                    .help("会读取 <Issuer>/.well-known/openid-configuration"),
            );
        }
        fields.push(FieldSpec::text("client_id", "Client ID").required());
        fields.push(FieldSpec::secret("client_secret", "Client Secret").required());
        if self.fixed_issuer.is_none() {
            fields.push(
                FieldSpec::text("scopes", "Scopes")
                    .default_value("openid email profile")
                    .help("用空格分隔，需包含 openid"),
            );
        }
        ProviderMeta {
            kind: self.kind,
            label: self.label,
            flow: Flow::Redirect,
            help: if self.fixed_issuer.is_some() {
                "在 Google Cloud Console 创建 OAuth 客户端（Web 应用），把下方回调地址填进「已获授权的重定向 URI」。"
            } else {
                "在身份提供方创建一个 Confidential 客户端，把下方回调地址加进允许的重定向地址。"
            },
            fields,
        }
    }

    fn authorize<'a>(
        &'a self,
        req: AuthorizeRequest<'a>,
    ) -> BoxFuture<'a, AppResult<Option<String>>> {
        Box::pin(async move {
            let issuer = self.issuer(req.config.get("issuer"));
            let disco = discover(req.http, issuer).await?;
            let scopes = match req.config.get("scopes") {
                "" => "openid email profile",
                s => s,
            };
            Ok(Some(with_query(
                &disco.authorization_endpoint,
                &[
                    ("response_type", "code"),
                    ("client_id", req.config.get("client_id")),
                    ("redirect_uri", req.redirect_uri),
                    ("scope", scopes),
                    ("state", req.state),
                    ("nonce", req.nonce),
                    ("code_challenge", req.code_challenge),
                    ("code_challenge_method", "S256"),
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
            let issuer = self.issuer(req.config.get("issuer"));
            let disco = discover(req.http, issuer).await?;
            let (id, secret) = (req.config.get("client_id"), req.config.get("client_secret"));
            let auth = if disco.post_auth {
                ClientAuth::Post(id, secret)
            } else {
                ClientAuth::Basic(id, secret)
            };
            let tokens = post_form(
                req.http,
                "换取登录令牌",
                &disco.token_endpoint,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("redirect_uri", req.redirect_uri),
                    ("code_verifier", req.code_verifier),
                ],
                auth,
            )
            .await?;
            let id_token = str_field(&tokens, "id_token");
            let expected_issuer = if disco.issuer.is_empty() {
                issuer
            } else {
                &disco.issuer
            };
            let mut claims = id_token_claims(
                &id_token,
                expected_issuer,
                id,
                req.nonce,
                chrono::Utc::now().timestamp(),
            )
            .map_err(AppError::bad_request)?;
            // Some providers leave the email out of the ID token.
            let access = str_field(&tokens, "access_token");
            if str_field(&claims, "email").is_empty()
                && !access.is_empty()
                && let Some(url) = &disco.userinfo_endpoint
            {
                let info = get_json(req.http, "读取用户信息", url, Some(&access)).await?;
                if str_field(&info, "sub") == str_field(&claims, "sub")
                    && let (Some(c), Some(i)) = (claims.as_object_mut(), info.as_object())
                {
                    for (k, v) in i {
                        c.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
            Ok(account_from_claims(&claims))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn token(claims: Value) -> String {
        format!(
            "e30.{}.sig",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap())
        )
    }

    #[test]
    fn id_tokens_must_be_for_this_client_from_this_issuer_and_fresh() {
        let now = 1_700_000_000;
        let good = json!({
            "iss": "https://sso.example.com", "aud": ["thorn", "other"], "exp": now + 300,
            "nonce": "n1", "sub": "u-1", "email": "a@example.com", "email_verified": true,
            "preferred_username": "alice", "name": "Alice",
        });
        let check = |c: &Value| {
            id_token_claims(
                &token(c.clone()),
                "https://sso.example.com/",
                "thorn",
                "n1",
                now,
            )
        };
        let claims = check(&good).unwrap();
        assert_eq!(
            account_from_claims(&claims),
            ExternalAccount {
                subject: "u-1".into(),
                email: Some("a@example.com".into()),
                display_name: "Alice".into(),
                username_hint: "alice".into(),
            }
        );
        for (key, value) in [
            ("iss", json!("https://evil.example")),
            ("aud", json!("someone-else")),
            ("exp", json!(now - 120)),
            ("nonce", json!("n2")),
            ("sub", json!("")),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(check(&bad).is_err(), "{key}");
        }
        // An address the provider did not verify is not used to find an account.
        let mut unverified = good.clone();
        unverified["email_verified"] = json!(false);
        assert_eq!(account_from_claims(&unverified).email, None);
    }
}
