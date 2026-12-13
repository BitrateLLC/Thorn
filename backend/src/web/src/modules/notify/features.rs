use super::contracts::{
    NotificationSettings, NotificationSettingsView, TestMailReq, TestTelegramReq,
    UpdateNotificationSettingsReq,
};
use super::notifier::{format_time, sender_name};
use super::{mailer, telegram};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

pub fn get_settings(state: &AppState) -> AppResult<NotificationSettingsView> {
    Ok((&state.notify.repo().load()?).into())
}

/// Saves the settings. An empty password or bot token keeps the stored one.
pub fn update_settings(
    state: &AppState,
    req: UpdateNotificationSettingsReq,
) -> AppResult<NotificationSettingsView> {
    let stored = state.notify.repo().load()?;
    let mut next = NotificationSettings {
        mail: req.mail,
        telegram: req.telegram,
        events: req.events,
    };
    keep_secrets(&mut next, &stored);
    trim(&mut next);

    if next.mail.enabled {
        mailer::validate(&next.mail)
            .map_err(|e| AppError::bad_request(format!("邮件设置：{e}")))?;
    }
    if next.telegram.enabled {
        telegram::validate(&next.telegram)
            .map_err(|e| AppError::bad_request(format!("Telegram 设置：{e}")))?;
    }
    if !(1..=30).contains(&next.events.expiry_reminder_days) {
        return Err(AppError::bad_request("到期提醒需提前 1 到 30 天"));
    }

    state.notify.repo().save(&next)?;
    Ok((&next).into())
}

/// Sends a test mail with the settings on the page (saved or not).
pub async fn send_test_mail(state: &AppState, req: TestMailReq) -> AppResult<()> {
    let stored = state.notify.repo().load()?;
    let mut settings = NotificationSettings {
        mail: req.mail,
        ..stored.clone()
    };
    keep_secrets(&mut settings, &stored);
    trim(&mut settings);
    let site = sender_name(&settings);
    let body = format!(
        "这是一封来自 {site} 的测试邮件。\n收到这封邮件，说明 SMTP 设置可以正常发信。\n\n发送时间：{}\n",
        format_time(Utc::now().timestamp())
    );
    mailer::send(
        &settings.mail,
        &req.to,
        &format!("【{site}】测试邮件"),
        body,
    )
    .await
    .map_err(|e| AppError::bad_request(format!("发送失败：{e}")))
}

/// Sends a test Telegram message with the settings on the page (saved or not).
pub async fn send_test_telegram(state: &AppState, req: TestTelegramReq) -> AppResult<()> {
    let stored = state.notify.repo().load()?;
    let mut settings = NotificationSettings {
        telegram: req.telegram,
        ..stored.clone()
    };
    keep_secrets(&mut settings, &stored);
    trim(&mut settings);
    let html = format!(
        "✅ <b>Thorn 测试消息</b>\n收到这条消息，说明 Telegram 通知可以正常推送。\n发送时间：{}",
        format_time(Utc::now().timestamp())
    );
    state
        .notify
        .telegram()
        .send(&settings.telegram, &html)
        .await
        .map_err(|e| AppError::bad_request(format!("发送失败：{e}")))
}

fn keep_secrets(next: &mut NotificationSettings, stored: &NotificationSettings) {
    if next.mail.password.is_empty() {
        next.mail.password = stored.mail.password.clone();
    }
    if next.telegram.bot_token.trim().is_empty() {
        next.telegram.bot_token = stored.telegram.bot_token.clone();
    }
}

fn trim(s: &mut NotificationSettings) {
    for field in [
        &mut s.mail.host,
        &mut s.mail.username,
        &mut s.mail.from_address,
        &mut s.mail.from_name,
        &mut s.telegram.bot_token,
        &mut s.telegram.chat_id,
        &mut s.telegram.api_base,
    ] {
        *field = field.trim().to_string();
    }
}
