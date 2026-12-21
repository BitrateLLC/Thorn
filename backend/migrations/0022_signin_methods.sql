-- Ways to sign in besides a password: external accounts (OIDC, OAuth, Telegram),
-- passkeys, and a second factor (TOTP).

-- An account at an identity provider, linked to a panel user.
CREATE TABLE IF NOT EXISTS user_identities (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,            -- code of the provider in the sign-in settings
    subject TEXT NOT NULL,             -- the provider's stable id of the account
    email TEXT NOT NULL DEFAULT '',    -- as the provider reported it, for display
    display_name TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    last_used_at INTEGER,
    UNIQUE (provider, subject)
);
CREATE INDEX IF NOT EXISTS idx_user_identities_user ON user_identities (user_id);

-- WebAuthn credentials.
CREATE TABLE IF NOT EXISTS user_passkeys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    credential_id TEXT NOT NULL UNIQUE, -- base64url
    public_key TEXT NOT NULL,           -- SubjectPublicKeyInfo, base64url
    algorithm INTEGER NOT NULL,         -- COSE algorithm: -7 ES256, -8 EdDSA, -257 RS256
    sign_count INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    last_used_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_user_passkeys_user ON user_passkeys (user_id);

-- Time-based one-time passwords (RFC 6238), one per user.
CREATE TABLE IF NOT EXISTS user_totp (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    secret TEXT NOT NULL,               -- base32
    last_step INTEGER NOT NULL DEFAULT 0, -- the last time step used, so a code works once
    recovery_codes TEXT NOT NULL DEFAULT '[]', -- JSON list of sha256 hashes of unused codes
    created_at INTEGER NOT NULL
);
