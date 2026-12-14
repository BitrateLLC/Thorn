-- One-time email verification codes: registering, binding a new email, resetting a password.
CREATE TABLE IF NOT EXISTS email_codes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    purpose TEXT NOT NULL,              -- register | bind | reset
    email TEXT NOT NULL,                -- lower-cased address the code was sent to
    user_id INTEGER,                    -- bind / reset: the account it belongs to
    code_hash TEXT NOT NULL,            -- sha256 of purpose:email:code; '' marks a send that was skipped
    client_ip TEXT NOT NULL DEFAULT '', -- for per-IP send limits
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    consumed_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_email_codes_lookup ON email_codes (purpose, email, created_at);
CREATE INDEX IF NOT EXISTS idx_email_codes_ip ON email_codes (client_ip, created_at);
