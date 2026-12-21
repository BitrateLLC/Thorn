//! Checking what the Telegram Login Widget hands the page after a user confirms
//! (<https://core.telegram.org/widgets/login#checking-authorization>).

use ring::hmac;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// How old a confirmation may be.
pub const MAX_AGE_SECS: i64 = 600;

/// A Telegram account, as the widget reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct TelegramUser {
    pub id: String,
    pub username: String,
    pub name: String,
}

/// Checks the widget's `hash` with the bot token: HMAC-SHA256 over the other fields,
/// sorted and joined with newlines, keyed with SHA-256 of the token.
pub fn verify(
    bot_token: &str,
    fields: &BTreeMap<String, String>,
    now: i64,
) -> Result<TelegramUser, &'static str> {
    let hash = fields.get("hash").ok_or("缺少 Telegram 签名")?;
    let check: Vec<String> = fields
        .iter()
        .filter(|(k, _)| k.as_str() != "hash")
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let key = hmac::Key::new(hmac::HMAC_SHA256, &Sha256::digest(bot_token.as_bytes()));
    let expected = hmac::sign(&key, check.join("\n").as_bytes());
    let given = decode_hex(hash).ok_or("Telegram 签名格式不对")?;
    if !crate::shared::security::constant_time_eq(expected.as_ref(), &given) {
        return Err("Telegram 签名校验失败");
    }
    let auth_date: i64 = fields
        .get("auth_date")
        .and_then(|v| v.parse().ok())
        .ok_or("缺少 Telegram 授权时间")?;
    if now - auth_date > MAX_AGE_SECS || auth_date - now > 60 {
        return Err("Telegram 授权已过期，请重新登录");
    }
    let id = fields
        .get("id")
        .filter(|v| !v.is_empty())
        .ok_or("缺少 Telegram 用户 ID")?;
    let get = |k: &str| {
        fields
            .get(k)
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let name = [get("first_name"), get("last_name")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Ok(TelegramUser {
        id: id.clone(),
        username: get("username"),
        name,
    })
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed(token: &str, mut fields: BTreeMap<String, String>) -> BTreeMap<String, String> {
        let check: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let key = hmac::Key::new(hmac::HMAC_SHA256, &Sha256::digest(token.as_bytes()));
        let mac = hmac::sign(&key, check.join("\n").as_bytes());
        let hex: String = mac.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        fields.insert("hash".into(), hex);
        fields
    }

    #[test]
    fn only_fresh_data_signed_with_the_bot_token_passes() {
        let now = 1_700_000_000;
        let fields: BTreeMap<String, String> = [
            ("id", "42"),
            ("first_name", "Ada"),
            ("last_name", "L"),
            ("username", "ada"),
            ("auth_date", "1700000000"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let data = signed("123:abc", fields);
        let user = verify("123:abc", &data, now + 5).unwrap();
        assert_eq!(
            user,
            TelegramUser {
                id: "42".into(),
                username: "ada".into(),
                name: "Ada L".into()
            }
        );
        assert!(verify("123:other", &data, now).is_err());
        assert!(verify("123:abc", &data, now + MAX_AGE_SECS + 1).is_err());
        let mut forged = data.clone();
        forged.insert("id".into(), "43".into());
        assert!(verify("123:abc", &forged, now).is_err());
    }
}
