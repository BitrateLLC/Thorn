-- Orders stay when the account of their buyer is deleted, so income and refunds can still be
-- looked up. `username` is the name of a deleted buyer; it is empty while the account exists.
ALTER TABLE sub_orders ADD COLUMN username TEXT NOT NULL DEFAULT '';
ALTER TABLE sub_orders ALTER COLUMN user_id DROP NOT NULL;
ALTER TABLE sub_orders DROP CONSTRAINT sub_orders_user_id_fkey;
ALTER TABLE sub_orders ADD CONSTRAINT sub_orders_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE SET NULL;
