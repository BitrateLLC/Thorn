-- Money users keep with the site, by currency.
CREATE TABLE balances (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency TEXT NOT NULL,
    cents INTEGER NOT NULL CHECK (cents >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, currency)
);

-- Every change of a balance, never altered.
CREATE TABLE balance_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    currency TEXT NOT NULL,
    -- negative when something was paid
    cents INTEGER NOT NULL,
    -- what was left afterwards
    balance INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('topup', 'payment', 'refund', 'adjust')),
    order_no TEXT,
    note TEXT NOT NULL DEFAULT '',
    -- the administrator, if one did it
    actor TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_balance_entries_user ON balance_entries(user_id, id);

-- Money on its way into a balance. Stays when the account is gone, as orders do.
CREATE TABLE topups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_no TEXT NOT NULL UNIQUE,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    username TEXT NOT NULL,
    amount_cents INTEGER NOT NULL,
    currency TEXT NOT NULL,
    provider TEXT NOT NULL,
    provider_trade_no TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending', 'paid', 'cancelled')),
    checkout_url TEXT,
    instructions TEXT,
    created_at INTEGER NOT NULL,
    paid_at INTEGER,
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_topups_user ON topups(user_id, id);
CREATE INDEX idx_topups_status ON topups(status, created_at);
