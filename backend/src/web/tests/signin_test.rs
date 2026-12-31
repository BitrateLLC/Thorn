//! Sign-in methods end to end: two-step verification, email codes, passkeys, an OIDC
//! provider (a local mock), Telegram, and the settings that switch them on.

mod common;
#[path = "common/smtp.rs"]
mod smtp;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http::StatusCode;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use thorn_data::{Database, run_migrations};
use thorn_web::modules::signin::totp;
use thorn_web::{AppState, build_router};
use tokio::net::TcpListener;

struct Reply {
    status: StatusCode,
    headers: http::HeaderMap,
    body: Value,
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    cookie: Option<&str>,
    body: Value,
) -> Reply {
    use tower::ServiceExt;
    let mut req = http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    if let Some(c) = cookie {
        req = req.header("cookie", c);
    }
    let resp = app
        .clone()
        .oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    Reply {
        status,
        headers,
        body: if status.is_redirection() {
            Value::Null
        } else {
            common::open(status, &bytes)
        },
    }
}

async fn post(app: &axum::Router, uri: &str, token: Option<&str>, body: Value) -> Reply {
    call(app, "POST", uri, token, None, body).await
}

fn app(register_open: bool) -> axum::Router {
    let conn = Database::open_sqlite(":memory:").expect("sqlite");
    run_migrations(&conn).expect("migrations");
    build_router(AppState::with_options(conn, false, register_open), None)
}

async fn setup_admin(app: &axum::Router) -> String {
    let r = post(
        app,
        "/api/v1/auth/setup",
        None,
        json!({ "username": "admin", "password": "admin-password" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    r.body["token"].as_str().unwrap().to_string()
}

async fn register(app: &axum::Router, username: &str, email: &str) -> String {
    let r = post(
        app,
        "/api/v1/auth/register",
        None,
        json!({ "username": username, "password": "password123", "email": email }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    r.body["token"].as_str().unwrap().to_string()
}

async fn save_signin(app: &axum::Router, admin: &str, settings: Value) -> Reply {
    call(
        app,
        "PUT",
        "/api/v1/system/signin",
        Some(admin),
        None,
        settings,
    )
    .await
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The authenticator app's code `offset` steps from now.
fn app_code(secret: &str, offset: i64) -> String {
    totp::code_at(
        &totp::base32_decode(secret).unwrap(),
        now() / totp::STEP_SECS + offset,
    )
}

#[tokio::test]
async fn two_step_verification_guards_password_logins() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    let user = register(&app, "alice", "").await;
    let login = |password: &'static str| {
        post(
            &app,
            "/api/v1/auth/login",
            None,
            json!({ "username": "alice", "password": password }),
        )
    };

    // Turn it on: scan, then prove the app shows the right code.
    let setup = post(
        &app,
        "/api/v1/auth/security/totp/setup",
        Some(&user),
        Value::Null,
    )
    .await;
    assert_eq!(setup.status, StatusCode::OK, "{}", setup.body);
    let secret = setup.body["secret"].as_str().unwrap().to_string();
    assert!(setup.body["qr_svg"].as_str().unwrap().contains("<svg"));
    assert!(
        setup.body["otpauth_url"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/")
    );
    let setup_id = setup.body["setup_id"].as_str().unwrap();
    let wrong = post(
        &app,
        "/api/v1/auth/security/totp/enable",
        Some(&user),
        json!({ "setup_id": setup_id, "code": "000000" }),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    let enable_code = app_code(&secret, 0);
    let on = post(
        &app,
        "/api/v1/auth/security/totp/enable",
        Some(&user),
        json!({ "setup_id": setup_id, "code": enable_code }),
    )
    .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.body);
    let recovery: Vec<String> = serde_json::from_value(on.body["recovery_codes"].clone()).unwrap();
    assert_eq!(recovery.len(), 10);
    let me = call(
        &app,
        "GET",
        "/api/v1/auth/security",
        Some(&user),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(me.body["totp_enabled"], true);
    let overview = call(
        &app,
        "GET",
        "/api/v1/users/signin",
        Some(&admin),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(overview.body[0]["totp_enabled"], true, "{}", overview.body);
    assert_eq!(me.body["recovery_codes_left"], 10);

    // A password alone now gets a ticket, not a session.
    let first = login("password123").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert!(first.body.get("token").is_none(), "{}", first.body);
    let ticket = first.body["mfa_ticket"].as_str().unwrap().to_string();
    let step = |code: String| {
        post(
            &app,
            "/api/v1/auth/mfa",
            None,
            json!({ "ticket": ticket, "code": code }),
        )
    };
    assert_eq!(step("123456".into()).await.status, StatusCode::UNAUTHORIZED);
    // The code used to turn it on cannot be used again.
    assert_eq!(step(enable_code).await.status, StatusCode::UNAUTHORIZED);
    let done = step(app_code(&secret, 1)).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert!(done.body["token"].as_str().is_some());
    // The ticket is spent.
    assert_eq!(
        step(app_code(&secret, 1)).await.status,
        StatusCode::UNAUTHORIZED
    );

    // A recovery code works once.
    for expected in [StatusCode::OK, StatusCode::UNAUTHORIZED] {
        let t = login("password123").await.body["mfa_ticket"]
            .as_str()
            .unwrap()
            .to_string();
        let r = post(
            &app,
            "/api/v1/auth/mfa",
            None,
            json!({ "ticket": t, "code": recovery[0].to_uppercase() }),
        )
        .await;
        assert_eq!(r.status, expected, "{}", r.body);
    }
    // Five wrong codes and the ticket is gone.
    let t = login("password123").await.body["mfa_ticket"]
        .as_str()
        .unwrap()
        .to_string();
    for _ in 0..5 {
        post(
            &app,
            "/api/v1/auth/mfa",
            None,
            json!({ "ticket": t, "code": "999999" }),
        )
        .await;
    }
    let late = post(
        &app,
        "/api/v1/auth/mfa",
        None,
        json!({ "ticket": t, "code": recovery[1] }),
    )
    .await;
    assert!(late.body.to_string().contains("过期"), "{}", late.body);

    // Turning it off needs a code; an admin can reset it for a user who lost both.
    let off = post(
        &app,
        "/api/v1/auth/security/totp/disable",
        Some(&user),
        json!({ "code": "000000" }),
    )
    .await;
    assert_eq!(off.status, StatusCode::BAD_REQUEST);
    let alice_id = call(
        &app,
        "GET",
        "/api/v1/auth/me",
        Some(&user),
        None,
        Value::Null,
    )
    .await
    .body["id"]
        .as_i64()
        .unwrap();
    let reset = call(
        &app,
        "DELETE",
        &format!("/api/v1/users/{alice_id}/totp"),
        Some(&user),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(reset.status, StatusCode::FORBIDDEN, "only admins reset");
    let reset = call(
        &app,
        "DELETE",
        &format!("/api/v1/users/{alice_id}/totp"),
        Some(&admin),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(reset.status, StatusCode::OK, "{}", reset.body);
    assert!(login("password123").await.body["token"].as_str().is_some());
}

/// The six-digit code in the last mail.
fn last_code(mails: &Mutex<Vec<String>>) -> String {
    let text = smtp::text(mails.lock().unwrap().last().expect("a mail"));
    let after = text
        .split("验证码是：")
        .nth(1)
        .unwrap_or_else(|| panic!("no code: {text}"));
    after.chars().filter(char::is_ascii_digit).take(6).collect()
}

#[tokio::test]
async fn email_codes_sign_in_without_a_password() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    register(&app, "bob", "bob@example.com").await;
    let (port, mails) = smtp::sink().await;
    let r = call(
        &app,
        "PUT",
        "/api/v1/system/notifications",
        Some(&admin),
        None,
        json!({ "mail": { "enabled": true, "host": "127.0.0.1", "port": port, "security": "none", "from_address": "noreply@thorn.test" } }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    // Off until the admin turns it on.
    let off = post(
        &app,
        "/api/v1/auth/email-login/code",
        None,
        json!({ "account": "bob" }),
    )
    .await;
    assert_eq!(off.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        save_signin(&app, &admin, json!({ "email_code": true }))
            .await
            .status,
        StatusCode::OK
    );
    let methods = call(&app, "GET", "/api/v1/auth/methods", None, None, Value::Null).await;
    assert_eq!(methods.body["email_code"], true);

    // Unknown accounts get the same answer and no mail.
    let unknown = post(
        &app,
        "/api/v1/auth/email-login/code",
        None,
        json!({ "account": "nobody@example.com" }),
    )
    .await;
    let sent = post(
        &app,
        "/api/v1/auth/email-login/code",
        None,
        json!({ "account": "BOB@example.com" }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::OK);
    assert_eq!(unknown.body["message"], sent.body["message"]);
    smtp::arrived(&mails, 1).await;
    assert_eq!(mails.lock().unwrap().len(), 1);
    let code = last_code(&mails);

    let login = |code: String| {
        post(
            &app,
            "/api/v1/auth/email-login",
            None,
            json!({ "account": "bob", "code": code }),
        )
    };
    assert_eq!(login("000000".into()).await.status, StatusCode::BAD_REQUEST);
    let ok = login(code.clone()).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    assert_eq!(ok.body["user"]["username"], "bob");
    assert_eq!(
        login(code).await.status,
        StatusCode::BAD_REQUEST,
        "a code works once"
    );
}

const RP_ID: &str = "panel.test";
const ORIGIN: &str = "https://panel.test";

fn client_data(kind: &str, challenge: &str) -> Vec<u8> {
    json!({ "type": kind, "challenge": challenge, "origin": ORIGIN })
        .to_string()
        .into_bytes()
}

fn auth_data(flags: u8, count: u32, credential: Option<&[u8]>) -> Vec<u8> {
    let mut d = Sha256::digest(RP_ID.as_bytes()).to_vec();
    d.push(flags);
    d.extend_from_slice(&count.to_be_bytes());
    if let Some(id) = credential {
        d.extend_from_slice(&[0; 16]);
        d.extend_from_slice(&(id.len() as u16).to_be_bytes());
        d.extend_from_slice(id);
        d.push(0xa0);
    }
    d
}

#[tokio::test]
async fn passkeys_sign_in_without_a_password_or_second_factor() {
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
    let b64 = |b: &[u8]| URL_SAFE_NO_PAD.encode(b);

    let app = app(true);
    let admin = setup_admin(&app).await;
    let user = register(&app, "carol", "").await;
    let refused = save_signin(&app, &admin, json!({ "passkey": true })).await;
    assert_eq!(
        refused.status,
        StatusCode::BAD_REQUEST,
        "needs the panel address"
    );
    let r = save_signin(
        &app,
        &admin,
        json!({ "passkey": true, "public_url": "https://panel.test/" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["public_url"], "https://panel.test");

    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
    let key =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    let mut spki = vec![
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    spki.extend_from_slice(key.public_key().as_ref());
    let cred = b"carol-phone";

    let opts = post(
        &app,
        "/api/v1/auth/security/passkeys/options",
        Some(&user),
        Value::Null,
    )
    .await;
    assert_eq!(opts.status, StatusCode::OK, "{}", opts.body);
    assert_eq!(opts.body["rp"]["id"], RP_ID);
    let challenge = opts.body["challenge"].as_str().unwrap();
    let added = post(
        &app,
        "/api/v1/auth/security/passkeys",
        Some(&user),
        json!({
            "challenge_id": opts.body["challenge_id"], "name": "Phone",
            "credential_id": b64(cred), "client_data_json": b64(&client_data("webauthn.create", challenge)),
            "authenticator_data": b64(&auth_data(0x45, 0, Some(cred))), "public_key": b64(&spki), "algorithm": -7,
        }),
    )
    .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    let passkey_id = added.body["id"].as_i64().unwrap();

    // Two-step verification is on, but a passkey already is two factors.
    let setup = post(
        &app,
        "/api/v1/auth/security/totp/setup",
        Some(&user),
        Value::Null,
    )
    .await;
    let secret = setup.body["secret"].as_str().unwrap().to_string();
    post(
        &app,
        "/api/v1/auth/security/totp/enable",
        Some(&user),
        json!({ "setup_id": setup.body["setup_id"], "code": app_code(&secret, 0) }),
    )
    .await;

    let sign_in = |count: u32| {
        let app = app.clone();
        let key = &key;
        let rng = &rng;
        async move {
            let opts = post(&app, "/api/v1/auth/passkey/options", None, Value::Null).await;
            assert_eq!(opts.status, StatusCode::OK, "{}", opts.body);
            let client = client_data("webauthn.get", opts.body["challenge"].as_str().unwrap());
            let data = auth_data(0x05, count, None);
            let mut message = data.clone();
            message.extend_from_slice(&Sha256::digest(&client));
            let sig = key.sign(rng, &message).unwrap();
            post(
                &app,
                "/api/v1/auth/passkey/login",
                None,
                json!({
                    "challenge_id": opts.body["challenge_id"], "credential_id": b64(cred),
                    "client_data_json": b64(&client), "authenticator_data": b64(&data), "signature": b64(sig.as_ref()),
                }),
            )
            .await
        }
    };
    let ok = sign_in(1).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    assert_eq!(ok.body["user"]["username"], "carol");
    assert!(ok.body["token"].as_str().is_some());
    // A counter that did not move means a cloned key.
    assert_eq!(sign_in(1).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(sign_in(2).await.status, StatusCode::OK);

    let overview = call(
        &app,
        "GET",
        "/api/v1/users/signin",
        Some(&admin),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(overview.body[0]["passkeys"], 1, "{}", overview.body);

    let removed = call(
        &app,
        "DELETE",
        &format!("/api/v1/auth/security/passkeys/{passkey_id}"),
        Some(&user),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK);
    assert_eq!(sign_in(3).await.status, StatusCode::UNAUTHORIZED);
}

/// A tiny OpenID provider: discovery, and a token endpoint that hands out whatever
/// claims the test set last.
async fn mock_idp() -> (String, Arc<Mutex<Value>>) {
    use axum::routing::{get, post};
    let claims: Arc<Mutex<Value>> = Arc::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let disco = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "token_endpoint_auth_methods_supported": ["client_secret_basic"],
    });
    let shared = claims.clone();
    let router = axum::Router::new()
        .route(
            "/.well-known/openid-configuration",
            get(move || async move { axum::Json(disco) }),
        )
        .route(
            "/token",
            post(move |headers: http::HeaderMap, body: String| async move {
                let basic = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                // client_secret_basic as discovery says, with the PKCE verifier.
                if basic
                    != format!(
                        "Basic {}",
                        base64::engine::general_purpose::STANDARD.encode("thorn:s3cret")
                    )
                    || !body.contains("code_verifier=")
                    || !body.contains("code=good")
                {
                    return (
                        StatusCode::UNAUTHORIZED,
                        axum::Json(json!({ "error": "invalid_client" })),
                    );
                }
                let payload = URL_SAFE_NO_PAD.encode(shared.lock().unwrap().to_string());
                (
                    StatusCode::OK,
                    axum::Json(
                        json!({ "id_token": format!("e30.{payload}.sig"), "access_token": "at" }),
                    ),
                )
            }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (issuer, claims)
}

fn query_param(url: &str, key: &str) -> String {
    url.split(['?', '&'])
        .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
        .unwrap_or_default()
        .to_string()
}

/// Starts a sign-in (or a link, with a token) and comes back with `claims` from the
/// provider. Returns where the callback sent the browser.
async fn round_trip(
    app: &axum::Router,
    idp: &Arc<Mutex<Value>>,
    issuer: &str,
    token: Option<&str>,
    claims: Value,
    with_cookie: bool,
) -> (String, String) {
    let start_uri = if token.is_some() {
        "/api/v1/auth/security/identities/sso/start"
    } else {
        "/api/v1/auth/external/sso/start"
    };
    let start = post(app, start_uri, token, json!({ "target": "portal" })).await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.body);
    let url = start.body["url"].as_str().unwrap();
    assert!(url.starts_with(&format!("{issuer}/authorize?")), "{url}");
    assert_eq!(query_param(url, "code_challenge_method"), "S256");
    let cookie = start.headers["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let mut claims = claims;
    claims["nonce"] = json!(query_param(url, "nonce"));
    *idp.lock().unwrap() = claims;
    let state = query_param(url, "state");
    let back = call(
        app,
        "GET",
        &format!("/api/v1/auth/external/sso/callback?code=good&state={state}"),
        None,
        with_cookie.then_some(cookie.as_str()),
        Value::Null,
    )
    .await;
    assert!(back.status.is_redirection(), "{}", back.status);
    let to = back.headers["location"].to_str().unwrap().to_string();
    (to, cookie)
}

async fn pick_up(app: &axum::Router, location: &str, cookie: &str) -> Reply {
    let handoff = location
        .split("#handoff=")
        .nth(1)
        .unwrap_or_else(|| panic!("no handoff: {location}"));
    call(
        app,
        "POST",
        "/api/v1/auth/handoff",
        None,
        Some(cookie),
        json!({ "handoff": handoff }),
    )
    .await
}

#[tokio::test]
async fn sso_accounts_match_verified_emails_link_from_the_profile_and_register() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    let dave = register(&app, "dave", "dave@example.com").await;
    let (issuer, idp) = mock_idp().await;

    let provider = |secret: &str, issuer: &str| {
        json!({ "public_url": "https://panel.test", "providers": [{
            "code": "sso", "kind": "oidc", "name": "Company SSO", "enabled": true,
            "config": { "issuer": issuer, "client_id": "thorn", "client_secret": secret }
        }] })
    };
    let saved = save_signin(&app, &admin, provider("s3cret", &issuer)).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let view = &saved.body["providers"][0];
    assert!(
        view["config"].get("client_secret").is_none(),
        "secrets stay on the server"
    );
    assert_eq!(view["secrets_set"], json!(["client_secret"]));
    assert_eq!(
        view["callback_url"],
        "https://panel.test/api/v1/auth/external/sso/callback"
    );
    // Saved again without the secret, it is kept; with another issuer it must be retyped.
    assert_eq!(
        save_signin(&app, &admin, provider("", &issuer))
            .await
            .status,
        StatusCode::OK
    );
    let moved = save_signin(&app, &admin, provider("", "https://elsewhere.example")).await;
    assert_eq!(moved.status, StatusCode::BAD_REQUEST, "{}", moved.body);
    let user_view = call(
        &app,
        "GET",
        "/api/v1/system/signin",
        Some(&dave),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(user_view.status, StatusCode::FORBIDDEN);
    let methods = call(&app, "GET", "/api/v1/auth/methods", None, None, Value::Null).await;
    assert_eq!(methods.body["providers"][0]["code"], "sso");

    let claims = |sub: &str, email: &str, verified: bool| {
        json!({ "iss": issuer, "aud": "thorn", "exp": now() + 300, "sub": sub, "email": email,
                "email_verified": verified, "preferred_username": "Erin Q", "name": "Erin" })
    };

    // Dave never confirmed this address, so its owner does not end up in his account.
    let (to, _) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-dave", "DAVE@example.com", true),
        true,
    )
    .await;
    assert!(to.contains("#error="), "{to}");
    // Linking it while signed in confirms it.
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        Some(&dave),
        claims("sub-dave", "DAVE@example.com", true),
        true,
    )
    .await;
    let linked = pick_up(&app, &to, &cookie).await;
    assert_eq!(linked.body["linked"], "Company SSO", "{}", linked.body);

    // Another account with that address, which it has only claimed, does not get in the way.
    register(&app, "decoy", "dave@example.com").await;
    // A verified address that an account has confirmed signs in to it, and links it.
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-dave-2", "dave@example.com", true),
        true,
    )
    .await;
    assert!(
        to.starts_with("https://panel.test/auth/callback#handoff="),
        "{to}"
    );
    let session = pick_up(&app, &to, &cookie).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.body);
    assert_eq!(session.body["user"]["username"], "dave");
    assert_eq!(
        pick_up(&app, &to, &cookie).await.status,
        StatusCode::UNAUTHORIZED,
        "a handoff works once"
    );
    let security = call(
        &app,
        "GET",
        "/api/v1/auth/security",
        Some(&dave),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(
        security.body["identities"][0]["provider_name"],
        "Company SSO"
    );
    assert_eq!(security.body["linkable"], json!([]));
    // The admin sees the link, and that the provider confirmed the address.
    let get = |uri: &'static str, token: &str| {
        let (app, token) = (app.clone(), token.to_string());
        async move { call(&app, "GET", uri, Some(&token), None, Value::Null).await }
    };
    let overview = get("/api/v1/users/signin", &admin).await.body;
    assert_eq!(overview.as_array().unwrap().len(), 1, "{overview}");
    assert_eq!(overview[0]["identities"][0]["kind"], "oidc");
    assert_eq!(overview[0]["totp_enabled"], false);
    let users = get("/api/v1/users", &admin).await.body;
    assert_eq!(users[0]["email_verified"], false);
    assert_eq!(users[1]["id"], overview[0]["user_id"]);
    assert_eq!(users[1]["email_verified"], true);
    assert_eq!(
        get("/api/v1/users/signin", &dave).await.status,
        StatusCode::FORBIDDEN
    );

    // Not without the cookie of the browser that started it.
    let (to, _) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-dave", "dave@example.com", true),
        false,
    )
    .await;
    assert!(to.contains("#error="), "{to}");

    // Only addresses in the allowed domains get a new account, so not one without any.
    let site_uri = "/api/v1/system/site";
    let site = call(&app, "GET", site_uri, Some(&admin), None, Value::Null).await;
    let limit = async |domains: Value| {
        let mut site = site.body.clone();
        site["register_email_domains"] = domains;
        let r = call(&app, "PUT", site_uri, Some(&admin), None, site).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    };
    limit(json!(["example.org"])).await;
    for (sub, email, verified) in [
        ("sub-gina", "gina@example.com", true),
        ("sub-hana", "hana@example.org", false),
    ] {
        let claims = claims(sub, email, verified);
        let (to, _) = round_trip(&app, &idp, &issuer, None, claims, true).await;
        assert!(to.contains("#error="), "{to}");
    }
    limit(json!([])).await;

    // An address the provider did not verify finds no one; registration is open, so
    // this is a new account.
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-erin", "dave@example.com", false),
        true,
    )
    .await;
    let erin = pick_up(&app, &to, &cookie).await;
    assert_eq!(erin.status, StatusCode::OK, "{}", erin.body);
    assert_eq!(erin.body["user"]["username"], "erin_q");
    assert_eq!(erin.body["user"]["email"], "");

    // Linking from the profile, then signing in with it.
    let frank = register(&app, "frank", "").await;
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        Some(&frank),
        claims("sub-frank", "", false),
        true,
    )
    .await;
    let linked = pick_up(&app, &to, &cookie).await;
    assert_eq!(linked.body["linked"], "Company SSO", "{}", linked.body);
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-frank", "", false),
        true,
    )
    .await;
    assert_eq!(
        pick_up(&app, &to, &cookie).await.body["user"]["username"],
        "frank"
    );
    // An account linked to someone cannot be linked to another.
    let (to, _) = round_trip(
        &app,
        &idp,
        &issuer,
        Some(&frank),
        claims("sub-dave", "", false),
        true,
    )
    .await;
    assert!(to.contains("#error="), "{to}");

    // Unlinked, the provider account is a stranger again.
    let security = call(
        &app,
        "GET",
        "/api/v1/auth/security",
        Some(&frank),
        None,
        Value::Null,
    )
    .await;
    let id = security.body["identities"][0]["id"].as_i64().unwrap();
    let r = call(
        &app,
        "DELETE",
        &format!("/api/v1/auth/security/identities/{id}"),
        Some(&frank),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let (to, cookie) = round_trip(
        &app,
        &idp,
        &issuer,
        None,
        claims("sub-frank", "", false),
        true,
    )
    .await;
    assert_ne!(
        pick_up(&app, &to, &cookie).await.body["user"]["username"],
        "frank"
    );
}

#[tokio::test]
async fn removing_a_provider_removes_its_links() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    let dave = register(&app, "dave", "").await;
    let (issuer, idp) = mock_idp().await;
    let settings = |codes: &[&str], enabled: bool| {
        let providers: Vec<Value> = codes
            .iter()
            .map(|code| {
                json!({ "code": code, "kind": "oidc", "name": code, "enabled": enabled,
                        "config": { "issuer": issuer, "client_id": "thorn", "client_secret": "s3cret" } })
            })
            .collect();
        json!({ "public_url": "https://panel.test", "providers": providers })
    };
    let save = async |settings: Value| {
        let r = save_signin(&app, &admin, settings).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    };
    let links = async || {
        let uri = "/api/v1/users/signin";
        let r = call(&app, "GET", uri, Some(&admin), None, Value::Null).await;
        r.body.as_array().unwrap().len()
    };
    let claims = json!({ "iss": issuer, "aud": "thorn", "exp": now() + 300, "sub": "1" });

    save(settings(&["sso", "other"], true)).await;
    let (to, cookie) = round_trip(&app, &idp, &issuer, Some(&dave), claims.clone(), true).await;
    let linked = pick_up(&app, &to, &cookie).await;
    assert_eq!(linked.body["linked"], "sso", "{}", linked.body);

    // Switched off, or with another one removed, it keeps them.
    save(settings(&["sso", "other"], false)).await;
    save(settings(&["sso"], true)).await;
    assert_eq!(links().await, 1);

    save(settings(&[], true)).await;
    assert_eq!(links().await, 0);

    // The next one with that code starts afresh: the same id there is not dave.
    save(settings(&["sso"], true)).await;
    let (to, cookie) = round_trip(&app, &idp, &issuer, None, claims, true).await;
    let session = pick_up(&app, &to, &cookie).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.body);
    assert_ne!(session.body["user"]["username"], "dave");
}

#[tokio::test]
async fn strangers_are_refused_while_registration_is_closed() {
    let app = app(false);
    let admin = setup_admin(&app).await;
    let (issuer, idp) = mock_idp().await;
    let r = save_signin(
        &app,
        &admin,
        json!({ "public_url": "https://panel.test", "providers": [{
        "code": "sso", "kind": "oidc", "name": "SSO", "enabled": true,
        "config": { "issuer": issuer, "client_id": "thorn", "client_secret": "s3cret" } }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let claims = json!({ "iss": issuer, "aud": "thorn", "exp": now() + 300, "sub": "x", "email": "x@example.com", "email_verified": true });
    let (to, _) = round_trip(&app, &idp, &issuer, None, claims.clone(), true).await;
    assert!(to.contains("#error="), "{to}");
    // A token for another client is refused even for a known account.
    let mut other = claims;
    other["aud"] = json!("someone-else");
    let (to, _) = round_trip(&app, &idp, &issuer, None, other, true).await;
    assert!(to.contains("#error="), "{to}");
}

#[tokio::test]
async fn telegram_widget_data_must_be_signed_with_the_bot_token() {
    use ring::hmac;
    let app = app(true);
    let admin = setup_admin(&app).await;
    let r = save_signin(
        &app,
        &admin,
        json!({ "providers": [{
        "code": "tg", "kind": "telegram", "name": "Telegram", "enabled": true,
        "config": { "bot_username": "from-an-older-version", "bot_token": "123:abc" } }] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let methods = call(&app, "GET", "/api/v1/auth/methods", None, None, Value::Null).await;
    assert_eq!(methods.body["providers"][0]["telegram_bot_id"], "123");
    assert!(
        !methods.body.to_string().contains("abc"),
        "the secret half stays here"
    );
    assert_eq!(methods.body["providers"][0]["flow"], "widget");

    let sign = |token: &str, id: &str| {
        let fields = [
            ("auth_date", now().to_string()),
            ("first_name", "Gus".into()),
            ("id", id.into()),
            ("username", "gus".into()),
        ];
        let check: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let key = hmac::Key::new(hmac::HMAC_SHA256, &Sha256::digest(token.as_bytes()));
        let hash: String = hmac::sign(&key, check.join("\n").as_bytes())
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut data = serde_json::Map::new();
        for (k, v) in fields {
            data.insert(
                k.into(),
                if k == "id" {
                    json!(v.parse::<i64>().unwrap())
                } else {
                    json!(v)
                },
            );
        }
        data.insert("hash".into(), json!(hash));
        Value::Object(data)
    };
    let attempt = |data: Value| {
        let app = app.clone();
        async move {
            let start = post(&app, "/api/v1/auth/external/tg/start", None, json!({})).await;
            assert_eq!(start.status, StatusCode::OK, "{}", start.body);
            assert!(start.body["url"].is_null());
            let cookie = start.headers["set-cookie"]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_string();
            call(
                &app,
                "POST",
                "/api/v1/auth/external/tg/widget",
                None,
                Some(&cookie),
                json!({ "state": start.body["state"], "data": data }),
            )
            .await
        }
    };
    let forged = attempt(sign("999:other", "7")).await;
    assert_eq!(forged.status, StatusCode::BAD_REQUEST, "{}", forged.body);
    let ok = attempt(sign("123:abc", "7")).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    assert_eq!(ok.body["user"]["username"], "gus");
    let again = attempt(sign("123:abc", "7")).await;
    assert_eq!(
        again.body["user"]["id"], ok.body["user"]["id"],
        "the same Telegram account, the same user"
    );
}

/// Signed in at the provider in one browser, the result cannot be picked up in another:
/// a link could otherwise sign someone in to the account of whoever made it.
#[tokio::test]
async fn only_the_browser_that_signed_in_picks_up_the_session() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    let (issuer, idp) = mock_idp().await;
    let settings = json!({ "public_url": "https://panel.test", "providers": [{
        "code": "sso", "kind": "oidc", "name": "SSO", "enabled": true,
        "config": { "issuer": issuer, "client_id": "thorn", "client_secret": "s3cret" }
    }] });
    let saved = save_signin(&app, &admin, settings).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let claims = json!({ "iss": issuer, "aud": "thorn", "exp": now() + 300, "sub": "mallory",
                         "preferred_username": "mallory" });
    for cookie in ["", "thorn_signin=other"] {
        let (to, own) = round_trip(&app, &idp, &issuer, None, claims.clone(), true).await;
        assert_ne!(own, cookie);
        let victim = pick_up(&app, &to, cookie).await;
        assert_eq!(victim.status, StatusCode::UNAUTHORIZED);
        assert!(!victim.headers.contains_key("set-cookie"));
    }
    let (to, own) = round_trip(&app, &idp, &issuer, None, claims, true).await;
    let session = pick_up(&app, &to, &own).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.body);
    let cookie = session.headers["set-cookie"].to_str().unwrap();
    assert!(cookie.starts_with("thorn_refresh="), "{cookie}");
}

/// Someone who has the password can start any number of sign-ins; that must not give them
/// any number of guesses at the code.
#[tokio::test]
async fn two_step_codes_cannot_be_tried_out() {
    let app = app(true);
    setup_admin(&app).await;
    let user = register(&app, "alice", "").await;
    let uri = "/api/v1/auth/security/totp/setup";
    let setup = post(&app, uri, Some(&user), Value::Null).await.body;
    let secret = setup["secret"].as_str().unwrap().to_string();
    let on = post(
        &app,
        "/api/v1/auth/security/totp/enable",
        Some(&user),
        json!({ "setup_id": setup["setup_id"], "code": app_code(&secret, -1) }),
    )
    .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.body);

    let ticket = async || {
        let body = json!({ "username": "alice", "password": "password123" });
        let r = post(&app, "/api/v1/auth/login", None, body).await;
        r.body["mfa_ticket"].as_str().unwrap().to_string()
    };
    let guess = async |ticket: &str, code: &str| {
        let body = json!({ "ticket": ticket, "code": code });
        post(&app, "/api/v1/auth/mfa", None, body).await
    };
    // One sign-in allows five, however they arrive.
    let first = ticket().await;
    let all = futures_util::future::join_all((0..20).map(|_| guess(&first, "000000"))).await;
    let looked_at = all
        .iter()
        .filter(|r| r.body["message"] == "验证码不正确")
        .count();
    assert_eq!(looked_at, 5);
    // A new sign-in does not start over.
    let second = ticket().await;
    for _ in 0..5 {
        guess(&second, "000000").await;
    }
    let third = ticket().await;
    let right = guess(&third, &app_code(&secret, 0)).await;
    assert_eq!(
        right.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        right.body
    );
}

fn with_state(register_open: bool) -> (axum::Router, AppState) {
    let conn = Database::open_sqlite(":memory:").expect("sqlite");
    run_migrations(&conn).expect("migrations");
    let state = AppState::with_options(conn, false, register_open);
    (build_router(state.clone(), None), state)
}

/// Makes every session older than what counts as just signed in.
fn age_sessions(state: &AppState) {
    state
        .db
        .execute(
            "UPDATE user_sessions SET created_at = created_at - 3600",
            &[],
        )
        .unwrap();
}

#[tokio::test]
async fn an_old_session_needs_proof_to_add_another_way_in() {
    let (app, state) = with_state(true);
    let admin = setup_admin(&app).await;
    let user = register(&app, "erin", "erin@example.com").await;
    let r = save_signin(
        &app,
        &admin,
        json!({ "passkey": true, "public_url": ORIGIN }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    let security = async || {
        let uri = "/api/v1/auth/security";
        call(&app, "GET", uri, Some(&user), None, Value::Null)
            .await
            .body
    };
    assert_eq!(security().await["proof"], "none");
    age_sessions(&state);
    assert_eq!(security().await["proof"], "password");

    let passkey = "/api/v1/auth/security/passkeys/options";
    let totp = "/api/v1/auth/security/totp/setup";
    let link = "/api/v1/auth/security/identities/sso/start";
    let bind = "/api/v1/auth/profile/email-code";
    let ask = async |uri: &str, proof: &str| {
        let body = json!({ "proof": proof, "email": "thief@example.com" });
        post(&app, uri, Some(&user), body).await
    };
    for uri in [passkey, totp, link, bind] {
        for proof in ["", "not-the-password"] {
            let r = ask(uri, proof).await;
            assert_eq!(r.status, StatusCode::BAD_REQUEST, "{uri} {}", r.body);
            assert!(r.body.to_string().contains("当前密码"), "{uri} {}", r.body);
        }
    }
    assert_eq!(ask(passkey, "password123").await.status, StatusCode::OK);
    // Past the proof: there is no such provider, and the site sends no mail.
    assert_eq!(ask(link, "password123").await.status, StatusCode::NOT_FOUND);
    let r = ask(bind, "password123").await;
    assert!(r.body.to_string().contains("邮件"), "{}", r.body);

    let setup = ask(totp, "password123").await;
    assert_eq!(setup.status, StatusCode::OK, "{}", setup.body);
    let secret = setup.body["secret"].as_str().unwrap().to_string();
    let enabled = post(
        &app,
        "/api/v1/auth/security/totp/enable",
        Some(&user),
        json!({ "setup_id": setup.body["setup_id"], "code": app_code(&secret, 0) }),
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.body);

    // With two-step verification on, the password alone is not enough.
    assert_eq!(security().await["proof"], "code");
    let refused = ask(passkey, "password123").await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    let recovery = enabled.body["recovery_codes"][0].as_str().unwrap();
    assert_eq!(ask(passkey, recovery).await.status, StatusCode::OK);

    // Spaces around a password belong to it.
    let body = json!({ "username": "spacey", "password": " pass word " });
    let r = post(&app, "/api/v1/auth/register", None, body).await;
    let spacey = r.body["token"].as_str().unwrap().to_string();
    age_sessions(&state);
    let body = json!({ "proof": " pass word " });
    let r = post(&app, passkey, Some(&spacey), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    // The password cannot be found by trying, here or by changing it.
    let mallory = register(&app, "mallory", "").await;
    age_sessions(&state);
    let mut last = StatusCode::OK;
    for n in 0..11 {
        let body = json!({ "proof": format!("guess-{n}") });
        last = post(&app, passkey, Some(&mallory), body).await.status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let change = call(
        &app,
        "PUT",
        "/api/v1/auth/profile",
        Some(&mallory),
        None,
        json!({ "display_name": "M", "current_password": "password123", "new_password": "password456" }),
    )
    .await;
    assert_eq!(change.status, StatusCode::TOO_MANY_REQUESTS);
}

async fn turn_mail_on(app: &axum::Router, admin: &str) -> Arc<Mutex<Vec<String>>> {
    let (port, mails) = smtp::sink().await;
    let mail = json!({ "enabled": true, "host": "127.0.0.1", "port": port, "security": "none", "from_address": "noreply@thorn.test" });
    let uri = "/api/v1/system/notifications";
    let r = call(app, "PUT", uri, Some(admin), None, json!({ "mail": mail })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    mails
}

#[tokio::test]
async fn asking_for_codes_does_not_tell_which_accounts_exist() {
    let app = app(true);
    let admin = setup_admin(&app).await;
    register(&app, "bob", "bob@example.com").await;
    for name in ["twin1", "twin2"] {
        register(&app, name, "twins@example.com").await;
    }
    let mails = turn_mail_on(&app, &admin).await;
    let r = save_signin(&app, &admin, json!({ "email_code": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    let send = async |account: &str| {
        let body = json!({ "purpose": "reset", "account": account });
        let r = post(&app, "/api/v1/auth/email-code", None, body).await;
        (r.status, r.body)
    };
    let nobody = send("nobody").await;
    assert_eq!(nobody.0, StatusCode::OK, "{}", nobody.1);
    // The second time, bob is within the wait between two codes.
    for account in [
        "bob",
        "bob",
        "nobody",
        "bob@example.com",
        "twins@example.com",
    ] {
        assert_eq!(send(account).await, nobody, "{account}");
    }
    smtp::arrived(&mails, 1).await;

    // Nor do wrong codes, though bob has one waiting.
    let code = last_code(&mails);
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let reset = async |account: &str, code: &str| {
        let body = json!({ "account": account, "code": code, "password": "brand-new-pw" });
        let r = post(&app, "/api/v1/auth/reset-password", None, body).await;
        (r.status, r.body)
    };
    let sign_in = async |account: &str| {
        let body = json!({ "account": account, "code": wrong });
        let r = post(&app, "/api/v1/auth/email-login", None, body).await;
        (r.status, r.body)
    };
    let unknown = reset("nobody", wrong).await;
    assert_eq!(unknown.0, StatusCode::BAD_REQUEST);
    for account in ["bob", "twins@example.com"] {
        assert_eq!(reset(account, wrong).await, unknown, "{account}");
        assert_eq!(sign_in(account).await, unknown, "{account}");
    }
    let (status, body) = reset("bob", &code).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(mails.lock().unwrap().len(), 1);

    // Requests count against the address whoever they are for.
    for _ in 0..4 {
        assert_eq!(send("nobody").await.0, StatusCode::OK);
    }
    for account in ["bob", "nobody"] {
        assert_eq!(send(account).await.0, StatusCode::TOO_MANY_REQUESTS);
    }
}

#[tokio::test]
async fn a_password_reset_removes_passkeys() {
    let (app, state) = with_state(true);
    let admin = setup_admin(&app).await;
    let user = register(&app, "frank", "frank@example.com").await;
    let mails = turn_mail_on(&app, &admin).await;

    let users = call(
        &app,
        "GET",
        "/api/v1/users",
        Some(&admin),
        None,
        Value::Null,
    )
    .await;
    let find = |name: &str| {
        let mut all = users.body.as_array().unwrap().iter();
        all.find(|u| u["username"] == name).unwrap().clone()
    };
    let (frank, root) = (find("frank"), find("admin"));
    let add_passkey = |of: &Value| {
        let id = of["id"].as_i64().unwrap();
        state
            .signin
            .repo
            .insert_passkey(id, &format!("cred-{id}"), "key", -7, 0, "Phone")
            .unwrap();
    };
    let passkeys = |of: &Value| {
        let id = of["id"].as_i64().unwrap();
        state.signin.repo.list_passkeys(id).unwrap().len()
    };
    let set_password = async |of: &Value, password: &str| {
        let mut body = of.clone();
        body["password"] = password.into();
        let uri = format!("/api/v1/users/{}", of["id"]);
        let r = call(&app, "PUT", &uri, Some(&admin), None, body).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    };

    // Changing a password one knows keeps them.
    add_passkey(&frank);
    let r = call(
        &app,
        "PUT",
        "/api/v1/auth/profile",
        Some(&user),
        None,
        json!({ "display_name": "Frank", "email": "frank@example.com", "current_password": "password123", "new_password": "password456" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    add_passkey(&root);
    set_password(&root, "another-admin-pw").await;
    assert_eq!((passkeys(&frank), passkeys(&root)), (1, 1));

    set_password(&frank, "from-an-admin").await;
    assert_eq!(passkeys(&frank), 0);

    add_passkey(&frank);
    let body = json!({ "purpose": "reset", "account": "frank" });
    let r = post(&app, "/api/v1/auth/email-code", None, body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    smtp::arrived(&mails, 1).await;
    let body = json!({ "account": "frank", "code": last_code(&mails), "password": "brand-new-pw" });
    let r = post(&app, "/api/v1/auth/reset-password", None, body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!((passkeys(&frank), passkeys(&root)), (0, 1));
}
