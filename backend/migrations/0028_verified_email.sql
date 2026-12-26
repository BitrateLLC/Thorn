-- The address the user has proven to be theirs, lower case. Their email counts as confirmed
-- while it is this one, so changing it takes that back.
ALTER TABLE users ADD COLUMN verified_email TEXT NOT NULL DEFAULT '';
-- What can still be told about earlier accounts: a linked account with the same address,
-- which the provider had verified, or a code that was used (those are kept for a day).
UPDATE users SET verified_email = lower(email)
WHERE email <> '' AND (
    EXISTS (
        SELECT 1 FROM user_identities i
        WHERE i.user_id = users.id AND lower(i.email) = lower(users.email)
    )
    OR EXISTS (
        SELECT 1 FROM email_codes c
        WHERE c.consumed_at IS NOT NULL AND lower(c.email) = lower(users.email)
          AND (c.user_id = users.id OR c.purpose = 'register')
    )
);
