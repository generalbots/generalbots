use axum::http::StatusCode;
use diesel::RunQueryDsl;

use crate::db;

/// Reconciles the crate's expected columns with the migration-owned tables.
///
/// The migrations (6.3.3-01-handoff, 6.5.11-chatbot-handoff) create richer
/// enterprise tables (bot_id, user_id, topic, ...). This crate's console
/// queries extra display columns (user_name, channel, waiting_since), so they
/// are added idempotently instead of attempting to CREATE the table (which
/// no-ops once the migration table exists).
///
/// #3438 — the earlier version added `branch_id` to `handoff_queue` but not to
/// `conversation_ratings`, while every CSAT query filtered on it; the tab
/// therefore failed with a SQL error. The display columns are now reconciled
/// for every table the handlers read.
pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    // The reconciliation is DDL; running it on every console poll would take a
    // table lock on each request. Once it has succeeded in this process the
    // result cannot change (migrations run before the server accepts traffic).
    if SCHEMA_READY.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    for statement in SCHEMA_STATEMENTS {
        diesel::sql_query(*statement)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
    }

    // Backfill the tenant of queue rows written before the BASIC keyword
    // recorded it. The chat session carries the branch, never the client.
    diesel::sql_query(
        "UPDATE handoff_queue q SET branch_id = s.branch_id FROM user_sessions s \
         WHERE q.session_id = s.id AND q.branch_id = '00000000-0000-0000-0000-000000000000'",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;

    // A migrated `handoff_agents` table may predate the seat → account link.
    diesel::sql_query(
        "ALTER TABLE handoff_agents ADD COLUMN IF NOT EXISTS user_id UUID",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;

    // #4745 — deterministic sample-branch fixture (no-op for real tenants).
    if let Err(error) = crate::sample::ensure_sample_fixture(&mut conn) {
        log::warn!("bothandoff: sample fixture skipped: {error}");
    }

    SCHEMA_READY.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// One statement per entry: PostgreSQL refuses multiple commands inside a
/// prepared statement, and diesel prepares every `sql_query` it sends.
const SCHEMA_STATEMENTS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS handoff_queue (
        id UUID PRIMARY KEY,
        bot_id UUID,
        session_id UUID,
        user_id UUID,
        topic TEXT NOT NULL DEFAULT '',
        reason TEXT,
        priority TEXT NOT NULL DEFAULT 'normal',
        status TEXT NOT NULL DEFAULT 'queued',
        agent_id UUID,
        metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS user_name TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS channel VARCHAR(50) NOT NULL DEFAULT 'chat'",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS waiting_since TIMESTAMPTZ NOT NULL DEFAULT NOW()",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS first_response_seconds BIGINT",
    "ALTER TABLE handoff_queue ADD COLUMN IF NOT EXISTS resolved_at TIMESTAMPTZ",
    "CREATE TABLE IF NOT EXISTS conversation_analytics (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        period TEXT NOT NULL DEFAULT '',
        total_transfers BIGINT NOT NULL DEFAULT 0,
        avg_wait_seconds BIGINT NOT NULL DEFAULT 0,
        avg_handle_seconds BIGINT NOT NULL DEFAULT 0,
        satisfaction_avg NUMERIC(4,2) NOT NULL DEFAULT 0,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS handoff_channels (
        id UUID PRIMARY KEY,
        name TEXT NOT NULL,
        kind VARCHAR(50) NOT NULL DEFAULT 'chat',
        status VARCHAR(30) NOT NULL DEFAULT 'active',
        active_agents BIGINT NOT NULL DEFAULT 0,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS conversation_ratings (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        session_id UUID NOT NULL,
        rating INTEGER NOT NULL,
        comment TEXT,
        submitted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    // A migration-owned ratings table carries bot_id/organization_id as NOT
    // NULL without a default; without these defaults an agent rating could
    // never be inserted.
    "DO $$ BEGIN
        IF EXISTS (SELECT 1 FROM information_schema.columns
                   WHERE table_name = 'conversation_ratings' AND column_name = 'bot_id') THEN
            EXECUTE 'ALTER TABLE conversation_ratings ALTER COLUMN bot_id SET DEFAULT ''00000000-0000-0000-0000-000000000000''';
        END IF;
        IF EXISTS (SELECT 1 FROM information_schema.columns
                   WHERE table_name = 'conversation_ratings' AND column_name = 'organization_id') THEN
            EXECUTE 'ALTER TABLE conversation_ratings ALTER COLUMN organization_id SET DEFAULT ''00000000-0000-0000-0000-000000000000''';
        END IF;
    END $$;",
    "ALTER TABLE conversation_ratings ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "CREATE TABLE IF NOT EXISTS handoff_agents (
        id UUID PRIMARY KEY,
        name TEXT NOT NULL,
        email TEXT NOT NULL DEFAULT '',
        status VARCHAR(30) NOT NULL DEFAULT 'available',
        active_chats BIGINT NOT NULL DEFAULT 0,
        handled_today BIGINT NOT NULL DEFAULT 0,
        avg_handling_seconds BIGINT NOT NULL DEFAULT 0,
        csat NUMERIC(3,2) NOT NULL DEFAULT 0,
        skills TEXT NOT NULL DEFAULT '',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS handoff_transcripts (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        session_id UUID NOT NULL,
        handoff_id UUID,
        customer TEXT NOT NULL DEFAULT '',
        agent TEXT NOT NULL DEFAULT '',
        channel VARCHAR(50) NOT NULL DEFAULT 'chat',
        duration_seconds BIGINT NOT NULL DEFAULT 0,
        first_response_seconds BIGINT,
        messages BIGINT NOT NULL DEFAULT 0,
        outcome TEXT NOT NULL DEFAULT '',
        notes TEXT NOT NULL DEFAULT '',
        messages_json JSONB NOT NULL DEFAULT '[]'::jsonb,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "ALTER TABLE handoff_transcripts ADD COLUMN IF NOT EXISTS handoff_id UUID",
    "ALTER TABLE handoff_transcripts ADD COLUMN IF NOT EXISTS first_response_seconds BIGINT",
    "ALTER TABLE handoff_transcripts ADD COLUMN IF NOT EXISTS notes TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE handoff_transcripts ADD COLUMN IF NOT EXISTS messages_json JSONB NOT NULL DEFAULT '[]'::jsonb",
    "CREATE TABLE IF NOT EXISTS handoff_events (
        id UUID PRIMARY KEY,
        handoff_id UUID NOT NULL,
        kind TEXT NOT NULL,
        payload JSONB NOT NULL DEFAULT '{}'::jsonb,
        actor_id UUID,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
];

static SCHEMA_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
