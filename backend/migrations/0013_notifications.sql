-- Mail and Telegram notifications.
--
-- system_settings holds panel-wide settings as JSON per key (for now: `notifications`,
-- the SMTP and Telegram configuration plus which events notify).
-- subscription_reminders records which expiry reminders were sent. The key includes
-- expires_at, so a renewed subscription is reminded again before its new end date.

CREATE TABLE IF NOT EXISTS system_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS subscription_reminders (
    subscription_id INTEGER NOT NULL REFERENCES user_subscriptions(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    sent_at INTEGER NOT NULL,
    PRIMARY KEY (subscription_id, kind, expires_at)
);
