use axum::http::StatusCode;
use diesel::{PgConnection, RunQueryDsl};
use crate::db;

/// Ensures every minutes table and the columns added by later releases exist.
/// Kept idempotent so API handlers can run against an older or freshly
/// provisioned database without waiting for a fragment request.
pub fn ensure_schema(conn: &mut PgConnection) -> Result<(), (StatusCode, String)> {
    for sql in [
        "CREATE TABLE IF NOT EXISTS minutes_meetings (
            id UUID PRIMARY KEY, title TEXT NOT NULL, meeting_date TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            duration_minutes BIGINT NOT NULL DEFAULT 0, participants JSONB NOT NULL DEFAULT '[]'::jsonb,
            status VARCHAR(30) NOT NULL DEFAULT 'scheduled', transcript_id UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS minutes_transcripts (
            id UUID PRIMARY KEY, meeting_id UUID NOT NULL, content TEXT NOT NULL DEFAULT '',
            language VARCHAR(10) NOT NULL DEFAULT 'pt-BR', word_count BIGINT NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS minutes_documents (
            id UUID PRIMARY KEY, meeting_id UUID NOT NULL, title TEXT NOT NULL,
            kind VARCHAR(50) NOT NULL DEFAULT 'minutes', content TEXT NOT NULL DEFAULT '',
            version BIGINT NOT NULL DEFAULT 1, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS minutes_actions (
            id UUID PRIMARY KEY, meeting_id UUID, title TEXT NOT NULL, owner TEXT,
            due TIMESTAMPTZ, priority VARCHAR(20) NOT NULL DEFAULT 'medium',
            notes TEXT NOT NULL DEFAULT '', status VARCHAR(30) NOT NULL DEFAULT 'open',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS minutes_signatures (
            id UUID PRIMARY KEY, document_id UUID NOT NULL, signer TEXT NOT NULL,
            signed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS minutes_attendance (
            id UUID PRIMARY KEY, meeting_id UUID NOT NULL, attendee TEXT NOT NULL,
            status VARCHAR(20) NOT NULL DEFAULT 'confirmed',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
    ] {
        diesel::sql_query(sql).execute(conn).map_err(db::map_diesel_err)?;
    }
    // #3042 — the Ata dialog labels the meeting optional, but the original
    // table made `meeting_id` NOT NULL, so a standalone minutes document
    // answered 500. Relax it and add the review status the list already reads.
    // The action/attendance/signature tables were created by an older fragment
    // helper without the tenant and meeting columns; backfill them here.
    for sql in [
        "ALTER TABLE minutes_documents ALTER COLUMN meeting_id DROP NOT NULL",
        "ALTER TABLE minutes_documents ADD COLUMN IF NOT EXISTS status TEXT NOT NULL DEFAULT 'draft'",
        "ALTER TABLE minutes_actions ADD COLUMN IF NOT EXISTS meeting_id UUID",
        "ALTER TABLE minutes_actions ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE minutes_signatures ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE minutes_attendance ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    ] {
        if let Err(e) = diesel::sql_query(sql).execute(conn) {
            log::warn!("minutes schema sync: {e}");
        }
    }
    Ok(())
}

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    ensure_schema(&mut conn)
}
