-- Sticky Notes used to live only in localStorage, so a note could never be
-- seen by a colleague. Persist them per owner and share them through the
-- existing `resource_permissions` grants (resource_type = 'note').
CREATE TABLE IF NOT EXISTS app_notes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id TEXT NOT NULL,
    owner_name TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '#fef3c7',
    pos_x INTEGER,
    pos_y INTEGER,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_app_notes_owner ON app_notes (owner_id);
CREATE INDEX IF NOT EXISTS idx_app_notes_updated ON app_notes (updated_at DESC);
