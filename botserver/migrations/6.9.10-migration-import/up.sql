-- #3092 — migration import from an external assistant export bundle.
--
-- One row per import run (`migration_imports`) plus one row per item the run
-- touched (`migration_import_items`). Both tables are append-only: a re-import
-- of the same bundle appends a NEW run and marks every item
-- `skipped-duplicate`, instead of rewriting the rows of the previous run, so
-- the audit trail records what the importer did rather than what it believes
-- now. Nothing in these tables is ever UPDATEd or DELETEd by the importer.
--
-- Every row is tenant-scoped by `org_id`/`branch_id`/`bot_id`; no query of the
-- importer may cross those three columns, which is what keeps one org's
-- imported conversations, memory, skills and files invisible to another.
CREATE TABLE IF NOT EXISTS migration_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    requested_by UUID NOT NULL,
    bundle_sha256 VARCHAR(64) NOT NULL,
    bundle_format VARCHAR(32) NOT NULL,
    bundle_bytes BIGINT NOT NULL DEFAULT 0,
    phase VARCHAR(16) NOT NULL DEFAULT 'dry-run',
    counts JSONB NOT NULL DEFAULT '{}'::jsonb,
    imported INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS migration_import_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    import_id UUID NOT NULL REFERENCES migration_imports (id) ON DELETE CASCADE,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    kind VARCHAR(16) NOT NULL,
    source_key VARCHAR(255) NOT NULL,
    label VARCHAR(255) NOT NULL,
    item_sha256 VARCHAR(64) NOT NULL,
    status VARCHAR(24) NOT NULL,
    detail TEXT,
    target_ref VARCHAR(255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Idempotency enforced by the database: inside one tenant scope an item
-- identity (`kind` plus the deterministic `source_key`) may be recorded as
-- `applied` at most once, so re-importing the same bundle cannot create a
-- second copy of a conversation, a memory, a skill or a file.
CREATE UNIQUE INDEX IF NOT EXISTS idx_migration_import_items_applied
    ON migration_import_items (branch_id, bot_id, kind, source_key)
    WHERE status = 'applied';

CREATE INDEX IF NOT EXISTS idx_migration_import_items_run
    ON migration_import_items (import_id, kind, status);

CREATE INDEX IF NOT EXISTS idx_migration_imports_scope_created
    ON migration_imports (branch_id, bot_id, created_at DESC);