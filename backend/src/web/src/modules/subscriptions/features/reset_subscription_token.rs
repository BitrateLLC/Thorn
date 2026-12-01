use super::common::to_sub_view;
use crate::AppState;
use crate::modules::subscriptions::contracts::UserSubscriptionView;
use crate::modules::subscriptions::projection::sync_online_node_users;
use crate::shared::errors::AppResult;
use crate::shared::security::{
    generate_base64_bytes, generate_random_password, generate_sub_token, generate_uuid_v4,
};
use chrono::Utc;

pub async fn reset_subscription_token(
    state: &AppState,
    user_id: i64,
    rotate_proxy_creds: bool,
) -> AppResult<UserSubscriptionView> {
    let user = state.iam.require_user(user_id)?;
    let new_token = generate_sub_token();
    let (new_uuid, new_pw, new_ss16, new_ss32) = if rotate_proxy_creds {
        (
            Some(generate_uuid_v4()),
            Some(generate_random_password(24)),
            Some(generate_base64_bytes(16)),
            Some(generate_base64_bytes(32)),
        )
    } else {
        (None, None, None, None)
    };
    let sub = state.subscriptions.rotate_subscription_credentials(
        user_id,
        &new_token,
        new_uuid.as_deref(),
        new_pw.as_deref(),
        new_ss16.as_deref(),
        new_ss32.as_deref(),
    )?;
    if rotate_proxy_creds {
        let _ = sync_online_node_users(state, None, "subscription credentials rotated").await;
    }
    let plan = match sub.plan_id {
        Some(pid) => state.subscriptions.get_plan(pid)?,
        None => None,
    };
    let now = Utc::now().timestamp();
    Ok(to_sub_view(
        sub,
        Some(&user.username),
        Some(&user.display_name),
        plan.as_ref(),
        now,
    ))
}
