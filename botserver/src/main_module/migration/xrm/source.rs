//! The read-only legacy XRM source.
//!
//! The DSN comes from Vault (`gbo/migration/xrm`, field `dsn`) or, on a developer
//! machine, `XRM_SOURCE_DSN`; it is never logged or serialized. Live
//! queries open a separate connection inside `SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY` with
//! statement and lock timeouts. `migration_cutover.source_writable = false`
//! blocks every run (`SourceFrozen`); post-freeze steps call [`require_frozen`]
//! and fail with `SourceNotFrozen` while the source is still writable.

use std::collections::BTreeMap;

use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use botcore::shared::state::AppState;

/// Vault path and field of the legacy XRM DSN.
pub const VAULT_PATH: &str = "gbo/migration/xrm";
pub const VAULT_FIELD: &str = "dsn";
/// Developer-only override (Vault wins when configured).
pub const ENV_DSN: &str = "XRM_SOURCE_DSN";
/// Enables the deterministic three-table fixture (tests and UAT without a DB).
pub const ENV_FIXTURE: &str = "GB_MIGRATION_XRM_FIXTURE";

/// MD5 of the empty input: the checksum of a table with no rows.
pub const EMPTY_CHECKSUM: &str = "d41d8cd98f00b204e9800998ecf8427e";

const STATEMENT_TIMEOUT: &str = "20s";
const LOCK_TIMEOUT: &str = "2s";
/// Typed connector failure: stable codes, never SQL, host, DSN or row values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XrmError {
    /// The freeze switch is on; nothing may read the legacy source.
    SourceFrozen,
    /// A post-freeze step ran while the source was still writable.
    SourceNotFrozen,
    /// Neither Vault nor the developer override provided a DSN.
    NoDsn,
    /// The source connection could not be opened.
    Unavailable,
    /// A read-only query failed (timeout, permission, unsupported query).
    QueryFailed,
    /// A table identifier did not survive the SQL identifier guard.
    InvalidIdentifier,
    /// The job or its tenant row does not exist.
    JobNotFound,
}

impl XrmError {
    pub fn code(self) -> &'static str {
        match self {
            Self::SourceFrozen => "source_frozen",
            Self::SourceNotFrozen => "source_not_frozen",
            Self::NoDsn => "xrm_dsn_missing",
            Self::Unavailable => "xrm_unavailable",
            Self::QueryFailed => "xrm_query_failed",
            Self::InvalidIdentifier => "xrm_invalid_identifier",
            Self::JobNotFound => "xrm_job_not_found",
        }
    }
}

impl std::fmt::Display for XrmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for XrmError {}

impl From<diesel::result::Error> for XrmError {
    fn from(_: diesel::result::Error) -> Self {
        Self::QueryFailed
    }
}

/// One legacy table as the inventory reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSnapshot {
    pub table: String,
    pub area: String,
    pub source_rows: u64,
    pub checksum: String,
    /// `id` when the table has an `id` column, `ctid` otherwise.
    pub checksum_kind: String,
    pub archive_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What one table scan asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRequest {
    pub table: String,
    /// Optional single natural-key column used to count duplicates.
    pub natural_key: Option<String>,
}

/// Deterministic statistics of one table, all read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanResult {
    pub table: String,
    pub rows: u64,
    pub checksum: String,
    pub checksum_kind: String,
    pub duplicate_rows: u64,
}

/// A resolved connector. The live variant keeps the DSN private and the type
/// deliberately does not implement `Debug` or `Serialize`.
pub struct XrmConnector {
    mode: Mode,
}

enum Mode {
    Live(String),
    Fixture,
}

impl XrmConnector {
    /// Resolve the connector for a job. Refuses before touching the source when
    /// the freeze switch says the legacy database must not be read.
    pub async fn for_job(state: &std::sync::Arc<AppState>, job_id: Uuid) -> Result<Self, XrmError> {
        check_runnable(source_writable(state, job_id).await?)?;
        Self::from_environment().await
    }

    /// Resolve mattering on the freeze switch. Used by tests and by the
    /// fixture-only UAT path.
    pub async fn from_environment() -> Result<Self, XrmError> {
        if fixture_enabled() {
            return Ok(Self {
                mode: Mode::Fixture,
            });
        }
        Ok(Self {
            mode: Mode::Live(resolve_dsn().await?),
        })
    }

    pub fn is_fixture(&self) -> bool {
        matches!(self.mode, Mode::Fixture)
    }

    /// Deterministic three-table connector for tests and UAT, no environment
    /// variable required.
    pub fn fixture() -> Self {
        Self {
            mode: Mode::Fixture,
        }
    }

    /// Enumerate public base tables, their row count, checksum and area.
    pub async fn inventory(&self) -> Result<Vec<TableSnapshot>, XrmError> {
        match &self.mode {
            Mode::Fixture => Ok(fixture_tables()),
            Mode::Live(dsn) => {
                let dsn = dsn.clone();
                tokio::task::spawn_blocking(move || live_inventory(&dsn))
                    .await
                    .map_err(|_| XrmError::Unavailable)?
            }
        }
    }

    /// Scan a bounded list of tables in one read-only transaction.
    pub async fn scan(&self, requests: Vec<ScanRequest>) -> Result<Vec<ScanResult>, XrmError> {
        match &self.mode {
            Mode::Fixture => Ok(fixture_scan(&requests)),
            Mode::Live(dsn) => {
                let dsn = dsn.clone();
                tokio::task::spawn_blocking(move || live_scan(&dsn, &requests))
                    .await
                    .map_err(|_| XrmError::Unavailable)?
            }
        }
    }
}

/// Pure freeze check, shared with the unit tests: a frozen source
/// (`source_writable = false`) admits no connector run.
pub fn check_runnable(source_writable: Option<bool>) -> Result<(), XrmError> {
    if source_writable == Some(false) {
        Err(XrmError::SourceFrozen)
    } else {
        Ok(())
    }
}

/// The current freeze switch of a job: `None` when no cutover row exists.
pub async fn source_writable(
    state: &std::sync::Arc<AppState>,
    job_id: Uuid,
) -> Result<Option<bool>, XrmError> {
    use diesel::sql_types::{Bool, Uuid as DieselUuid};
    use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};

    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Bool)]
        source_writable: bool,
    }

    let mut conn = state.conn.get().map_err(|_| XrmError::Unavailable)?;
    diesel::sql_query("SELECT source_writable FROM migration_cutover WHERE job_id = $1")
        .bind::<DieselUuid, _>(job_id)
        .get_result::<Row>(&mut conn)
        .optional()
        .map(|row| row.map(|row| row.source_writable))
        .map_err(|_| XrmError::QueryFailed)
}

/// Post-freeze operations call this: the switch must be on first.
pub async fn require_frozen(
    state: &std::sync::Arc<AppState>,
    job_id: Uuid,
) -> Result<(), XrmError> {
    match source_writable(state, job_id).await? {
        Some(false) => Ok(()),
        _ => Err(XrmError::SourceNotFrozen),
    }
}

fn fixture_enabled() -> bool {
    std::env::var(ENV_FIXTURE)
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Vault first, developer environment second.
async fn resolve_dsn() -> Result<String, XrmError> {
    if let Ok(manager) = botcoresecrets::SecretsManager::get_clone() {
        if let Ok(values) = manager.get_secret(VAULT_PATH).await {
            if let Some(dsn) = values.get(VAULT_FIELD) {
                if !dsn.trim().is_empty() {
                    return Ok(dsn.trim().to_string());
                }
            }
        }
    }
    match std::env::var(ENV_DSN) {
        Ok(dsn) if !dsn.trim().is_empty() => Ok(dsn.trim().to_string()),
        _ => Err(XrmError::NoDsn),
    }
}

pub(super) fn with_read<T>(
    dsn: &str,
    work: impl FnOnce(&mut PgConnection) -> Result<T, XrmError>,
) -> Result<T, XrmError> {
    let mut conn = PgConnection::establish(dsn).map_err(|_| XrmError::Unavailable)?;
    conn.transaction::<T, XrmError, _>(|conn| {
        diesel::sql_query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(conn)?;
        diesel::sql_query(format!(
            "SET LOCAL statement_timeout = '{STATEMENT_TIMEOUT}'"
        ))
        .execute(conn)?;
        diesel::sql_query(format!("SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'")).execute(conn)?;
        work(conn)
    })
}

#[derive(Debug, diesel::QueryableByName)]
struct NameRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(Debug, diesel::QueryableByName)]
struct StatsRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    row_count: i64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    checksum: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    row_count: i64,
}

/// The identifier guard: sanitize and require the name to be unchanged. This is
/// the only way a table/column name reaches a query string.
pub fn safe_identifier(name: &str) -> Result<String, XrmError> {
    let sanitized = botsecurity_core::sql_guard::sanitize_identifier(name);
    if sanitized.is_empty() || sanitized.len() > 63 || sanitized != name {
        return Err(XrmError::InvalidIdentifier);
    }
    Ok(sanitized)
}

fn base_tables(conn: &mut PgConnection) -> QueryResult<Vec<String>> {
    diesel::sql_query(
        "SELECT table_name AS name FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' \
         ORDER BY table_name ASC",
    )
    .load::<NameRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.name).collect())
}

fn id_columns(conn: &mut PgConnection) -> QueryResult<Vec<String>> {
    diesel::sql_query(
        "SELECT DISTINCT table_name AS name FROM information_schema.columns \
         WHERE table_schema = 'public' AND column_name = 'id'",
    )
    .load::<NameRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.name).collect())
}

/// Deterministic checksum of a whole table: ids when present, physical row
/// positions otherwise. An empty table hashes the empty string.
fn stats_sql(table: &str, has_id: bool) -> String {
    let aggregate = if has_id {
        "md5(string_agg(id::text, ',' ORDER BY id::text))"
    } else {
        "md5(string_agg(ctid::text, ',' ORDER BY ctid::text))"
    };
    format!(
        "SELECT count(*)::bigint AS row_count, COALESCE({aggregate}, md5('')) AS checksum \
         FROM \"{table}\""
    )
}

fn duplicate_sql(table: &str, key: &str) -> String {
    format!(
        "SELECT COALESCE(SUM(c - 1), 0)::bigint AS row_count FROM (\
         SELECT count(*)::bigint AS c FROM \"{table}\" \
         WHERE \"{key}\" IS NOT NULL GROUP BY \"{key}\" HAVING count(*) > 1) dup"
    )
}

fn live_inventory(dsn: &str) -> Result<Vec<TableSnapshot>, XrmError> {
    with_read(dsn, |conn| {
        let has_id: std::collections::HashSet<String> = id_columns(conn)?.into_iter().collect();
        let mut out = Vec::new();
        for table in base_tables(conn)? {
            let safe = safe_identifier(&table)?;
            let id = has_id.contains(&table);
            let stats = diesel::sql_query(stats_sql(&safe, id)).get_result::<StatsRow>(conn)?;
            let class = crate::main_module::migration::xrm::map::classify(&table);
            out.push(TableSnapshot {
                table,
                area: class.area.to_string(),
                source_rows: stats.row_count.max(0) as u64,
                checksum: stats.checksum.unwrap_or_else(|| EMPTY_CHECKSUM.to_string()),
                checksum_kind: if id { "id" } else { "ctid" }.to_string(),
                archive_only: class.archive_only,
                reason: class.reason.map(str::to_string),
            });
        }
        Ok(out)
    })
}

fn live_scan(dsn: &str, requests: &[ScanRequest]) -> Result<Vec<ScanResult>, XrmError> {
    with_read(dsn, |conn| {
        let has_id: std::collections::HashSet<String> = id_columns(conn)?.into_iter().collect();
        let mut out = Vec::new();
        for request in requests {
            let table = safe_identifier(&request.table)?;
            let id = has_id.contains(&request.table);
            let stats = diesel::sql_query(stats_sql(&table, id)).get_result::<StatsRow>(conn)?;
            let duplicates = match request.natural_key.as_deref() {
                Some(key) => {
                    let key = safe_identifier(key)?;
                    diesel::sql_query(duplicate_sql(&table, &key))
                        .get_result::<CountRow>(conn)?
                        .row_count
                }
                None => 0,
            };
            out.push(ScanResult {
                table: request.table.clone(),
                rows: stats.row_count.max(0) as u64,
                checksum: stats.checksum.unwrap_or_else(|| EMPTY_CHECKSUM.to_string()),
                checksum_kind: if id { "id" } else { "ctid" }.to_string(),
                duplicate_rows: duplicates.max(0) as u64,
            });
        }
        Ok(out)
    })
}

/// The three-table synthetic source. Names and counts are fixed, so a UAT
/// screenshot and a unit assertion describe the same data. No production row
/// value is present.
pub fn fixture_tables() -> Vec<TableSnapshot> {
    let mut tables = Vec::new();
    let fixtures: [(&str, u64, &str); 3] = [
        ("contacts", 3, "9f2b1c3d4e5f60718293a4b5c6d7e8f9"),
        ("mailing_members", 2, "0a1b2c3d4e5f60718293a4b5c6d7e8f9"),
        (
            "legacy_unknown_export",
            1,
            "d41d8cd98f00b204e9800998ecf8427e",
        ),
    ];
    for (table, rows, checksum) in fixtures {
        let class = crate::main_module::migration::xrm::map::classify(table);
        tables.push(TableSnapshot {
            table: table.to_string(),
            area: class.area.to_string(),
            source_rows: rows,
            checksum: checksum.to_string(),
            checksum_kind: if table == "legacy_unknown_export" {
                "ctid"
            } else {
                "id"
            }
            .to_string(),
            archive_only: class.archive_only,
            reason: class.reason.map(str::to_string),
        });
    }
    tables
}

/// Fixture duplicates: `contacts` has the same natural key twice.
pub fn fixture_scan(requests: &[ScanRequest]) -> Vec<ScanResult> {
    let known: BTreeMap<String, TableSnapshot> = fixture_tables()
        .into_iter()
        .map(|row| (row.table.clone(), row))
        .collect();
    requests
        .iter()
        .filter_map(|request| {
            let row = known.get(request.table.as_str())?;
            let duplicates = if request.natural_key.as_deref() == Some("email") {
                match request.table.as_str() {
                    "contacts" => 1,
                    "mailing_members" => 0,
                    _ => 0,
                }
            } else {
                0
            };
            Some(ScanResult {
                table: request.table.clone(),
                rows: row.source_rows,
                checksum: row.checksum.clone(),
                checksum_kind: row.checksum_kind.clone(),
                duplicate_rows: duplicates,
            })
        })
        .collect()
}
