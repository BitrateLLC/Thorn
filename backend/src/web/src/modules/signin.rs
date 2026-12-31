//! Ways of signing in besides a username and password: an account at an identity
//! provider (OIDC/SSO, Google, GitHub, Telegram), a passkey, a code by email, and
//! two-step verification on top.
//!
//! Every method ends in [`flow::finish`], which asks for the second factor if the user
//! has one and otherwise opens the session through `iam`. Methods know nothing of each
//! other; `iam` knows nothing of them. Providers are pluggable: see [`providers`].

pub mod accounts;
pub mod confirm;
pub mod contracts;
pub mod controller;
pub mod email_code;
pub mod external;
pub mod flow;
pub mod passkeys;
pub mod profile;
pub mod providers;
pub mod repositories;
pub mod second_factor;
pub mod settings;
pub mod telegram;
pub mod totp;
pub mod webauthn;

use crate::shared::errors::AppError;
use crate::shared::security::AttemptLimiter;
use crate::shared::ttl_store::TtlStore;
use contracts::SigninReply;
use providers::Providers;
use repositories::SigninRepository;
use std::time::Duration;
use thorn_data::Database;

/// What a sign-in started in one request and finishes in another.
pub enum Pending {
    /// On the way to a provider and back.
    External {
        provider: String,
        /// SHA-256 of the browser cookie set at the start.
        browser: String,
        intent: Intent,
        verifier: String,
        nonce: String,
    },
    /// The result of a provider callback, for the page it lands on to pick up.
    Handoff {
        reply: SigninReply,
        /// SHA-256 of the browser cookie: only the browser that signed in may pick it up.
        browser: String,
    },
    /// Signed in with the first factor; the second is to come.
    SecondFactor {
        user_id: i64,
        target: &'static str,
        method: String,
        attempts: u8,
    },
    PasskeyLogin {
        challenge: Vec<u8>,
    },
    PasskeyRegister {
        user_id: i64,
        challenge: Vec<u8>,
    },
    TotpSetup {
        user_id: i64,
        secret: String,
    },
}

#[derive(Clone, Copy)]
pub enum Intent {
    Login {
        target: &'static str,
    },
    /// Linking the account to a signed-in user from the profile.
    Link {
        user_id: i64,
    },
}

/// Sign-in's entry in `AppState`.
#[derive(Clone)]
pub struct Signin {
    pub repo: SigninRepository,
    pub providers: Providers,
    pub pending: TtlStore<Pending>,
    /// What anyone can start without an account. Kept apart, so that filling it up does not
    /// get in the way of those already past the first step.
    pub started: TtlStore<Pending>,
    /// Two-step codes tried per user. A sign-in allows a few, but someone with the password
    /// could start any number of them.
    pub code_limiter: AttemptLimiter,
    pub http: reqwest::Client,
}

impl Signin {
    pub fn new(conn: Database) -> Self {
        Self {
            repo: SigninRepository::new(conn),
            providers: Providers::new(providers::builtin()),
            pending: TtlStore::default(),
            started: TtlStore::default(),
            code_limiter: AttemptLimiter::new(Duration::from_secs(15 * 60), 10),
            http: crate::shared::http_client::outbound(),
        }
    }
}

fn busy() -> AppError {
    AppError::too_many_requests("登录请求过多，请稍后再试")
}
