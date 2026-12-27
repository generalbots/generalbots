DROP TABLE IF EXISTS app_note_migrations;
DROP TABLE IF EXISTS app_note_user_prefs;
DROP INDEX IF EXISTS idx_app_note_preferences_reminders;
DROP INDEX IF EXISTS idx_app_note_preferences_group;
DROP INDEX IF EXISTS idx_app_note_preferences_note;
DROP TABLE IF EXISTS app_note_preferences;
DROP INDEX IF EXISTS uq_app_note_groups_owner_name;
DROP TABLE IF EXISTS app_note_groups;
DROP INDEX IF EXISTS idx_app_notes_client_key;
DROP INDEX IF EXISTS uq_app_notes_owner_client_key;
ALTER TABLE app_notes
    DROP COLUMN IF EXISTS client_key,
    DROP COLUMN IF EXISTS version;
