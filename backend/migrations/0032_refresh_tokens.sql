-- A sign-in is now a session with two kinds of token: a refresh token the browser keeps in
-- a cookie and trades in for access tokens, and the short-lived access tokens requests
-- carry. Sessions from before had one token for both, so everyone signs in once more.
DROP TABLE user_sessions;

CREATE TABLE user_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    scope TEXT NOT NULL DEFAULT 'portal' CHECK (scope IN ('portal', 'admin')),
    -- the part of the refresh token that stays the same for the whole session
    family_hash TEXT NOT NULL UNIQUE,
    refresh_hash TEXT NOT NULL,
    -- the refresh token before the current one, taken for a moment after the change
    previous_hash TEXT,
    -- each refresh token is made from the one before and this key
    rotation_key TEXT NOT NULL,
    rotated_at INTEGER NOT NULL,
    ip_addr TEXT,
    user_agent TEXT,
    expires_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_user_sessions_user_id ON user_sessions(user_id);
CREATE INDEX idx_user_sessions_expires_at ON user_sessions(expires_at);

CREATE TABLE user_access_tokens (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES user_sessions(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at INTEGER NOT NULL
);

CREATE INDEX idx_user_access_tokens_session_id ON user_access_tokens(session_id);
CREATE INDEX idx_user_access_tokens_expires_at ON user_access_tokens(expires_at);
