-- #3219 — the explicit link store behind the cross-app "Related" panel.
--
-- Natural relations (contact → deals, ticket → requester, task → assignee,
-- goal → key results) are resolved from the existing tables. Pairs the schema
-- does not relate — a contact and a document, two arbitrary records — are
-- recorded here by `POST /api/links` and read back by the same resolver.
--
-- Tenant scope is `org_id`; titles are stored so the panel renders a chip
-- without joining a table the caller may not be allowed to read.
CREATE TABLE IF NOT EXISTS entity_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    source_kind VARCHAR(50) NOT NULL,
    source_id VARCHAR(200) NOT NULL,
    source_title VARCHAR(500) NOT NULL DEFAULT '',
    target_kind VARCHAR(50) NOT NULL,
    target_id VARCHAR(200) NOT NULL,
    target_title VARCHAR(500) NOT NULL DEFAULT '',
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (org_id, source_kind, source_id, target_kind, target_id)
);

CREATE INDEX IF NOT EXISTS idx_entity_links_source
    ON entity_links (org_id, source_kind, source_id);
CREATE INDEX IF NOT EXISTS idx_entity_links_target
    ON entity_links (org_id, target_kind, target_id);
