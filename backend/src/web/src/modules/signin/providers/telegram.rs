//! The Telegram Login Widget. The page shows Telegram's button; what Telegram hands it
//! is signed with the bot token and checked in [`crate::modules::signin::telegram`].

use super::{AuthorizeRequest, BoxFuture, CallbackRequest, ExternalAccount, IdentityProvider};
use crate::modules::signin::contracts::{Flow, ProviderConfig, ProviderMeta};
use crate::modules::signin::telegram::verify;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::form::FieldSpec;

pub struct Telegram;

impl IdentityProvider for Telegram {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            kind: "telegram",
            label: "Telegram",
            flow: Flow::Widget,
            help: "用 @BotFather 创建机器人，再对它发送 /setdomain 把面板域名设为登录域名。Telegram 不提供邮箱，新用户不会按邮箱匹配已有账户。",
            fields: vec![
                FieldSpec::text("bot_username", "机器人用户名")
                    .required()
                    .placeholder("thorn_login_bot")
                    .help("不带 @"),
                FieldSpec::secret("bot_token", "Bot Token").required(),
            ],
        }
    }

    fn authorize<'a>(
        &'a self,
        _req: AuthorizeRequest<'a>,
    ) -> BoxFuture<'a, AppResult<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    fn finish<'a>(&'a self, req: CallbackRequest<'a>) -> BoxFuture<'a, AppResult<ExternalAccount>> {
        Box::pin(async move {
            let user = verify(
                req.config.get("bot_token"),
                req.params,
                chrono::Utc::now().timestamp(),
            )
            .map_err(AppError::bad_request)?;
            Ok(ExternalAccount {
                subject: user.id,
                email: None,
                display_name: if user.name.is_empty() {
                    user.username.clone()
                } else {
                    user.name
                },
                username_hint: user.username,
            })
        })
    }

    fn public_hint(&self, config: &ProviderConfig) -> Option<String> {
        Some(
            config
                .get("bot_username")
                .trim_start_matches('@')
                .to_string(),
        )
    }
}
