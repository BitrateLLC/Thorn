-- Links to providers that are no longer in the sign-in settings. Removing a provider takes
-- its links along from now on.
DELETE FROM user_identities WHERE NOT EXISTS (
    SELECT 1 FROM system_settings s, json_each(s.value, '$.providers') p
    WHERE s.key = 'signin' AND json_extract(p.value, '$.code') = user_identities.provider
);
