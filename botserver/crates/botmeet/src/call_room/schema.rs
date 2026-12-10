//! Runtime schema for room calls (#3151).
//!
//! The call tables live beside the messaging tables that #3149/#3150 added.
//! They are created by the feature itself (like `webinar_api`) so the crate
//! stays self-contained: no `table!` macro, no Diesel schema ownership change.
//! `batch_execute` runs the script once per process; a duplicate active call
//! left by an older build only blocks the unique index, never the feature.

use diesel::connection::SimpleConnection;
use std::sync::OnceLock;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

const CALL_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS meet_call_spaces (
    call_id UUID PRIMARY KEY,
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    channel_id UUID,
    host_id UUID NOT NULL,
    join_policy TEXT NOT NULL DEFAULT 'open',
    max_participants INTEGER NOT NULL DEFAULT 50,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS meet_call_participants (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    call_id UUID NOT NULL REFERENCES meet_conversation_calls(id) ON DELETE CASCADE,
    conversation_id UUID NOT NULL,
    user_id UUID NOT NULL,
    role TEXT NOT NULL DEFAULT 'member',
    status TEXT NOT NULL DEFAULT 'joined',
    joined_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    left_at TIMESTAMPTZ,
    UNIQUE (call_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_call_participants_call
    ON meet_call_participants (call_id, status);

CREATE TABLE IF NOT EXISTS meet_call_waiting (
    id UUID PRIMARY KEY,
    call_id UUID NOT NULL REFERENCES meet_conversation_calls(id) ON DELETE CASCADE,
    conversation_id UUID NOT NULL,
    user_id UUID NOT NULL,
    display_name TEXT,
    role TEXT NOT NULL DEFAULT 'guest',
    status TEXT NOT NULL DEFAULT 'waiting',
    requested_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    decided_at TIMESTAMPTZ,
    decided_by UUID,
    UNIQUE (call_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_call_waiting_pending
    ON meet_call_waiting (call_id, status, requested_at);

CREATE TABLE IF NOT EXISTS meet_call_recordings (
    id UUID PRIMARY KEY,
    call_id UUID NOT NULL REFERENCES meet_conversation_calls(id) ON DELETE CASCADE,
    conversation_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'recording',
    consent_by UUID NOT NULL,
    consent_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_by UUID NOT NULL,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    stopped_at TIMESTAMPTZ,
    artifact_key TEXT,
    transcript_key TEXT,
    transcript_language TEXT,
    transcript_status TEXT NOT NULL DEFAULT 'none'
);

CREATE INDEX IF NOT EXISTS idx_meet_call_recordings_call
    ON meet_call_recordings (call_id, started_at DESC);

-- Databases created before #3148 need the channel pointer added in place.
ALTER TABLE meet_call_spaces ADD COLUMN IF NOT EXISTS channel_id UUID;
"#;

const ONE_ACTIVE_CALL: &str = r#"
CREATE UNIQUE INDEX IF NOT EXISTS idx_meet_conv_calls_one_active
    ON meet_conversation_calls (conversation_id)
    WHERE status = 'active';
"#;

static READY: OnceLock<Result<(), String>> = OnceLock::new();

/// Creates the call tables once and caches the outcome for the process.
pub async fn ensure(pool: &DbPool) -> Result<(), ConversationError> {
    if let Some(cached) = READY.get() {
        return cached.clone().map_err(|error| {
            log::error!("meet calls: schema unavailable: {error}");
            ConversationError::Internal
        });
    }
    let pool = pool.clone();
    let outcome = match tokio::task::spawn_blocking(move || apply(&pool)).await {
        Ok(result) => result,
        Err(error) => Err(format!("schema task failed: {error}")),
    };
    let _ = READY.set(outcome.clone());
    outcome.map_err(|error| {
        log::error!("meet calls: schema creation failed: {error}");
        ConversationError::Internal
    })
}

fn apply(pool: &DbPool) -> Result<(), String> {
    let mut conn = pool
        .get()
        .map_err(|error| format!("no connection: {error}"))?;
    conn.batch_execute(CALL_TABLES)
        .map_err(|error| format!("call tables: {error}"))?;
    // A database that predates the one-call-per-room rule may already hold two
    // active rows. Creating the partial unique index would fail; the start path
    // still refuses a second call, so the feature keeps working and the warning
    // names the cleanup that makes the guarantee structural.
    if let Err(error) = conn.batch_execute(ONE_ACTIVE_CALL) {
        log::warn!(
            "meet calls: unique active-call index not created (duplicate active calls?): {error}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{CALL_TABLES, ONE_ACTIVE_CALL};

    #[test]
    fn schema_declares_every_call_table_once() {
        for table in [
            "meet_call_spaces",
            "meet_call_participants",
            "meet_call_waiting",
            "meet_call_recordings",
        ] {
            let declaration = format!("CREATE TABLE IF NOT EXISTS {table} (");
            assert_eq!(
                CALL_TABLES.matches(&declaration).count(),
                1,
                "{table} must be declared exactly once"
            );
        }
        assert_eq!(CALL_TABLES.matches("CREATE TABLE IF NOT EXISTS").count(), 4);
    }

    #[test]
    fn one_active_call_is_a_partial_unique_index() {
        assert!(ONE_ACTIVE_CALL.contains("UNIQUE INDEX IF NOT EXISTS"));
        assert!(ONE_ACTIVE_CALL.contains("WHERE status = 'active'"));
    }
}
