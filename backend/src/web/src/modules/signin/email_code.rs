//! Signing in with a code mailed to the account. Sending and checking codes is `iam`'s
//! email-code machinery; this only decides when it is on and where it ends.

use super::contracts::{EmailLoginReq, SigninReply};
use super::{flow, settings};
use crate::AppState;
use crate::modules::iam::contracts::EmailCodeSentView;
use crate::modules::iam::features::{parse_target, send_login_code, verify_login_code};
use crate::shared::errors::{AppError, AppResult};

fn require_on(state: &AppState) -> AppResult<()> {
    if settings::methods(state)?.email_code {
        Ok(())
    } else {
        Err(AppError::bad_request("本站没有开启邮箱验证码登录"))
    }
}

pub async fn send(
    state: &AppState,
    account: &str,
    client_ip: Option<&str>,
) -> AppResult<EmailCodeSentView> {
    require_on(state)?;
    send_login_code(state, account, client_ip).await
}

pub fn login(
    state: &AppState,
    req: EmailLoginReq,
    client_ip: Option<&str>,
    user_agent: Option<&str>,
) -> AppResult<SigninReply> {
    require_on(state)?;
    let target = parse_target(&req.target)?;
    let user = verify_login_code(state, &req.account, &req.code)?;
    flow::finish(
        state,
        &user,
        target,
        "email_code",
        false,
        client_ip,
        user_agent,
    )
}
