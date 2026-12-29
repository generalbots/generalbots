-- #4841 — server-persisted scheduled workbook PDF reports.
--
-- Schedules live per workbook with owner/creator, named timezone and DST
-- policy. Due occurrences are claimed through the durable scale_jobs unique
-- occurrence key; runs, delivery/audit records and per-period notifications
-- are idempotent on the same occurrence key so two workers, retries and a
-- restart never deliver the same report twice.

CREATE TABLE IF NOT EXISTS sheet_report_schedules (
    id               TEXT PRIMARY KEY,
    sheet_id         VARCHAR(255) NOT NULL,
    owner_id         VARCHAR(255) NOT NULL,
    created_by       VARCHAR(255) NOT NULL,
    created_by_name  VARCHAR(255) NOT NULL DEFAULT '',
    name             VARCHAR(120) NOT NULL,
    source_range     VARCHAR(64)  NOT NULL,
    format           VARCHAR(16)  NOT NULL DEFAULT 'PDF',
    frequency        VARCHAR(16)  NOT NULL,
    time_of_day      VARCHAR(5)   NOT NULL,
    day_of_week      INTEGER,
    day_of_month     INTEGER,
    timezone         VARCHAR(64)  NOT NULL DEFAULT 'UTC',
    recipients_json  TEXT         NOT NULL DEFAULT '[]',
    acl_json         TEXT         NOT NULL DEFAULT '{}',
    enabled          BOOLEAN      NOT NULL DEFAULT TRUE,
    skipped_policy   VARCHAR(16)  NOT NULL DEFAULT 'skip',
    repeated_policy  VARCHAR(16)  NOT NULL DEFAULT 'first',
    next_run_ms      BIGINT       NOT NULL,
    created_at       TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_sheet_report_schedules_name
    ON sheet_report_schedules (sheet_id, lower(name));

CREATE INDEX IF NOT EXISTS idx_sheet_report_schedules_due
    ON sheet_report_schedules (enabled, next_run_ms);

CREATE INDEX IF NOT EXISTS idx_sheet_report_schedules_sheet
    ON sheet_report_schedules (sheet_id, created_at);

CREATE TABLE IF NOT EXISTS sheet_report_runs (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    schedule_id      TEXT NOT NULL,
    sheet_id         VARCHAR(255) NOT NULL,
    owner_id         VARCHAR(255) NOT NULL,
    policy_id        TEXT NOT NULL,
    actor_id         VARCHAR(255) NOT NULL,
    occurrence_key   TEXT NOT NULL UNIQUE,
    idempotency_key  TEXT NOT NULL,
    due_ms           BIGINT NOT NULL,
    status           VARCHAR(32) NOT NULL DEFAULT 'claimed',
    pdf_sha256       TEXT NOT NULL DEFAULT '',
    pdf_bytes        INTEGER NOT NULL DEFAULT 0,
    pdf_storage_key  TEXT NOT NULL DEFAULT '',
    recipients_json  TEXT NOT NULL DEFAULT '[]',
    delivery_json    TEXT NOT NULL DEFAULT '{}',
    audit_json       TEXT NOT NULL DEFAULT '{}',
    result_ref       TEXT NOT NULL DEFAULT '',
    error            TEXT NOT NULL DEFAULT '',
    claimed_by       VARCHAR(255) NOT NULL DEFAULT '',
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at     TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_sheet_report_runs_sheet
    ON sheet_report_runs (sheet_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_sheet_report_runs_schedule
    ON sheet_report_runs (schedule_id, due_ms DESC);

CREATE TABLE IF NOT EXISTS sheet_report_delivery_records (
    id             BIGSERIAL PRIMARY KEY,
    run_id         UUID,
    schedule_id    TEXT NOT NULL,
    sheet_id       VARCHAR(255) NOT NULL,
    occurrence_key TEXT NOT NULL,
    channel        VARCHAR(16) NOT NULL,
    recipient      VARCHAR(320) NOT NULL,
    status         VARCHAR(32) NOT NULL,
    detail         TEXT NOT NULL DEFAULT '',
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (occurrence_key, channel, recipient)
);

CREATE INDEX IF NOT EXISTS idx_sheet_report_deliveries_sheet
    ON sheet_report_delivery_records (sheet_id, created_at DESC);

CREATE TABLE IF NOT EXISTS sheet_report_audit_entries (
    id             BIGSERIAL PRIMARY KEY,
    schedule_id    TEXT NOT NULL,
    sheet_id       VARCHAR(255) NOT NULL,
    occurrence_key TEXT NOT NULL,
    owner_id       VARCHAR(255) NOT NULL,
    actor_id       VARCHAR(255) NOT NULL,
    action         VARCHAR(64) NOT NULL,
    detail_json    TEXT NOT NULL DEFAULT '{}',
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (occurrence_key, action)
);

CREATE INDEX IF NOT EXISTS idx_sheet_report_audit_sheet
    ON sheet_report_audit_entries (sheet_id, created_at DESC);
