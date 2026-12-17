//! Offline Rust botcheck regression for #4381.
//!
//! Verifies that Banking sync routes and shortcuts only report a verified
//! success after provider data was durably imported, keep attempt metadata
//! separate from the last verified row, preserve balances/imported counts on
//! failure, and localize every user-facing sync state.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn absent(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

/// Rejects an exact identifier occurrence without matching longer property names
/// such as `record.last_sync_attempt_at` when checking for legacy `last_sync_at`.
fn absent_property(haystack: &str, needle: &str, label: &str) {
    let mut rest = haystack;
    while let Some(index) = rest.find(needle) {
        let after = rest[index + needle.len()..].chars().next();
        let exact = !matches!(after, Some(c) if c.is_ascii_alphanumeric() || c == '_');
        assert!(!exact, "unexpected {label}: {needle}");
        rest = &rest[index + needle.len()..];
    }
}

#[test]
fn profile_sync_only_succeeds_after_a_complete_durable_import() {
    let decision = read("botserver/crates/botbanking/src/bank_feed.rs");
    for needle in [
        "NeverSynced",
        "InProgress",
        "Succeeded",
        "Failed",
        "Disconnected",
        "Unsupported",
        "if attempt.in_progress",
        "SyncOutcome::InProgress",
        "if attempt.probe_only",
        "if attempt.local_update_only",
        "if attempt.interrupted || !attempt.complete_response",
        "if !attempt.durable_import",
        "pub fn platform_sync_decision",
        "pub fn summarize_sync_outcomes",
        "pub fn success(&self) -> bool",
    ] {
        contains(&decision, needle, "truthful sync decision");
    }
    contains(
        &decision,
        "if attempt.disconnected",
        "disconnected accounts are rejected before success",
    );
    contains(
        &decision,
        "if !attempt.provider_configured",
        "local rows without a provider are unsupported",
    );
}

#[test]
fn account_creation_and_failed_sync_preserve_verified_state() {
    let accounts =
        read("botserver/crates/botbanking/src/accounts_pix/default_account_type.rs");
    contains(&accounts, "last_sync, status, provider_id", "account insert columns");
    contains(&accounts, "$7, $8, NULL, 'active'", "manual account starts with null sync timestamp");
    contains(&accounts, "never_synced", "manual account starts never-synced");
    contains(&accounts, "last_verified_success: None", "manual account has no verified success");
    contains(&accounts, "last_imported_rows: 0", "manual account starts with zero imported rows");
    absent(&accounts, "Some(now)", "account creation never stamps now as a sync");

    let sync = read("botserver/crates/botbanking/src/accounts_pix/sync_accounts.rs");
    contains(&sync, "account_sync_decision", "account sync uses the truthful decision");
    contains(&sync, "last_verified_sync_at = $1", "verified success advances separately");
    contains(&sync, "SET last_sync_attempt_at = $1, last_sync_outcome = $2", "failed attempt leaves verified data");
    contains(&sync, "last_imported_rows = $2", "verified import persists row count");
    contains(&sync, "balance = $3", "verified provider balance is applied only on success");
    contains(&sync, "WHERE id = $4 AND branch_id = $5", "success update is branch scoped");
    contains(&sync, "last_sync_error = $3", "failure update records stable reason");
    contains(&sync, "summarize_sync_outcomes", "bulk summary is explicit per outcome");
    contains(&sync, "WHERE branch_id = $1 AND ($2::uuid IS NULL OR id = $2)", "account ownership is branch scoped");
    contains(&sync, "\"last_sync\": serde_json::Value::Null", "bulk sync never claims a local timestamp");
    contains(&sync, "\"last_imported_rows\": imported", "failed accounts keep previous imported count");
    contains(&sync, "\"outcome\": decision.outcome.as_str()", "results expose explicit outcome");
    contains(&sync, "\"reason\": decision.reason", "results expose stable reason");
    let failure_update = match sync.find("SET last_sync_attempt_at = $1, last_sync_outcome = $2") {
        Some(index) => &sync[index..index + 220],
        None => panic!("missing failure update"),
    };
    absent(&failure_update, "balance =", "failed sync never replaces balance");
    absent(&failure_update, "last_verified_sync_at =", "failed sync never advances verified time");
    absent(&failure_update, "last_imported_rows =", "failed sync never rewrites imported rows");
    absent(&sync, "unwrap_or_else(|_| Decimal::default())", "errors never zero a known balance");
}

#[test]
fn platform_sync_records_attempt_without_advancing_verified_success() {
    let platform = read("botserver/crates/botbanking/src/platform_sync.rs");
    for needle in [
        "platform_sync_decision",
        "SELECT id, status FROM banking_platforms WHERE id = $1 AND branch_id = $2 LIMIT 1",
        "last_sync_attempt_at = $1, last_sync_outcome = $2, last_sync_error = $3",
        "last_verified_sync_at = $1",
        "no bank connector is configured",
        "WHERE id = $4 AND branch_id = $5",
    ] {
        contains(&platform, needle, "platform sync truthfulness");
    }
    absent(&platform, "last_sync = NOW()", "platform sync never stamps now locally");
    absent(&platform, "status = 'synced'", "platform sync never fakes a synced status");
    let failure = match platform.find("SET last_sync_attempt_at = $1, last_sync_outcome = $2") {
        Some(index) => &platform[index..index + 220],
        None => panic!("missing platform failure update"),
    };
    absent(&failure, "last_verified_sync_at =", "failed platform attempt preserves verified time");
    absent(&failure, "last_sync =", "failed platform attempt preserves audit timestamp");

    let handlers = read("botserver/crates/botbanking/src/handlers.rs");
    contains(&handlers, "no bank connector is configured", "legacy detail retained for callers");
    absent(&handlers, "last_sync = NOW()", "handlers never stamp local platform success");

    let records = read("botserver/crates/botbanking/src/records.rs");
    for needle in [
        "pub last_attempt:",
        "pub last_verified_success:",
        "pub sync_outcome:",
        "pub sync_error:",
        "pub last_imported_rows:",
        "last_verified_sync_at AS last_verified_success",
        "last_sync_attempt_at AS last_attempt",
        "last_sync_outcome AS sync_outcome",
    ] {
        contains(&records, needle, "platform list exposes persisted sync outcome");
    }
}

#[test]
fn connection_metadata_never_labels_legacy_timestamps_as_verified() {
    let handlers = read("botserver/crates/botintegrations/src/banking_handlers.rs");
    for needle in [
        "attach_banking_sync_state",
        "last_verified_sync_at",
        "last_sync_attempt_at",
        "last_sync_outcome",
        "last_imported_rows",
        "lower(COALESCE(provider_id, '')) = $2",
    ] {
        contains(&handlers, needle, "connection exposes persisted banking sync state");
    }
    let state = read("botui/ui/suite/integrations/modules/01_state.js");
    absent_property(&state, "record.last_sync_at", "legacy last_sync_at is not promoted to verified");
    absent_property(&state, "record.banking_consent.last_sync_at", "legacy consent last_sync_at is not promoted to verified");
    absent(&state, "record.last_verified_at", "ambiguous timestamp is not promoted to verified");
    contains(&state, "record.last_verified_sync_at", "explicit verified timestamp is read");
    contains(&state, "record.last_sync_outcome", "connection sync outcome is parsed");

    let meta = read("botui/ui/suite/integrations/modules/02_source_kind.js");
    absent_property(&meta, "row.last_sync_at", "connected list never shows legacy timestamp as verified");
    absent_property(&meta, "consent.last_sync_at", "connected list never promotes legacy consent timestamp");
    absent(&meta, "row.last_verified_at", "connected list uses explicit verification");
    contains(&meta, "row.last_verified_sync_at", "connected list reads verified timestamp");
    contains(&meta, "integrations-banking-sync-state", "connected list localizes sync outcome");
    contains(&meta, "data-banking-sync-outcome", "connected list exposes outcome state");

    let detail = read("botui/ui/suite/integrations/modules/03d_banking_detail.js");
    absent_property(&detail, "row.last_sync_at", "connection detail never labels legacy timestamp as verified");
    absent_property(&detail, "consent.last_sync_at", "connection detail never promotes legacy consent timestamp");
    absent(&detail, "row.last_verified_at", "connection detail uses explicit verification");
    absent(&detail, "consent.last_verified_at", "connection detail never promotes consent fallback");
    contains(&detail, "row.last_verified_sync_at", "connection detail reads persisted verified time");
    contains(&detail, "data-banking-sync-outcome", "connection detail shows persisted outcome");
}

#[test]
fn account_and_platform_shortcuts_report_truthful_results() {
    let core = read("botui/ui/suite/banking/modules/01_core.js");
    for needle in [
        "err.reason = reason",
        "err.outcome = outcome",
        "syncOutcomeText",
        "syncReasonText",
        "syncSummaryText",
        "setSyncStatus",
        "banking-sync-summary",
        "banking-sync-reason-unknown",
    ] {
        contains(&core, needle, "shared truthful sync helper");
    }

    let accounts = read("botui/ui/suite/banking/modules/02_transactions_accounts.js");
    for needle in [
        "a.last_verified_success",
        "a.last_imported_rows",
        "a.sync_outcome",
        "a.sync_error",
        "this.syncSummaryText(data || {})",
        "this.syncT('banking-sync-single-failed'",
        "this.syncT('banking-sync-single-succeeded'",
        "this.syncT('banking-sync-single-empty'",
        "this.setSyncStatus('accounts-sync-status'",
        "'accounts-sync-status'",
    ] {
        contains(&accounts, needle, "account sync reports actual result");
    }
    absent(&accounts, "a.last_sync", "account row does not display legacy timestamp as verified");
    absent(&accounts, "All accounts synced", "bulk sync no longer announces unconditional success");
    absent(&accounts, "this.toast('Sync failed: '", "sync failure is localized");
    contains(&accounts, "this.loadAccounts().catch(() => {})", "failed sync reloads persisted outcome");

    let platforms = read("botui/ui/suite/banking/modules/03_platforms_reconcile.js");
    for needle in [
        "p.last_verified_success",
        "p.last_imported_rows",
        "p.sync_outcome",
        "p.sync_error",
        "this.syncT('banking-sync-platform-failed'",
        "this.syncT('banking-sync-platform-succeeded'",
        "this.setSyncStatus('platforms-sync-status'",
        "View platform orders",
        "Match failed:",
    ] {
        contains(&platforms, needle, "platform action stays truthful and preserves anchors");
    }
    absent(&platforms, "p.last_sync", "platform card does not display legacy timestamp as verified");
    absent(&platforms, "this.toast('Sync failed: '", "platform sync failure is localized");

    let boot = read("botui/ui/suite/banking/modules/05_reports_settings_boot.js");
    contains(&boot, "t.setAttribute('role', 'status')", "toast is a status region");
    contains(&boot, "t.setAttribute('aria-live', 'polite')", "toast announces politely");
    contains(&boot, "const REPORT_GENERATION_AVAILABLE = false;", "existing report guard preserved");

    let html = read("botui/ui/suite/banking/banking.html");
    for needle in [
        "id=\"accounts-sync-status\"",
        "role=\"status\"",
        "aria-live=\"polite\"",
        "data-i18n=\"banking-sync-column-last-verified\"",
        "data-i18n=\"banking-sync-column-imported-rows\"",
        "data-i18n=\"banking-sync-column-state\"",
        "id=\"platforms-sync-status\"",
    ] {
        contains(&html, needle, "banking sync status markup");
    }
}

#[test]
fn persisted_outcome_migration_and_schema_stay_in_sync() {
    let up = read("botserver/migrations/6.10.8-banking-sync-imported-rows/up.sql");
    let down = read("botserver/migrations/6.10.8-banking-sync-imported-rows/down.sql");
    for table in ["banking_accounts", "banking_platforms"] {
        contains(&up, table, "migration covers banking table");
        contains(&down, table, "migration rollback covers banking table");
    }
    contains(&up, "ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0", "imported rows column");
    contains(&down, "DROP COLUMN IF EXISTS last_imported_rows", "imported rows rollback");
    let schema = read("botschema/src/banking.rs");
    contains(&schema, "last_imported_rows -> BigInt", "diesel schema matches migration");
    let storage = read("botserver/crates/botbanking/src/storage.rs");
    contains(&storage, "last_imported_rows BIGINT NOT NULL DEFAULT 0", "runtime schema matches migration");
    contains(&storage, "ADD COLUMN IF NOT EXISTS last_imported_rows", "runtime alter adds imported rows");
}

#[test]
fn banking_sync_strings_exist_in_all_ten_locale_catalogs() {
    let workflow_keys = [
        "banking-add-account-action =",
        "banking-account-type =",
        "banking-account-balance =",
        "banking-account-status =",
        "banking-sync-action =",
        "banking-sync-all-action =",
        "banking-sync-now-action =",
        "banking-sync-action-label =",
        "banking-sync-column-last-verified =",
        "banking-sync-column-imported-rows =",
        "banking-sync-column-state =",
        "banking-sync-column-last-attempt =",
        "banking-sync-never-verified =",
        "banking-sync-last-attempt =",
        "banking-sync-outcome-never-synced =",
        "banking-sync-outcome-in-progress =",
        "banking-sync-outcome-succeeded =",
        "banking-sync-outcome-failed =",
        "banking-sync-outcome-disconnected =",
        "banking-sync-outcome-unsupported =",
        "banking-sync-reason-no-provider-configured =",
        "banking-sync-reason-connector-unavailable =",
        "banking-sync-reason-account-disconnected =",
        "banking-sync-reason-provider-access-revoked =",
        "banking-sync-reason-provider-cancelled =",
        "banking-sync-reason-provider-timeout =",
        "banking-sync-reason-provider-unavailable =",
        "banking-sync-reason-import-incomplete =",
        "banking-sync-reason-import-failed =",
        "banking-sync-reason-sync-in-progress =",
        "banking-sync-reason-probe-not-import =",
        "banking-sync-reason-local-update-not-verified =",
        "banking-sync-reason-unknown =",
        "banking-sync-single-succeeded =",
        "banking-sync-single-empty =",
        "banking-sync-single-failed =",
        "banking-sync-summary =",
        "banking-sync-summary-empty =",
        "banking-sync-platform-succeeded =",
        "banking-sync-platform-failed =",
        "banking-platform-empty =",
        "banking-platform-load-failed =",
        "banking-platform-order-count =",
        "banking-platform-revenue =",
        "banking-platform-pending-orders =",
    ];
    let integration_keys = [
        "integrations-banking-sync-state =",
        "integrations-banking-sync-never-synced =",
        "integrations-banking-sync-in-progress =",
        "integrations-banking-sync-succeeded =",
        "integrations-banking-sync-failed =",
        "integrations-banking-sync-disconnected =",
        "integrations-banking-sync-unsupported =",
    ];
    for locale in LOCALES {
        let workflows = read(&format!("botlib/locales/{locale}/ui-app-workflows.ftl"));
        for key in workflow_keys {
            contains(&workflows, key, "banking sync workflow locale key");
        }
        for placeholder in ["{account}", "{when}", "{rows}", "{reason}", "{succeeded}", "{total}", "{failed}", "{unsupported}"] {
            contains(&workflows, placeholder, "banking sync locale placeholder");
        }
        let integrations = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in integration_keys {
            contains(&integrations, key, "banking sync integrations locale key");
        }
        contains(&integrations, "{ $state }", "banking sync integration placeholder");
    }
}
