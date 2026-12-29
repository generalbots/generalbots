-- #4853 — consented, aggregate-only Slides share-link measurement.
--
-- Deduped events are keyed by deck + opaque session + opaque event ID. No IP
-- address, share token, email address or deck body is stored here. Workspace
-- policy and explicit deck enablement must both be enabled before recording.

CREATE TABLE IF NOT EXISTS slides_analytics_events (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    resource_id   VARCHAR(255) NOT NULL,
    owner_id      VARCHAR(255) NOT NULL DEFAULT '',
    session_id    VARCHAR(128) NOT NULL,
    event_id      VARCHAR(128) NOT NULL,
    event_type    VARCHAR(32)  NOT NULL,
    slide_id      VARCHAR(255),
    slide_index   INTEGER,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT slides_analytics_events_unique_event
        UNIQUE (resource_id, session_id, event_id)
);

CREATE INDEX IF NOT EXISTS idx_slides_analytics_events_resource
    ON slides_analytics_events (resource_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_slides_analytics_events_session
    ON slides_analytics_events (resource_id, session_id, created_at DESC);

CREATE TABLE IF NOT EXISTS slides_measurement_settings (
    resource_id    VARCHAR(255) PRIMARY KEY,
    owner_id       VARCHAR(255) NOT NULL DEFAULT '',
    enabled        BOOLEAN NOT NULL DEFAULT FALSE,
    retention_days INTEGER NOT NULL DEFAULT 90,
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS slides_workspace_analytics (
    owner_id       VARCHAR(255) PRIMARY KEY,
    enabled        BOOLEAN NOT NULL DEFAULT FALSE,
    retention_days INTEGER NOT NULL DEFAULT 90,
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
