//! Which panel account an external account belongs to, and making one when there is
//! none and registration is open.

use super::contracts::ProviderConfig;
use super::providers::ExternalAccount;
use crate::AppState;
use crate::modules::iam::features::{
    check_register_domain, register_email_required, register_group, validate_username,
};
use crate::shared::errors::{AppError, AppResult};
use crate::shared::security::{generate_random_password, hash_password};
use thorn_data::entities::UserEntity;

/// The linked account; else the one account that has confirmed the address the provider
/// verified (linked from now on); else a new account, if registration is open.
///
/// An account that merely claims the address is not signed in to: anyone could have made
/// it beforehand, to share it with the address's owner once they sign in.
pub fn resolve(
    state: &AppState,
    provider: &ProviderConfig,
    account: &ExternalAccount,
) -> AppResult<UserEntity> {
    let email = account.email.as_deref().unwrap_or("");
    if let Some((id, user_id)) = state
        .signin
        .repo
        .find_identity(&provider.code, &account.subject)?
    {
        state
            .signin
            .repo
            .touch_identity(id, email, &account.display_name)?;
        state.iam.mark_email_verified(user_id, email)?;
        return state.iam.require_user(user_id);
    }
    if !email.is_empty() {
        let (mut matches, claimed): (Vec<_>, Vec<_>) = state
            .iam
            .get_users_by_email(email)?
            .into_iter()
            .partition(|u| u.email_verified);
        match matches.len() {
            0 if claimed.is_empty() => {}
            0 => {
                return Err(AppError::conflict(
                    "这个邮箱已有本站账户，但还没有验证。请先用密码登录，再到个人资料里绑定",
                ));
            }
            1 => {
                let user = matches.remove(0);
                link(state, user.id, provider, account)?;
                return Ok(user);
            }
            _ => {
                return Err(AppError::conflict(
                    "有多个账户使用这个邮箱，无法确定是哪一个，请先用密码登录后在个人资料里绑定",
                ));
            }
        }
    }
    if !state.registration_open()? {
        return Err(AppError::forbidden(format!(
            "这个 {} 账户还没有绑定本站账户。请先用其他方式登录，再到个人资料里绑定",
            provider.name
        )));
    }
    if email.is_empty() && register_email_required(state) {
        return Err(AppError::forbidden(format!(
            "本站注册需要邮箱，但 {} 没有提供已验证的邮箱。请先注册账户，再到个人资料里绑定",
            provider.name
        )));
    }
    check_register_domain(state, email)?;
    let user = create(state, provider, account)?;
    link(state, user.id, provider, account)?;
    Ok(user)
}

/// Links `account` to `user_id`. Fails if it is linked to someone else.
pub fn link(
    state: &AppState,
    user_id: i64,
    provider: &ProviderConfig,
    account: &ExternalAccount,
) -> AppResult<()> {
    let email = account.email.as_deref().unwrap_or("");
    match state
        .signin
        .repo
        .find_identity(&provider.code, &account.subject)?
    {
        Some((_, owner)) if owner != user_id => {
            return Err(AppError::conflict(format!(
                "这个 {} 账户已经绑定了本站的另一个账户",
                provider.name
            )));
        }
        Some((id, _)) => state
            .signin
            .repo
            .touch_identity(id, email, &account.display_name)?,
        None => {
            state.signin.repo.insert_identity(
                user_id,
                &provider.code,
                &account.subject,
                email,
                &account.display_name,
            )?;
        }
    }
    // Providers only pass on addresses they have verified themselves.
    state.iam.mark_email_verified(user_id, email)
}

/// `hint` cut down to what usernames may hold.
fn username_base(hint: &str) -> String {
    let base: String = hint
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    base.trim_matches(|c| matches!(c, '_' | '-' | '.'))
        .to_string()
}

fn create(
    state: &AppState,
    provider: &ProviderConfig,
    account: &ExternalAccount,
) -> AppResult<UserEntity> {
    let mut base = username_base(&account.username_hint);
    if base.len() < 3 {
        base = username_base(&format!("{}_{}", provider.kind, account.subject));
    }
    let mut username = None;
    for n in 0..20 {
        let candidate = if n == 0 {
            base.clone()
        } else {
            format!("{base}{}", n + 1)
        };
        let candidate = validate_username(&candidate)?;
        if state.iam.get_user_by_username(&candidate)?.is_none() {
            username = Some(candidate);
            break;
        }
    }
    let username = match username {
        Some(u) => u,
        None => {
            let tail = crate::shared::ttl_store::random_id()[..6].to_ascii_lowercase();
            validate_username(&format!("{base}_{tail}"))?
        }
    };
    let display_name = if account.display_name.is_empty() {
        username.clone()
    } else {
        account.display_name.clone()
    };
    let group = register_group(state)?;
    // No password anyone knows: the user signs in through the provider, or sets one
    // with 忘记密码 once the account has an email.
    let password = hash_password(&generate_random_password(32));
    let user = state.iam.create_user(
        &username,
        &display_name,
        account.email.as_deref().unwrap_or(""),
        &password,
        group.id,
        true,
        &format!("通过 {} 注册", provider.name),
    )?;
    tracing::info!(event = "signin.account_created", username = %user.username, provider = %provider.code, "account created on first external sign-in");
    Ok(user)
}

#[cfg(test)]
mod tests {
    use super::username_base;

    #[test]
    fn hints_become_usernames() {
        assert_eq!(username_base("Alice Smith"), "alice_smith");
        assert_eq!(username_base("__bob.__"), "bob");
        assert_eq!(username_base("张三"), "");
        assert_eq!(username_base(&"x".repeat(60)).len(), 40);
    }
}
