//! The verification report and the cross-tenant check.
//!
//! Two things the report proves, checked rather than asserted:
//!
//! 1. **The counts are the truth.** They are recomputed from the same item list
//!    the apply walked, so "3 conversations" always means three conversation
//!    items reached a final status — never a number the importer hoped for.
//! 2. **Nothing crosses the tenant.** [`isolation_check`] counts every object
//!    this import wrote and splits the count by owner. A row owned by another
//!    tenant is the only way a cross-tenant leak can start, because every read
//!    the importer performs is filtered by that same owner.
//!
//! The read-back comparison of each object lives in [`super::spot_checks`].

use botcore::shared::state::AppState;
use chrono::{DateTime, Utc};
use diesel::QueryableByName;
use diesel::RunQueryDsl;
use diesel::sql_types::{Array, Text, Uuid as DieselUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::ApiError;
use super::bundle::ItemKind;
use super::plan::{ItemReport, KindCounts, Totals};
use super::scope::TenantScope;

/// One read-back comparison of an imported object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotCheck {
    pub kind: ItemKind,
    pub source_key: String,
    pub label: String,
    /// Bytes the bundle declared.
    pub source_bytes: u64,
    /// Bytes the target holds, read back.
    pub target_bytes: u64,
    /// Who owns the target object.
    pub owner: String,
    /// Whether the read-back matched the declaration.
    pub matches: bool,
    pub detail: String,
}

/// Whether every object this import wrote belongs to this tenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsolationCheck {
    pub sessions_in_scope: u64,
    pub sessions_outside: u64,
    pub memories_in_scope: u64,
    pub memories_outside: u64,
    pub tools_in_scope: u64,
    pub tools_outside: u64,
    pub files_in_scope: u64,
    pub files_outside: u64,
    pub clean: bool,
}

impl IsolationCheck {
    /// The check is clean only when nothing in the bundle is owned outside the
    /// tenant: any outside row is a leak. Deriving it here keeps a hand-built
    /// value from claiming `clean: true` while carrying one.
    #[must_use]
    pub fn derive_clean(mut self) -> Self {
        self.clean = self.sessions_outside == 0
            && self.memories_outside == 0
            && self.tools_outside == 0
            && self.files_outside == 0;
        self
    }
}

/// The tenant an import belongs to, as the report states it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantSummary {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub bot_name: String,
}

impl TenantSummary {
    pub fn of(scope: &TenantScope) -> Self {
        Self {
            org_id: scope.org_id,
            branch_id: scope.branch_id,
            bot_id: scope.bot_id,
            bot_name: scope.bot_name.clone(),
        }
    }
}

/// The downloadable verification report.
#[derive(Debug, Clone, Serialize)]
pub struct VerificationReport {
    pub phase: String,
    pub import_id: Uuid,
    pub source: String,
    pub bundle_sha256: String,
    pub bundle_bytes: u64,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub tenant: TenantSummary,
    pub items: Vec<ItemReport>,
    pub counts: Vec<KindCounts>,
    pub totals: Totals,
    pub spot_checks: Vec<SpotCheck>,
    pub isolation: IsolationCheck,
}

impl VerificationReport {
    /// The report as pretty JSON, for the download endpoint and the object.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|error| format!("report json: {error}"))
    }
}

/// Counts of one object type, recomputed from a final item list.
pub fn counts(items: &[ItemReport]) -> Vec<KindCounts> {
    let mut counts: Vec<KindCounts> = ItemKind::ALL
        .iter()
        .map(|kind| KindCounts::empty(*kind))
        .collect();
    for item in items {
        if let Some(entry) = counts.iter_mut().find(|entry| entry.kind == item.kind) {
            entry.tally(item);
        }
    }
    counts
}

/// Totals of a final item list, grouped from [`counts`].
pub fn totals(items: &[ItemReport]) -> Totals {
    let counts = counts(items);
    Totals {
        total: counts.iter().map(|kind| kind.total).sum(),
        new: counts.iter().map(|kind| kind.new).sum(),
        duplicate: counts.iter().map(|kind| kind.duplicate).sum(),
        rejected: counts.iter().map(|kind| kind.rejected).sum(),
        imported: counts.iter().map(|kind| kind.imported).sum(),
        skipped: counts.iter().map(|kind| kind.skipped).sum(),
        failed: counts.iter().map(|kind| kind.failed).sum(),
        bytes: counts.iter().map(|kind| kind.bytes).sum(),
    }
}

/// The cross-tenant check, run against the identities this import used.
pub fn isolation_check(
    state: &AppState,
    scope: &TenantScope,
    conversation_keys: &[String],
    memory_keys: &[String],
    tool_names: &[String],
    file_paths: &[String],
) -> Result<IsolationCheck, ApiError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("migration report: pool", error))?;
    let check = IsolationCheck {
        sessions_in_scope: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM user_sessions \
             WHERE data->'migration'->>'source_key' = ANY($1::text[]) AND branch_id = $2::uuid",
            conversation_keys,
            scope.branch_id,
        )?,
        sessions_outside: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM user_sessions \
             WHERE data->'migration'->>'source_key' = ANY($1::text[]) AND branch_id <> $2::uuid",
            conversation_keys,
            scope.branch_id,
        )?,
        memories_in_scope: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM bot_memories \
             WHERE key = ANY($1::text[]) AND bot_id = $2::uuid",
            memory_keys,
            scope.bot_id,
        )?,
        memories_outside: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM bot_memories \
             WHERE key = ANY($1::text[]) AND bot_id <> $2::uuid",
            memory_keys,
            scope.bot_id,
        )?,
        tools_in_scope: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM basic_tools \
             WHERE tool_name = ANY($1::text[]) AND bot_id = $2::uuid",
            tool_names,
            scope.bot_id,
        )?,
        tools_outside: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM basic_tools \
             WHERE tool_name = ANY($1::text[]) AND bot_id <> $2::uuid",
            tool_names,
            scope.bot_id,
        )?,
        files_in_scope: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM drive_files \
             WHERE path = ANY($1::text[]) AND branch_id = $2::uuid",
            file_paths,
            scope.branch_id,
        )?,
        files_outside: paired_count(
            &mut conn,
            "SELECT count(*)::bigint AS value FROM drive_files \
             WHERE path = ANY($1::text[]) AND branch_id <> $2::uuid",
            file_paths,
            scope.branch_id,
        )?,
        clean: true,
    };
    Ok(check.derive_clean())
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    value: i64,
}

/// One bounded count. An empty key list answers zero without a round trip, so
/// a bundle that carried no memories never queries `bot_memories`.
fn paired_count(
    conn: &mut diesel::PgConnection,
    sql: &str,
    keys: &[String],
    scope_id: Uuid,
) -> Result<u64, ApiError> {
    if keys.is_empty() {
        return Ok(0);
    }
    diesel::sql_query(sql)
        .bind::<Array<Text>, _>(keys)
        .bind::<DieselUuid, _>(scope_id)
        .get_result::<CountRow>(conn)
        .map(|row| row.value.max(0) as u64)
        .map_err(|error| super::api_error_internal("migration report: count", error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind, status: super::super::bundle::ItemStatus, bytes: u64) -> ItemReport {
        ItemReport {
            kind,
            source_key: format!("{}-a", kind.as_str()),
            label: "a".to_string(),
            status,
            fingerprint: "f".to_string(),
            bytes,
            reason: None,
            reason_code: None,
            target: None,
        }
    }

    #[test]
    fn the_totals_are_recomputed_from_the_same_items_the_counts_use() {
        let items = vec![
            item(
                ItemKind::Conversation,
                super::super::bundle::ItemStatus::Imported,
                10,
            ),
            item(
                ItemKind::Conversation,
                super::super::bundle::ItemStatus::Skipped,
                20,
            ),
            item(
                ItemKind::Memory,
                super::super::bundle::ItemStatus::Failed,
                5,
            ),
        ];
        let totals = totals(&items);
        assert_eq!(totals.total, 3);
        assert_eq!(totals.imported, 1);
        assert_eq!(totals.skipped, 1);
        assert_eq!(totals.failed, 1);
        assert_eq!(totals.bytes, 35);
        let counts = counts(&items);
        assert_eq!(counts.len(), ItemKind::ALL.len());
    }

    #[test]
    fn an_isolation_check_is_clean_only_when_nothing_is_owned_outside() {
        let clean = IsolationCheck {
            sessions_in_scope: 2,
            sessions_outside: 0,
            memories_in_scope: 1,
            memories_outside: 0,
            tools_in_scope: 1,
            tools_outside: 0,
            files_in_scope: 3,
            files_outside: 0,
            clean: true,
        };
        assert!(clean.derive_clean().clean);
        let leaked = IsolationCheck {
            sessions_outside: 1,
            ..clean
        };
        assert!(
            !leaked.derive_clean().clean,
            "a row owned by another tenant is a leak"
        );
    }
}
