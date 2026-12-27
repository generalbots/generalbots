use axum::http::StatusCode;
use diesel::RunQueryDsl;

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = crate::db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_transactions (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            kind VARCHAR(30) NOT NULL DEFAULT 'credit',
            amount NUMERIC(18,4) NOT NULL DEFAULT 0,
            currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
            description TEXT NOT NULL DEFAULT '',
            status VARCHAR(30) NOT NULL DEFAULT 'posted',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            side VARCHAR(16) NOT NULL DEFAULT 'bank',
            external_reference TEXT,
            counterparty TEXT,
            booked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS side VARCHAR(16) NOT NULL DEFAULT 'bank'",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS external_reference TEXT",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS counterparty TEXT",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS booked_at TIMESTAMPTZ",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "UPDATE banking_transactions SET booked_at = created_at WHERE booked_at IS NULL",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ALTER COLUMN booked_at SET DEFAULT NOW()",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_transactions ALTER COLUMN booked_at SET NOT NULL",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_platforms (
            id UUID PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT '',
            status VARCHAR(30) NOT NULL DEFAULT 'active',
            last_sync TIMESTAMPTZ,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            last_sync_attempt_at TIMESTAMPTZ,
            last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced',
            last_sync_error TEXT,
            last_verified_sync_at TIMESTAMPTZ,
            last_imported_rows BIGINT NOT NULL DEFAULT 0
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_attempt_at TIMESTAMPTZ",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced'",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_error TEXT",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_verified_sync_at TIMESTAMPTZ",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_reconcile_results (
            id UUID PRIMARY KEY,
            period TEXT NOT NULL,
            matched BIGINT NOT NULL DEFAULT 0,
            unmatched BIGINT NOT NULL DEFAULT 0,
            total_amount NUMERIC(18,2) NOT NULL DEFAULT 0,
            status VARCHAR(30) NOT NULL DEFAULT 'completed',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            verified BOOLEAN NOT NULL DEFAULT FALSE,
            synthetic BOOLEAN NOT NULL DEFAULT TRUE,
            run_kind VARCHAR(30) NOT NULL DEFAULT 'synthetic',
            account_id UUID,
            currency VARCHAR(8),
            window_start TIMESTAMPTZ,
            window_end TIMESTAMPTZ,
            confirmed_amount NUMERIC(18,4) NOT NULL DEFAULT 0,
            suggested_amount NUMERIC(18,4) NOT NULL DEFAULT 0,
            unmatched_amount NUMERIC(18,4) NOT NULL DEFAULT 0,
            error_reason TEXT
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    for statement in [
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS verified BOOLEAN NOT NULL DEFAULT FALSE",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS synthetic BOOLEAN NOT NULL DEFAULT TRUE",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS run_kind VARCHAR(30) NOT NULL DEFAULT 'synthetic'",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS account_id UUID",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS currency VARCHAR(8)",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS window_start TIMESTAMPTZ",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS window_end TIMESTAMPTZ",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS confirmed_amount NUMERIC(18,4) NOT NULL DEFAULT 0",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS suggested_amount NUMERIC(18,4) NOT NULL DEFAULT 0",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS unmatched_amount NUMERIC(18,4) NOT NULL DEFAULT 0",
        "ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS error_reason TEXT",
    ] {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(crate::db::map_diesel_err)?;
    }
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_reconcile_matches (
            id UUID PRIMARY KEY,
            bank_id UUID NOT NULL,
            platform_id UUID NOT NULL,
            matched_by UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            currency VARCHAR(8),
            amount NUMERIC(18,4),
            status VARCHAR(20) NOT NULL DEFAULT 'confirmed',
            reason TEXT,
            UNIQUE (branch_id, bank_id, platform_id)
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    for statement in [
        "ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS currency VARCHAR(8)",
        "ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS amount NUMERIC(18,4)",
        "ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS status VARCHAR(20) NOT NULL DEFAULT 'confirmed'",
        "ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS reason TEXT",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_reconcile_matches_bank ON banking_reconcile_matches (branch_id, bank_id)",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_reconcile_matches_platform ON banking_reconcile_matches (branch_id, platform_id)",
    ] {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(crate::db::map_diesel_err)?;
    }
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_reports (
            id UUID PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT '',
            period TEXT NOT NULL DEFAULT '',
            url TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_accounts (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            bank TEXT NOT NULL,
            agency TEXT NOT NULL DEFAULT '',
            account_number TEXT NOT NULL DEFAULT '',
            account_type TEXT NOT NULL DEFAULT 'checking',
            balance NUMERIC(18,4) NOT NULL DEFAULT 0,
            currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
            last_sync TIMESTAMPTZ,
            status VARCHAR(30) NOT NULL DEFAULT 'active',
            provider_id TEXT,
            timezone TEXT NOT NULL DEFAULT 'UTC',
            last_sync_attempt_at TIMESTAMPTZ,
            last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced',
            last_sync_error TEXT,
            last_verified_sync_at TIMESTAMPTZ,
            last_imported_rows BIGINT NOT NULL DEFAULT 0
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    for statement in [
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS provider_id TEXT",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS timezone TEXT NOT NULL DEFAULT 'UTC'",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_attempt_at TIMESTAMPTZ",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced'",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_error TEXT",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_verified_sync_at TIMESTAMPTZ",
        "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0",
    ] {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(crate::db::map_diesel_err)?;
    }
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_pix_transfers (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            direction VARCHAR(8) NOT NULL DEFAULT 'out',
            key_type TEXT NOT NULL DEFAULT 'cpf',
            key_value TEXT NOT NULL DEFAULT '',
            counterparty TEXT NOT NULL DEFAULT '',
            amount NUMERIC(18,4) NOT NULL DEFAULT 0,
            description TEXT NOT NULL DEFAULT '',
            status VARCHAR(30) NOT NULL DEFAULT 'completed',
            end_to_end_id TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_statements (
            id UUID PRIMARY KEY,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            account_label TEXT NOT NULL DEFAULT '',
            period TEXT NOT NULL DEFAULT '',
            opening NUMERIC(18,4) NOT NULL DEFAULT 0,
            closing NUMERIC(18,4) NOT NULL DEFAULT 0,
            generated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            format VARCHAR(12) NOT NULL DEFAULT 'txt'
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS banking_settings (
            branch_id UUID PRIMARY KEY,
            tolerance_cents INTEGER NOT NULL DEFAULT 1,
            date_window_days INTEGER NOT NULL DEFAULT 3,
            auto_approve_under NUMERIC(18,4) NOT NULL DEFAULT 500,
            notify_on_unmatched BOOLEAN NOT NULL DEFAULT true,
            webhook TEXT NOT NULL DEFAULT '',
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(crate::db::map_diesel_err)?;
    crate::feed_schema::ensure_feed_schema(&mut conn)?;
    crate::sample::ensure_sample_fixture(&mut conn).map_err(crate::db::map_diesel_err)?;
    Ok(())
}
