-- #3096 — translation workspace: drafts, segments, approved versions,
-- glossaries and the per-account spend ledger.
--
-- A translation workspace turns a document (or a chat turn) into a *draft*: the
-- source is split into `translation_segments`, each carrying its own target
-- text, and an approval snapshots every segment into a numbered
-- `translation_version`, which is never rewritten. That is what keeps a
-- previous version restorable after an edit and a new approval.
--
-- Every row is tenant-scoped by `owner_id` (the caller's verified identity):
-- no query of this feature may cross it. Glossaries belong to one owner too,
-- and only that owner's drafts may reference them.
--
-- The feature module reads these tables through raw SQL, so no `table!` is
-- declared outside `botschema` (#1497).

CREATE TABLE IF NOT EXISTS translation_jobs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id TEXT NOT NULL,
    bot_id TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    source_language VARCHAR(16) NOT NULL DEFAULT 'und',
    target_language VARCHAR(16) NOT NULL DEFAULT 'en',
    strategy VARCHAR(16) NOT NULL DEFAULT 'direct',
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    -- Glossaries this draft enforces, one id per line.
    glossary_ids TEXT NOT NULL DEFAULT '',
    -- Version currently loaded in the workspace.
    current_version INTEGER NOT NULL DEFAULT 0,
    -- Accumulated cost of every model call this draft caused, in micro-USD.
    cost_micro BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_translation_jobs_owner
    ON translation_jobs (owner_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS translation_segments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id UUID NOT NULL REFERENCES translation_jobs (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL DEFAULT '',
    -- pending | translated | edited
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    -- Terms this segment honoured, one per line.
    glossary_hits TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_translation_segments_job_position
    ON translation_segments (job_id, position);

CREATE TABLE IF NOT EXISTS translation_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id UUID NOT NULL REFERENCES translation_jobs (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT NOT NULL DEFAULT '',
    -- Version a restore came from; NULL for an ordinary approval.
    restored_from INTEGER,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_translation_versions_job_version
    ON translation_versions (job_id, version);

CREATE TABLE IF NOT EXISTS translation_version_segments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    version_id UUID NOT NULL REFERENCES translation_versions (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL DEFAULT '',
    status VARCHAR(16) NOT NULL DEFAULT 'translated',
    -- Terms this segment honoured when it was approved, so an approved version
    -- shows the same proof the draft does.
    glossary_hits TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_translation_version_segments_version
    ON translation_version_segments (version_id, position);

CREATE TABLE IF NOT EXISTS translation_glossaries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    term_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_translation_glossaries_owner
    ON translation_glossaries (owner_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS translation_terms (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    glossary_id UUID NOT NULL REFERENCES translation_glossaries (id) ON DELETE CASCADE,
    source_text TEXT NOT NULL,
    target_text TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    case_sensitive BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE INDEX IF NOT EXISTS idx_translation_terms_glossary
    ON translation_terms (glossary_id);

-- Daily spend per account: the budget report and the per-run cap both read it.
-- One row per account per day, so the ledger grows by a row a day, not by a
-- row per call.
CREATE TABLE IF NOT EXISTS translation_spend (
    owner_id TEXT NOT NULL,
    day DATE NOT NULL DEFAULT CURRENT_DATE,
    spent_micro BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (owner_id, day)
);