-- #4660 — PostgreSQL is the source of truth for Sticky Notes.
--
-- Extends the existing app_notes table (6.9.7-app-notes) with optimistic
-- concurrency and legacy client keys, and adds per-user personal state:
-- groups, note preferences (pin/group/reminder), board view preferences and
-- a per-browser legacy-import marker. Every statement is idempotent so the
-- migration can be re-run safely on databases provisioned from older bundles.

ALTER TABLE app_notes
    ADD COLUMN IF NOT EXISTS version BIGINT NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS client_key TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS uq_app_notes_owner_client_key
    ON app_notes (owner_id, client_key)
    WHERE client_key IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_app_notes_client_key
    ON app_notes (client_key);

CREATE TABLE IF NOT EXISTS app_note_groups (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id TEXT NOT NULL,
    name TEXT NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_app_note_groups_owner_name
    ON app_note_groups (owner_id, lower(name));

CREATE TABLE IF NOT EXISTS app_note_preferences (
    owner_id TEXT NOT NULL,
    note_id UUID NOT NULL REFERENCES app_notes(id) ON DELETE CASCADE,
    group_id UUID REFERENCES app_note_groups(id) ON DELETE SET NULL,
    pinned BOOLEAN NOT NULL DEFAULT FALSE,
    reminder_at TIMESTAMPTZ,
    reminder_zone TEXT,
    reminder_state TEXT,
    reminder_snoozed_from TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (owner_id, note_id)
);

CREATE INDEX IF NOT EXISTS idx_app_note_preferences_note
    ON app_note_preferences (note_id);

CREATE INDEX IF NOT EXISTS idx_app_note_preferences_group
    ON app_note_preferences (owner_id, group_id);

CREATE INDEX IF NOT EXISTS idx_app_note_preferences_reminders
    ON app_note_preferences (owner_id, reminder_at)
    WHERE reminder_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS app_note_user_prefs (
    owner_id TEXT PRIMARY KEY,
    view_mode TEXT NOT NULL DEFAULT 'board',
    hidden BOOLEAN NOT NULL DEFAULT FALSE,
    selected_group_id TEXT NOT NULL DEFAULT 'all',
    version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS app_note_migrations (
    owner_id TEXT NOT NULL,
    client_id TEXT NOT NULL,
    migrated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    notes_imported INTEGER NOT NULL DEFAULT 0,
    groups_imported INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (owner_id, client_id)
);
