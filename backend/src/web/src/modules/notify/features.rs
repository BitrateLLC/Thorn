use super::contracts::{
    NotificationSettings, NotificationSettingsView, TestMailReq, TestTelegramReq,
    UpdateNotificationSettingsReq,
};
use super::notifier::format_time;
use super::{mailer, telegram};
use crate::AppState;
use crate::modules::mail::outbox::TEST;
use crate::shared::errors::{AppError, AppResult};
use chrono::Utc;

pub fn get_settings(state: &AppState) -> AppResult<NotificationSettingsView> {
    Ok((&state.notify.repo().load()?).into())
}

/// Saves the settings. An empty password or bot token keeps the stored one, as long as
/// it still goes where it went before.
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
    trim(&mut next);
    keep_secrets(&mut next, &stored)?;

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
    trim(&mut settings);
    keep_secrets(&mut settings, &stored)?;
    let site = state.notify.sender_name(&settings);
    let subject = format!("【{site}】测试邮件");
    let body = format!(
        "这是一封来自 {site} 的测试邮件。\n收到这封邮件，说明 SMTP 设置可以正常发信。\n\n发送时间：{}\n",
        format_time(Utc::now().timestamp())
    );
    let message = mailer::Outgoing {
        to: req.to,
        subject: subject.clone(),
        body: mailer::Body::Text(body),
        unsubscribe: None,
    };
    state
        .mail
        .send(&settings.mail, TEST, None, message, &subject)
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
    trim(&mut settings);
    keep_secrets(&mut settings, &stored)?;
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

/// Fills an empty password or bot token with the stored one. A stored secret only goes
/// to the server it was saved for: whoever may change the settings cannot read it, and
/// must not get it by pointing the address at a server of their own.
fn keep_secrets(next: &mut NotificationSettings, stored: &NotificationSettings) -> AppResult<()> {
    if next.mail.password.is_empty() && !stored.mail.password.is_empty() {
        // The host decides who receives it, and a change of the encryption could send it
        // in the clear.
        let (a, b) = (&next.mail, &stored.mail);
        if (&a.host, a.security) != (&b.host, b.security) {
            return Err(AppError::bad_request(
                "改了 SMTP 服务器或加密方式后，请重新填写密码",
            ));
        }
        next.mail.password = stored.mail.password.clone();
    }
    if next.telegram.bot_token.is_empty() && !stored.telegram.bot_token.is_empty() {
        if next.telegram.api_base != stored.telegram.api_base {
            return Err(AppError::bad_request(
                "改了 Telegram API 地址后，请重新填写 Bot Token",
            ));
        }
        next.telegram.bot_token = stored.telegram.bot_token.clone();
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::notify::contracts::MailSecurity;

    fn stored() -> NotificationSettings {
        let mut s = NotificationSettings::default();
        s.mail.host = "smtp.example.com".into();
        s.mail.port = 465;
        s.mail.username = "panel".into();
        s.mail.password = "mail-secret".into();
        s.telegram.bot_token = "123:bot-secret".into();
        s
    }

    #[test]
    fn stored_secrets_only_go_to_the_server_they_were_saved_for() {
        let stored = stored();
        let mut same = stored.clone();
        same.mail.password.clear();
        same.telegram.bot_token.clear();
        keep_secrets(&mut same, &stored).unwrap();
        assert_eq!(same.mail.password, "mail-secret");
        assert_eq!(same.telegram.bot_token, "123:bot-secret");

        let mut port = same.clone();
        port.mail.password.clear();
        port.mail.port = 587;
        keep_secrets(&mut port, &stored).unwrap();
        assert_eq!(port.mail.password, "mail-secret");

        let mut clear = same.clone();
        clear.mail.password.clear();
        clear.mail.security = MailSecurity::None;
        assert!(keep_secrets(&mut clear, &stored).is_err());

        let mut mail = same.clone();
        mail.mail.password.clear();
        mail.mail.host = "smtp.attacker.example".into();
        assert!(keep_secrets(&mut mail, &stored).is_err());
        mail.mail.password = "new".into();
        keep_secrets(&mut mail, &stored).unwrap();
        assert_eq!(mail.mail.password, "new");

        let mut bot = same.clone();
        bot.telegram.bot_token.clear();
        bot.telegram.api_base = "https://attacker.example".into();
        assert!(keep_secrets(&mut bot, &stored).is_err());
    }
}
