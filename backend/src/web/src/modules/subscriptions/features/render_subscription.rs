use super::common::render_for_subscription;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubscriptionPreviewResponse;
use crate::modules::subscriptions::projection::is_subscription_effectively_active;
use crate::modules::subscriptions::renderer::{ClientTarget, RenderMode};
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

pub fn render_for_token(
    state: &AppState,
    token: &str,
    target_param: Option<&str>,
    mode_param: Option<&str>,
    user_agent: Option<&str>,
    sub_url: &str,
    raw_uri: bool,
) -> AppResult<(ClientTarget, String, String, String)> {
    let sub = state
        .subscriptions
        .get_subscription_by_token(token.trim())?
        .ok_or_else(|| AppError::not_found("订阅链接无效或已重置"))?;
    let user = state.iam.require_user(sub.user_id)?;
    if !user.enabled {
        return Err(AppError::forbidden("账号已被禁用"));
    }
    let now = Utc::now().timestamp();
    if !is_subscription_effectively_active(&sub, now) {
        return Err(AppError::forbidden("当前订阅已过期、流量耗尽或被暂停"));
    }

    let mode = RenderMode::parse(mode_param);
    render_for_subscription(
        state,
        &sub,
        target_param,
        mode,
        user_agent,
        sub_url,
        raw_uri,
    )
}

pub fn preview_for_user(
    state: &AppState,
    user_id: i64,
    target_param: Option<&str>,
    mode_param: Option<&str>,
    raw_uri: bool,
) -> AppResult<SubscriptionPreviewResponse> {
    let sub = state
        .subscriptions
        .get_subscription_by_user(user_id)?
        .ok_or_else(|| AppError::not_found("该用户尚未开通订阅"))?;
    let sub_url = format!("/sub/{}", sub.sub_token);
    let mode = RenderMode::parse(mode_param);
    let (target, content_type, userinfo_header, body) =
        render_for_subscription(state, &sub, target_param, mode, None, &sub_url, raw_uri)?;
    Ok(SubscriptionPreviewResponse {
        target: target.as_str().to_string(),
        content_type,
        userinfo_header,
        body,
    })
}
