-- #4660 — bind Notes data to the authenticated user, organization and branch.
-- Existing owner_id values are retained on app_notes for resource_permissions
-- compatibility. A legacy owner is mapped only when it resolves to exactly
-- one user, exactly one organization membership, and exactly one active branch.

ALTER TABLE app_notes
    ADD COLUMN IF NOT EXISTS owner_user_id UUID,
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

ALTER TABLE app_note_groups
    ADD COLUMN IF NOT EXISTS owner_user_id UUID,
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

ALTER TABLE app_note_preferences
    ADD COLUMN IF NOT EXISTS owner_user_id UUID,
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

ALTER TABLE app_note_user_prefs
    ADD COLUMN IF NOT EXISTS owner_user_id UUID,
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

ALTER TABLE app_note_migrations
    ADD COLUMN IF NOT EXISTS owner_user_id UUID,
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

-- The stable key is at most 110 characters: three 36-character UUID strings
-- plus two separators. Existing state tables use TEXT owner_id columns.
CREATE TEMP TABLE notes_scope_owners ON COMMIT DROP AS
WITH legacy_owners AS (
    SELECT owner_id FROM app_notes
    UNION SELECT owner_id FROM app_note_groups
    UNION SELECT owner_id FROM app_note_preferences
    UNION SELECT owner_id FROM app_note_user_prefs
    UNION SELECT owner_id FROM app_note_migrations
), candidates AS (
    SELECT DISTINCT lower(l.owner_id) AS owner_key, u.id AS owner_user_id,
           membership.org_id, branch.id AS branch_id
      FROM legacy_owners l
      JOIN users u
        ON lower(l.owner_id) = lower(u.email)
        OR lower(l.owner_id) = lower(u.id::text)
      JOIN user_organizations membership ON membership.user_id = u.id
      JOIN branches branch ON branch.org_id = membership.org_id AND branch.is_active = TRUE
     WHERE NOT EXISTS (SELECT 1 FROM user_organizations other
                        WHERE other.user_id = u.id AND other.org_id <> membership.org_id)
), unique_scope AS (
    SELECT owner_key,
           (array_agg(DISTINCT owner_user_id ORDER BY owner_user_id))[1] AS owner_user_id,
           (array_agg(DISTINCT org_id ORDER BY org_id))[1] AS org_id,
           (array_agg(DISTINCT branch_id ORDER BY branch_id))[1] AS branch_id
      FROM candidates
     GROUP BY owner_key
    HAVING count(DISTINCT owner_user_id) = 1
       AND count(DISTINCT org_id) = 1
       AND count(DISTINCT branch_id) = 1
)
SELECT owner_key, owner_user_id, org_id, branch_id,
       owner_user_id::text || ':' || org_id::text || ':' || branch_id::text AS scope_owner_id
  FROM unique_scope;

-- Notes keep owner_id unchanged for compatibility with existing grants.
UPDATE app_notes n
   SET owner_user_id = s.owner_user_id, org_id = s.org_id, branch_id = s.branch_id
  FROM notes_scope_owners s
 WHERE lower(n.owner_id) = s.owner_key
   AND n.owner_user_id IS NULL AND n.org_id IS NULL AND n.branch_id IS NULL;

UPDATE app_note_groups g
   SET owner_user_id = s.owner_user_id, org_id = s.org_id,
       branch_id = s.branch_id, owner_id = s.scope_owner_id
  FROM notes_scope_owners s
 WHERE lower(g.owner_id) = s.owner_key
   AND g.owner_user_id IS NULL AND g.org_id IS NULL AND g.branch_id IS NULL;

UPDATE app_note_preferences p
   SET owner_user_id = s.owner_user_id, org_id = s.org_id,
       branch_id = s.branch_id, owner_id = s.scope_owner_id
  FROM notes_scope_owners s, app_notes n
 WHERE lower(p.owner_id) = s.owner_key
   AND n.id = p.note_id
   AND n.org_id = s.org_id AND n.branch_id = s.branch_id
   AND (p.group_id IS NULL OR EXISTS (
       SELECT 1 FROM app_note_groups g WHERE g.id = p.group_id
         AND g.owner_user_id = s.owner_user_id AND g.org_id = s.org_id AND g.branch_id = s.branch_id
   ))
   AND p.owner_user_id IS NULL AND p.org_id IS NULL AND p.branch_id IS NULL;

UPDATE app_note_user_prefs p
   SET owner_user_id = s.owner_user_id, org_id = s.org_id,
       branch_id = s.branch_id, owner_id = s.scope_owner_id
  FROM notes_scope_owners s
 WHERE lower(p.owner_id) = s.owner_key
   AND p.owner_user_id IS NULL AND p.org_id IS NULL AND p.branch_id IS NULL;

UPDATE app_note_migrations m
   SET owner_user_id = s.owner_user_id, org_id = s.org_id,
       branch_id = s.branch_id, owner_id = s.scope_owner_id
  FROM notes_scope_owners s
 WHERE lower(m.owner_id) = s.owner_key
   AND m.owner_user_id IS NULL AND m.org_id IS NULL AND m.branch_id IS NULL;

DROP INDEX IF EXISTS uq_app_notes_owner_client_key;
CREATE UNIQUE INDEX IF NOT EXISTS uq_app_notes_scoped_client_key
    ON app_notes (owner_user_id, org_id, branch_id, client_key)
    WHERE owner_user_id IS NOT NULL AND org_id IS NOT NULL AND branch_id IS NOT NULL
      AND client_key IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_app_notes_scope
    ON app_notes (org_id, branch_id, owner_user_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_app_note_groups_scope
    ON app_note_groups (org_id, branch_id, owner_user_id);
CREATE INDEX IF NOT EXISTS idx_app_note_preferences_scope
    ON app_note_preferences (org_id, branch_id, owner_user_id, note_id);
CREATE INDEX IF NOT EXISTS idx_app_note_user_prefs_scope
    ON app_note_user_prefs (org_id, branch_id, owner_user_id);
CREATE INDEX IF NOT EXISTS idx_app_note_migrations_scope
    ON app_note_migrations (org_id, branch_id, owner_user_id);

DROP TABLE pg_temp.notes_scope_owners;
