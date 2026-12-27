use crate::db;
use axum::http::StatusCode;
use diesel::RunQueryDsl;

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
            &error,
            "botvision::schema::pool",
            StatusCode::INTERNAL_SERVER_ERROR,
        )
    })?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS vision_analysis (
            id UUID PRIMARY KEY,
            image_url TEXT NOT NULL,
            kind VARCHAR(50) NOT NULL DEFAULT 'general',
            status VARCHAR(30) NOT NULL DEFAULT 'pending',
            labels JSONB NOT NULL DEFAULT '[]'::jsonb,
            confidence NUMERIC(5,4) NOT NULL DEFAULT 0,
            parameters JSONB,
            evidence JSONB,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
        )",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // Existing installs predate the evidence column (#3521); the table is
    // created here rather than by a migration, so widen it in place.
    diesel::sql_query("ALTER TABLE vision_analysis ADD COLUMN IF NOT EXISTS evidence JSONB")
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    if let Err(error) = crate::sample::ensure_sample_fixture(&mut conn) {
        log::warn!("vision sample fixture skipped: {error}");
    }
    Ok(())
}
