//! Idempotent schema preparation for the fraud app.
//!
//! The core tables are created by migrations, but `fraud_transactions` is
//! lazily owned by this crate and review columns were added after the first
//! migration. Running the same idempotent DDL before every branch read/write
//! keeps a fresh database and an upgraded database on one shape.

use diesel::prelude::*;
use uuid::Uuid;

/// Deterministic sample branch owned by `botsampledata::sample`.
/// Keep in sync with `SAMPLE_BRANCH_ID`; only this branch receives the demo
/// fixture so a real tenant is never populated by opening the app.
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);

const STATEMENTS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS fraud_rules (
        id UUID PRIMARY KEY,
        bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        name VARCHAR(200) NOT NULL,
        description TEXT,
        rule_type VARCHAR(50) NOT NULL,
        condition_json JSONB NOT NULL,
        action VARCHAR(20) NOT NULL DEFAULT 'flag',
        severity VARCHAR(20) NOT NULL DEFAULT 'medium',
        is_active BOOLEAN NOT NULL DEFAULT true,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE fraud_rules ADD COLUMN IF NOT EXISTS bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_rules ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "CREATE INDEX IF NOT EXISTS idx_fraud_rules_branch_id ON fraud_rules(branch_id)",
    "CREATE TABLE IF NOT EXISTS fraud_events (
        id UUID PRIMARY KEY,
        bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        event_type VARCHAR(50) NOT NULL,
        entity_type VARCHAR(50) NOT NULL,
        entity_id UUID NOT NULL,
        risk_score INT NOT NULL,
        risk_level VARCHAR(20) NOT NULL,
        triggered_rules JSONB DEFAULT '[]'::jsonb,
        ml_score DECIMAL(5,4),
        action_taken VARCHAR(20) NOT NULL,
        details JSONB DEFAULT '{}'::jsonb,
        reviewed_by UUID,
        reviewed_at TIMESTAMPTZ,
        review_decision TEXT,
        review_reason TEXT,
        review_revision INT NOT NULL DEFAULT 0,
        false_positive BOOLEAN NOT NULL DEFAULT FALSE,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS reviewed_by UUID",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS reviewed_at TIMESTAMPTZ",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS review_decision TEXT",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS review_reason TEXT",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS review_revision INT NOT NULL DEFAULT 0",
    "ALTER TABLE fraud_events ADD COLUMN IF NOT EXISTS false_positive BOOLEAN NOT NULL DEFAULT FALSE",
    "CREATE INDEX IF NOT EXISTS idx_fraud_events_branch_id ON fraud_events(branch_id)",
    "CREATE TABLE IF NOT EXISTS fraud_blocklist (
        id UUID PRIMARY KEY,
        bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        block_type VARCHAR(50) NOT NULL,
        block_value VARCHAR(255) NOT NULL,
        reason TEXT,
        expires_at TIMESTAMPTZ,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE fraud_blocklist ADD COLUMN IF NOT EXISTS bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_blocklist ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "CREATE INDEX IF NOT EXISTS idx_fraud_blocklist_branch_id ON fraud_blocklist(branch_id)",
    "CREATE TABLE IF NOT EXISTS fraud_velocity (
        id UUID PRIMARY KEY,
        bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        identifier VARCHAR(255) NOT NULL,
        identifier_type VARCHAR(50) NOT NULL,
        event_type VARCHAR(50) NOT NULL,
        count INT NOT NULL DEFAULT 1,
        window_start TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE fraud_velocity ADD COLUMN IF NOT EXISTS bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_velocity ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "CREATE INDEX IF NOT EXISTS idx_fraud_velocity_branch_id ON fraud_velocity(branch_id)",
    "CREATE TABLE IF NOT EXISTS fraud_transactions (
        id UUID PRIMARY KEY,
        bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        user_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        amount NUMERIC(18,4) NOT NULL DEFAULT 0,
        currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
        status VARCHAR(30) NOT NULL DEFAULT 'pending',
        risk_score INTEGER,
        risk_level VARCHAR(20),
        action_taken VARCHAR(20),
        triggered_rules JSONB NOT NULL DEFAULT '[]'::jsonb,
        false_positive BOOLEAN NOT NULL DEFAULT FALSE,
        reviewed_at TIMESTAMPTZ,
        reviewed_by UUID,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS risk_level VARCHAR(20)",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS action_taken VARCHAR(20)",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS triggered_rules JSONB NOT NULL DEFAULT '[]'::jsonb",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS false_positive BOOLEAN NOT NULL DEFAULT FALSE",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS reviewed_at TIMESTAMPTZ",
    "ALTER TABLE fraud_transactions ADD COLUMN IF NOT EXISTS reviewed_by UUID",
    "CREATE INDEX IF NOT EXISTS idx_fraud_transactions_branch_id ON fraud_transactions(branch_id)",
    "ALTER TABLE fraud_events ALTER COLUMN bot_id SET DEFAULT '00000000-0000-0000-0000-000000000000'::uuid",
    "ALTER TABLE fraud_rules ALTER COLUMN bot_id SET DEFAULT '00000000-0000-0000-0000-000000000000'::uuid",
    "ALTER TABLE fraud_blocklist ALTER COLUMN bot_id SET DEFAULT '00000000-0000-0000-0000-000000000000'::uuid",
    "ALTER TABLE fraud_velocity ALTER COLUMN bot_id SET DEFAULT '00000000-0000-0000-0000-000000000000'::uuid",
];

/// Creates/upgrades every table the fraud handlers touch.
pub fn ensure_schema(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    for statement in STATEMENTS {
        diesel::sql_query(*statement).execute(conn)?;
    }
    Ok(())
}

/// Ensures the schema and populates the deterministic demo fixture for the
/// dedicated sample branch only (idempotent; real tenants are never seeded).
pub fn prepare_branch(conn: &mut PgConnection, branch: Uuid) -> Result<(), diesel::result::Error> {
    ensure_schema(conn)?;
    if branch == SAMPLE_BRANCH_ID {
        crate::fixtures::seed_sample_fixture(conn, branch)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_statements_cover_every_review_and_transaction_column() {
        let sql = STATEMENTS.join("\n");
        for needle in [
            "fraud_rules",
            "fraud_events",
            "fraud_blocklist",
            "fraud_velocity",
            "fraud_transactions",
            "review_decision",
            "review_reason",
            "review_revision",
            "false_positive",
            "reviewed_at",
            "triggered_rules",
            "ADD COLUMN IF NOT EXISTS",
        ] {
            assert!(sql.contains(needle), "schema SQL is missing {needle}");
        }
        assert_eq!(SAMPLE_BRANCH_ID, Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003));
        assert!(!SAMPLE_BRANCH_ID.is_nil());
        assert!(STATEMENTS.iter().all(|sql| !sql.is_empty()));
    }
}
