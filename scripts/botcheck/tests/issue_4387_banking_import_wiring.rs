//! Offline Rust botcheck source wiring for #4387.
//!
//! Verifies the durable migration/botschema pair, authoritative read model and
//! cash-flow protection, connection-scoped endpoints, authenticated events,
//! connection-detail UI and all ten Fluent locale catalogs.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn durable_source_wiring_keeps_one_read_model_and_protects_existing_rows() {
    let up = read("botserver/migrations/6.10.7-banking-feed-ingestion/up.sql");
    for table in [
        "banking_feed_accounts",
        "banking_feed_checkpoints",
        "banking_feed_import_runs",
        "banking_feed_quarantine",
        "banking_feed_transaction_history",
        "banking_feed_events",
        "banking_feed_job_locks",
        "banking_feed_migration_audit",
    ] {
        contains(&up, table, "feed migration table");
    }
    contains(&up, "uq_banking_transactions_source_key", "database uniqueness per source account + external id");
    contains(&up, "provenance = 'provider'", "provider provenance guard");
    contains(&up, "UPDATE bank_transactions", "cashflow provenance backfill");
    contains(&up, "rows_before", "pre-migration count check");
    contains(&up, "rows_after", "post-migration count check");
    let down = read("botserver/migrations/6.10.7-banking-feed-ingestion/down.sql");
    contains(&down, "DROP TABLE IF EXISTS banking_feed_accounts", "rollback drops feed tables");
    contains(
        &down,
        "ALTER TABLE bank_transactions DROP COLUMN IF EXISTS provenance",
        "rollback removes only added columns",
    );
    let schema = read("botschema/src/banking.rs");
    contains(&schema, "banking_feed_accounts", "botschema mirrors feed accounts");
    contains(&schema, "banking_feed_checkpoints", "botschema mirrors checkpoints");
    contains(&schema, "external_transaction_id", "botschema mirrors provider identity");

    let storage = read("botserver/crates/botbanking/src/storage.rs");
    contains(&storage, "ensure_feed_schema", "runtime schema mirrors migration");
    let cashflow = read("botserver/crates/botbanking/src/cashflow/resolve_bot_scope.rs");
    contains(&cashflow, "provenance = 'cashflow_sheet'", "cashflow period delete is provenance guarded");
    contains(&cashflow, "'cashflow_sheet'", "cashflow inserts record provenance");
    contains(
        &cashflow,
        "DELETE FROM bank_transactions WHERE bot_id = $1 AND branch_id = $2 AND bank = $3",
        "cashflow delete still matches its marker",
    );

    let persist = read("botserver/crates/botintegrations/src/banking_ingest_persist.rs");
    contains(&persist, "persist_staged_import", "durable transactional ingestion");
    contains(&persist, "upsert_transaction", "provider transaction persistence wired");
    contains(&persist, "banking_feed_checkpoints", "checkpoint committed with verified run");
    contains(&persist, "insert_quarantine", "quarantine rows persisted");
    let transactions = read("botserver/crates/botintegrations/src/banking_ingest_transactions.rs");
    contains(&transactions, "insert_history", "correction history persisted");
    contains(&transactions, "banking_feed_transaction_history", "history table populated");
    let corrections = read("botserver/crates/botintegrations/src/banking_ingest_corrections.rs");
    contains(&corrections, "billing_credit_discrepancies", "confirmed credit correction opens review exception");
    contains(&corrections, "ON CONFLICT (branch_id, allocation_id)", "correction review is idempotent");
    contains(&corrections, "UPDATE banking_transactions SET allocation_linked", "confirmed allocation link retained");
    let events = read("botserver/crates/botintegrations/src/banking_handlers_events.rs");
    contains(&events, "verify_signature", "provider webhook signature verified");
    contains(&events, "coalesced_count", "repeated provider events coalesced");
    contains(&events, "ignored_revoked", "revoked consent events not scheduled");
    let retry = read("botserver/crates/botintegrations/src/banking_fetch_retry.rs");
    contains(&retry, "retry_delay_after", "provider calls retry with bounded backoff");
    contains(&retry, "fetch_transaction_page", "provider pages are retried safely");
    let refresh = read("botserver/crates/botintegrations/src/banking_handlers_import.rs");
    contains(&refresh, "banking_feed_job_locks", "jobs serialize per connection account");
    contains(&refresh, "consent_revoked_before_commit", "consent rechecked before commit");
    let providers = read("botserver/crates/botintegrations/src/banking_providers.rs");
    contains(&providers, "BankFeedProvider", "shared provider interface registered");
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    for route in [
        "/banking/refresh",
        "/banking/runs",
        "/api/integrations/banking/events/:provider",
    ] {
        contains(&routes, route, "banking import route mounted");
    }
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    for route in [
        "/integration-connections/:connection_id/banking/refresh",
        "/integration-connections/:connection_id/banking/runs",
        "/api/integrations/banking/events/:provider",
    ] {
        contains(&inventory, route, "banking import route inventoried");
    }
    let feed_core = read("botserver/crates/botbanking/src/feed_core.rs");
    contains(
        &feed_core,
        "pub fn commit(self, ledger: &mut FeedLedger, consent_active: bool)",
        "existing staged commit contract preserved",
    );
    contains(&feed_core, "if !consent_active", "revoked grant blocked");
    contains(&feed_core, "ledger.committed_runs", "replay idempotence");
    contains(&feed_core, "quarantine.push", "quarantine path");
    contains(&feed_core, "correction_review_required = true", "correction review flag");
    contains(&feed_core, "last_success_run", "verified checkpoint only");
}

#[test]
fn connection_detail_ui_and_all_ten_locale_catalogs_expose_run_counts() {
    let state = read("botui/ui/suite/integrations/modules/01_state.js");
    contains(&state, "banking_import:", "connected row keeps banking import state");
    let ui = read("botui/ui/suite/integrations/modules/03e_banking_import.js");
    for needle in [
        "data-banking-import",
        "data-banking-import-status",
        "role=\"status\" aria-live=\"polite\"",
        "data-action=\"refresh-banking-import\"",
        "connectionActionUrl(connectionId, \"/refresh\")",
        "integrations-banking-import-last-attempt",
        "integrations-banking-import-last-success",
        "integrations-banking-import-counts",
        "integrations-banking-import-refresh",
    ] {
        contains(&ui, needle, "connection detail import UI");
    }
    let html = read("botui/ui/suite/integrations/integrations.html");
    contains(&html, "03e_banking_import.js", "import UI module loaded");
    contains(&html, "integrations-banking-import.css", "import UI stylesheet loaded");
    let css = read("botui/ui/suite/integrations/integrations-banking-import.css");
    contains(&css, "var(--id-focus)", "keyboard focus uses identity focus token");
    contains(&css, "@media (max-width: 640px)", "compact layout covered");

    let keys = [
        "integrations-banking-import-title =",
        "integrations-banking-import-last-attempt =",
        "integrations-banking-import-last-success =",
        "integrations-banking-import-never =",
        "integrations-banking-import-run-state =",
        "integrations-banking-import-state-verified =",
        "integrations-banking-import-state-partial =",
        "integrations-banking-import-state-failed =",
        "integrations-banking-import-state-revoked =",
        "integrations-banking-import-state-unknown =",
        "integrations-banking-import-counts-label =",
        "integrations-banking-import-counts =",
        "integrations-banking-import-quarantined =",
        "integrations-banking-import-refresh =",
        "integrations-banking-import-refreshing =",
        "integrations-banking-import-refresh-ok =",
        "integrations-banking-import-refresh-partial =",
        "integrations-banking-import-refresh-failed =",
        "integrations-banking-import-no-run =",
        "integrations-banking-import-revoked-note =",
        "integrations-banking-import-error-connector-unavailable =",
        "integrations-banking-import-error-consent-inactive =",
        "integrations-banking-import-error-generic =",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in keys {
            contains(&catalog, key, "banking import locale key");
        }
        contains(&catalog, "{ $added }", "run count placeholder retained");
        contains(&catalog, "{ $reason }", "failure reason placeholder retained");
    }
    let schema = read("botserver/crates/botintegrations/src/banking_ingest_schema.rs");
    contains(&schema, "banking_feed_import_runs", "runtime schema fallback mirrors migration");
}
