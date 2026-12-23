//! Telegram Login. The page opens Telegram's sign-in window for the bot; what Telegram hands
//! back is signed with the bot token and checked in [`crate::modules::signin::telegram`].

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
            help: "用 @BotFather 创建机器人，再对它发送 /setdomain 设置面板域名",
            fields: vec![FieldSpec::secret("bot_token", "Bot Token").required()],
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
        // A token is `<bot id>:<secret>`; the id is public, the rest never leaves the server.
        let (id, _) = config.get("bot_token").split_once(':')?;
        (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
    }
}
