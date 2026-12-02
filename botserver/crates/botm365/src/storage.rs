use axum::http::StatusCode;
use diesel::RunQueryDsl;

/// The DDL below runs once per process. The Graph settings page opens five
/// endpoints at once and each called this; two concurrent
/// `CREATE TABLE IF NOT EXISTS` statements for the same name race on the
/// table's implicit row type and the loser fails with `type "m365_teams"
/// already exists`, which surfaced as a 500 on `/api/o365/teams`.
static SCHEMA_READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();
static SCHEMA_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    if SCHEMA_READY.get().is_some() {
        return Ok(());
    }
    // One creator at a time; a failed attempt is retried by the next request
    // rather than being cached for the life of the process.
    let _guard = SCHEMA_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if SCHEMA_READY.get().is_some() {
        return Ok(());
    }
    create_schema()?;
    let _ = SCHEMA_READY.set(());
    Ok(())
}

fn create_schema() -> Result<(), (StatusCode, String)> {
    let pool = crate::db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS m365_sharepoint_items (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            bot_id UUID NOT NULL,
            organization_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            site_id TEXT NOT NULL,
            list_id TEXT,
            item_id TEXT,
            title TEXT,
            fields JSONB NOT NULL DEFAULT '{}'::jsonb,
            author TEXT,
            modified_at TIMESTAMPTZ,
            synced_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS m365_calendar_events (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            bot_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            subject TEXT NOT NULL,
            start_time TIMESTAMPTZ NOT NULL,
            end_time TIMESTAMPTZ NOT NULL,
            location TEXT,
            attendees JSONB NOT NULL DEFAULT '[]'::jsonb,
            status VARCHAR(30) NOT NULL DEFAULT 'confirmed'
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS m365_onedrive_files (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            bot_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            name TEXT NOT NULL,
            path TEXT NOT NULL,
            size_bytes BIGINT NOT NULL DEFAULT 0,
            last_modified TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            author TEXT NOT NULL DEFAULT ''
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS oauth_microsoft_settings (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            tenant_id TEXT NOT NULL DEFAULT '',
            client_id TEXT NOT NULL DEFAULT '',
            client_secret_encrypted TEXT,
            redirect_uri TEXT,
            user_principal_name TEXT,
            connected_at TIMESTAMPTZ,
            last_sync TIMESTAMPTZ,
            sync_calendar_min INTEGER NOT NULL DEFAULT 15,
            sync_onedrive_min INTEGER NOT NULL DEFAULT 30,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "ALTER TABLE oauth_microsoft_settings ADD COLUMN IF NOT EXISTS sync_calendar_min INTEGER NOT NULL DEFAULT 15",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "ALTER TABLE oauth_microsoft_settings ADD COLUMN IF NOT EXISTS sync_onedrive_min INTEGER NOT NULL DEFAULT 30",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS m365_teams (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            display_name TEXT NOT NULL DEFAULT '',
            description TEXT NOT NULL DEFAULT '',
            channel_count BIGINT NOT NULL DEFAULT 0,
            member_count BIGINT NOT NULL DEFAULT 0,
            synced_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;

    Ok(())
}
