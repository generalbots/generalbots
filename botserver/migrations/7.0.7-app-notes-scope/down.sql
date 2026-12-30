-- Scoped client keys can repeat across branches, so rollback may require
-- resolving those duplicates before the legacy global unique index can exist.
DROP INDEX IF EXISTS idx_app_note_migrations_scope;
DROP INDEX IF EXISTS idx_app_note_user_prefs_scope;
DROP INDEX IF EXISTS idx_app_note_preferences_scope;
DROP INDEX IF EXISTS idx_app_note_groups_scope;
DROP INDEX IF EXISTS idx_app_notes_scope;
DROP INDEX IF EXISTS uq_app_notes_scoped_client_key;

CREATE UNIQUE INDEX IF NOT EXISTS uq_app_notes_owner_client_key
    ON app_notes (owner_id, client_key)
    WHERE client_key IS NOT NULL;

-- Restore the account key used by the previous release. A collision must
-- abort rollback rather than merge two boards or lose their reminders.
UPDATE app_note_preferences p
   SET owner_id = COALESCE(NULLIF(btrim(u.email), ''), u.id::text)
  FROM users u WHERE p.owner_user_id = u.id;

UPDATE app_note_groups p
   SET owner_id = COALESCE(NULLIF(btrim(u.email), ''), u.id::text)
  FROM users u WHERE p.owner_user_id = u.id;

UPDATE app_note_user_prefs p
   SET owner_id = COALESCE(NULLIF(btrim(u.email), ''), u.id::text)
  FROM users u WHERE p.owner_user_id = u.id;

UPDATE app_note_migrations p
   SET owner_id = COALESCE(NULLIF(btrim(u.email), ''), u.id::text)
  FROM users u WHERE p.owner_user_id = u.id;

ALTER TABLE app_note_migrations
    DROP COLUMN IF EXISTS branch_id,
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS owner_user_id;
ALTER TABLE app_note_user_prefs
    DROP COLUMN IF EXISTS branch_id,
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS owner_user_id;
ALTER TABLE app_note_preferences
    DROP COLUMN IF EXISTS branch_id,
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS owner_user_id;
ALTER TABLE app_note_groups
    DROP COLUMN IF EXISTS branch_id,
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS owner_user_id;
ALTER TABLE app_notes
    DROP COLUMN IF EXISTS branch_id,
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS owner_user_id;
