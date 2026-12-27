use super::sql_policy;
use super::sql_reader_role;
use super::*;
use botcore::db_budget::{self, ConnectionBudgetError, ConnectionPermit, PoolKey};
use botsecurity_core::error_sanitizer::log_and_sanitize_tuple;

/// Logs the full failure server-side and answers with the sanitized text, so a
/// database error never echoes a DSN, an internal path or another tenant's
/// identifiers to the client (#2753). The caller keeps the concrete
/// `(StatusCode, Json<Value>)` shape its sibling arms return.
pub(super) fn sanitized_error(
    context: &str,
    error: &(impl std::fmt::Display + ?Sized),
) -> (StatusCode, Json<serde_json::Value>) {
    let (status, message) =
        log_and_sanitize_tuple(error, context, StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(serde_json::json!({ "error": message })))
}

/// Why a tenant read did not run. The budget variant carries the typed
/// refusal so the endpoint answers `503 db_connection_budget_exhausted`
/// instead of a generic internal error (#3281).
#[derive(Debug)]
pub(super) enum ReadFailure {
    Budget(ConnectionBudgetError),
    Failed(String),
}

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Budget(error) => error.fmt(f),
            Self::Failed(message) => f.write_str(message),
        }
    }
}

/// Idle read-only clients kept per tenant database.
///
/// Every stashed client holds one budget permit for as long as it is cached,
/// so a read-only checkpoint is counted against the same deployment budget as
/// the r2d2 pools (#3281). The cap keeps a single tenant from stashing a
/// connection per request.
const MAX_IDLE_READERS_PER_DATABASE: usize = 2;

struct StashedReader {
    client: postgres::Client,
    /// Released only when the cached client is dropped.
    _permit: ConnectionPermit,
}

/// Process-lifetime cache of idle per-bot postgres connections, so the SQL
/// runner reuses a connection instead of opening a fresh TCP connection
/// (plus auth handshake) for every query. Keyed by the resolved per-bot
/// database URL, which is stable within a process lifetime. `postgres::Client`
/// is `Send` but not `Sync`, so connections are moved in/out of the stash
/// rather than shared.
fn postgres_pool_stash() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, Vec<StashedReader>>,
> {
    static STASH: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Vec<StashedReader>>>,
    > = std::sync::OnceLock::new();
    STASH.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn checkout_postgres_client(db_url: &str) -> Option<StashedReader> {
    postgres_pool_stash()
        .lock()
        .ok()
        .and_then(|mut stash| stash.get_mut(db_url).and_then(|conns| conns.pop()))
}

fn checkin_postgres_client(db_url: &str, reader: StashedReader) {
    if let Ok(mut stash) = postgres_pool_stash().lock() {
        let conns = stash.entry(db_url.to_string()).or_default();
        if conns.len() < MAX_IDLE_READERS_PER_DATABASE {
            conns.push(reader);
        }
        // Otherwise `reader` is dropped here and its budget permit released.
    }
}

/// Opens a read-only client after the budget admits it. The permit lives as
/// long as the client, whether it is checked out or idle in the stash.
fn open_postgres_client(db_url: &str) -> Result<StashedReader, ReadFailure> {
    let db_name = db_budget::database_name_from_url(db_url).ok_or_else(|| {
        ReadFailure::Failed("Could not derive the tenant database name".to_string())
    })?;
    let permit = db_budget::global()
        .reserve(&PoolKey::reader(&db_name), 1)
        .map_err(ReadFailure::Budget)?;
    match postgres::Client::connect(db_url, postgres::NoTls) {
        Ok(client) => Ok(StashedReader {
            client,
            _permit: permit,
        }),
        // `permit` drops here: a failed connect never leaks capacity.
        Err(error) => Err(ReadFailure::Failed(format!("Connection failed: {error}"))),
    }
}

/// Runs a read statement inside `BEGIN TRANSACTION READ ONLY`, as a dedicated
/// non-superuser role.
///
/// The statement policy (`super::sql_policy`) decides what reaches this
/// function, and PostgreSQL enforces the same contract twice: the transaction
/// is read-only (any write — including a data-modifying CTE the policy failed
/// to classify — fails with `25006 read_only_sql_transaction`) and the session
/// switches to `gb_sql_reader`, which cannot read server files, other tenants'
/// catalogs or anything outside the tenant schema. The transaction is always
/// rolled back, so neither the read-only state nor the restricted role leaks to
/// the next request that reuses the pooled connection.
///
/// Ordering: the role/grants setup is DDL/DCL and PostgreSQL refuses it inside
/// a read-only transaction, so it runs first (cached per database once it
/// succeeds). `SET LOCAL ROLE` then runs inside the read-only transaction,
/// where `SET` is allowed. Either step failing aborts the read; the statement
/// is never executed with the bootstrap superuser's privileges.
///
/// The simple (text) protocol is used on purpose: every value arrives as a
/// `String`, so NUMERIC/arrays/enums and any other unmapped type degrade to
/// text instead of a binary deserialization panic.
pub(super) fn execute_via_postgres_sync(
    db_url: &str,
    query: &str,
) -> Result<(Vec<String>, Vec<serde_json::Value>), ReadFailure> {
    sql_policy::classify_read(query).map_err(|e| ReadFailure::Failed(e.message()))?;

    let reader = match checkout_postgres_client(db_url) {
        Some(reader) => reader,
        None => open_postgres_client(db_url)?,
    };
    let StashedReader {
        mut client,
        _permit: permit,
    } = reader;

    // DDL/DCL: must run before BEGIN TRANSACTION READ ONLY.
    sql_reader_role::ensure_reader_role(&mut client, db_url).map_err(ReadFailure::Failed)?;

    client
        .batch_execute("BEGIN TRANSACTION READ ONLY")
        .map_err(|e| ReadFailure::Failed(format!("Could not start a read-only transaction: {e}")))?;

    if let Err(error) = client.batch_execute(sql_reader_role::SET_READER_ROLE_SQL) {
        // The role or its grants were revoked: retry the setup on the next
        // request instead of failing forever, and never run as the bootstrap
        // role in the meantime.
        sql_reader_role::invalidate_setup(db_url);
        let _ = client.batch_execute("ROLLBACK");
        return Err(ReadFailure::Failed(format!(
            "Could not assume the read-only database role: {error}"
        )));
    }

    let messages = match client.simple_query(query) {
        Ok(messages) => messages,
        Err(e) => {
            let _ = client.batch_execute("ROLLBACK");
            return Err(ReadFailure::Failed(format!("Query failed: {e}")));
        }
    };

    let (columns, rows) = rows_from_messages(&messages);

    // A successful read means the connection is still healthy — return it to
    // the idle stash for reuse. On a failed rollback the connection state is
    // unknown, so it is dropped (a fresh one is opened on the next request).
    match client.batch_execute("ROLLBACK") {
        Ok(()) => {
            checkin_postgres_client(
                db_url,
                StashedReader {
                    client,
                    _permit: permit,
                },
            );
            Ok((columns, rows))
        }
        Err(e) => Err(ReadFailure::Failed(format!(
            "Could not close the read-only transaction: {e}"
        ))),
    }
}

/// Extracts column names and rows from a simple-query result, capped at
/// [`MAX_QUERY_ROWS`]. The cap applies to every read shape (including `WITH`),
/// so a query that cannot carry a `LIMIT` still returns a bounded result. The
/// caller's SQL is never rewritten: appending `LIMIT` to text that may end in a
/// line comment would be its own injection hazard.
fn rows_from_messages(
    messages: &[postgres::SimpleQueryMessage],
) -> (Vec<String>, Vec<serde_json::Value>) {
    let mut columns: Vec<String> = Vec::new();
    for message in messages {
        if let postgres::SimpleQueryMessage::RowDescription(cols) = message {
            columns = cols.iter().map(|c| c.name().to_string()).collect();
            break;
        }
    }

    let mut rows: Vec<serde_json::Value> = Vec::new();
    for message in messages {
        if rows.len() >= MAX_QUERY_ROWS {
            break;
        }
        if let postgres::SimpleQueryMessage::Row(row) = message {
            let mut obj = serde_json::Map::new();
            for (i, col) in columns.iter().enumerate() {
                let value = row.try_get(i).unwrap_or(None).map(str::to_string);
                obj.insert(col.clone(), parse_cell(&value));
            }
            rows.push(serde_json::Value::Object(obj));
        }
    }

    (columns, rows)
}

/// The paged read to run against the bot's own database.
pub(super) struct TableQuery<'a> {
    pub state: Arc<AppState>,
    pub bot_id: &'a uuid::Uuid,
    pub query: &'a str,
    pub page: i64,
    pub page_size: i64,
    pub total_rows: i64,
    pub pk_column: Option<String>,
    pub col_names: Vec<String>,
}

pub(super) async fn execute_via_postgres(
    request: TableQuery<'_>,
) -> Result<Json<TableDataResponse>, (StatusCode, Json<serde_json::Value>)> {
    let TableQuery {
        state,
        bot_id,
        query,
        page,
        page_size,
        total_rows,
        pk_column,
        col_names,
    } = request;
    let db_url = get_bot_database_url(&state, *bot_id).await?;
    let query = query.to_string();

    let result = tokio::task::spawn_blocking(move || execute_via_postgres_sync(&db_url, &query))
        .await
        .map_err(|e| sanitized_error("botdatabase::table_read::join", &e))
        .map_err(|e: (StatusCode, Json<serde_json::Value>)| e)?;

    match result {
        Ok((_columns, rows)) => {
            // The query aliases each column as c1..cN (text-cast); remap the
            // keys back to the real column names so the grid can address cells
            // and the PK column by name. Without this, the frontend could not
            // find `row[pk_column]` and fell back to the row index (0, 1, ...),
            // producing UPDATE ... WHERE id = '0' (500 on UUID PKs) (#906).
            let rows: Vec<serde_json::Value> = rows
                .into_iter()
                .map(|row| {
                    let mut obj = serde_json::Map::new();
                    if let serde_json::Value::Object(map) = row {
                        for (i, col) in col_names.iter().enumerate() {
                            let key = format!("c{}", i + 1);
                            let value = map.get(&key).cloned().unwrap_or(serde_json::Value::Null);
                            obj.insert(col.clone(), value);
                        }
                    }
                    serde_json::Value::Object(obj)
                })
                .collect();

            Ok(Json(TableDataResponse {
                columns: col_names,
                rows,
                total: total_rows,
                total_rows,
                page,
                page_size,
                pk_column,
            }))
        }
        Err(e) => Err(read_failure_response(&e)),
    }
}

/// Runs SQL from the Database app.
///
/// Two layers guard this path (#3171):
///
/// 1. an administrator role on the verified caller — `authorize_bot_access`
///    only enforces tenant scoping, so it can never stand in for a role check;
/// 2. the statement policy — reads run in a PostgreSQL read-only transaction,
///    and only plain, single DML statements reach the intentional write path.
pub async fn execute_query(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<QueryRequest>,
) -> Result<Json<QueryResult>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let bot_id = extract_bot_id(&headers)?;

    let kind = sql_policy::classify(&payload.query).map_err(|e| error_response(&e.message()))?;
    let start = std::time::Instant::now();

    match kind {
        sql_policy::StatementKind::Mutation => {
            let mut conn = get_bot_conn_for_env(&state, bot_id, &headers)?;
            let outcome = diesel::sql_query(&payload.query).execute(&mut conn);
            let duration = start.elapsed().as_millis();
            let affected = match outcome {
                Ok(affected) => affected,
                Err(error) => {
                    record_query_history(
                        &headers,
                        bot_id,
                        &payload.query,
                        true,
                        None,
                        duration,
                        Some("Mutation failed"),
                    );
                    return Err(sanitized_error("botdatabase::execute_query::mutation", &error));
                }
            };
            record_query_history(
                &headers,
                bot_id,
                &payload.query,
                true,
                Some(i64::try_from(affected).unwrap_or(i64::MAX)),
                duration,
                None,
            );

            Ok(Json(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: i64::try_from(affected).unwrap_or(i64::MAX),
                is_mutation: true,
                duration_ms: duration,
            }))
        }
        sql_policy::StatementKind::Read => {
            let db_url = get_bot_database_url(&state, bot_id).await?;
            let query = payload.query.clone();

            let pg_result =
                tokio::task::spawn_blocking(move || execute_via_postgres_sync(&db_url, &query))
                    .await
                    .map_err(|e| sanitized_error("botdatabase::execute_query::join", &e))?;

            let duration = start.elapsed().as_millis();
            match pg_result {
                Ok((columns, rows)) => {
                    let row_count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
                    record_query_history(
                        &headers,
                        bot_id,
                        &payload.query,
                        false,
                        Some(row_count),
                        duration,
                        None,
                    );
                    Ok(Json(QueryResult {
                        row_count,
                        columns,
                        rows,
                        is_mutation: false,
                        duration_ms: duration,
                    }))
                }
                Err(e) => {
                    record_query_history(
                        &headers,
                        bot_id,
                        &payload.query,
                        false,
                        None,
                        duration,
                        Some("Read query failed"),
                    );
                    Err(read_failure_response(&e))
                }
            }
        }
    }
}
