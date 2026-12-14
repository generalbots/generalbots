//! Tenant database pools under the deployment connection budget (#3281).
//!
//! Every pool acquired by the Database app goes through here, so an
//! over-budget request is answered with `503` and the machine code
//! `db_connection_budget_exhausted` instead of a generic failure or a silent
//! extra connection. The bot pool itself is created by
//! `BotDatabaseManager`; this module turns its `Option` back into the typed
//! refusal the budget recorded, and keeps the on-demand project/dev pools in
//! the same budgeted cache (they used to build a fresh pool per request).

use super::*;
use botcore::db_budget::{ConnectionBudgetError, PoolCacheError, PoolKey};

/// `max_size` of one on-demand project/dev pool. It fits inside the default
/// per-tenant share (`GB_DB_TENANT_POOL_CONNECTIONS`, 5).
const PROJECT_POOL_CONNECTIONS: usize = 3;

/// Typed, sanitized refusal: `503` + machine code + sizes only.
pub(super) fn budget_refusal(
    error: &ConnectionBudgetError,
) -> (StatusCode, Json<serde_json::Value>) {
    log::warn!(
        target: "gb.db_budget",
        "event=bot_database_refused code={} reason={} limit={} in_use={} requested={}",
        error.code(),
        error.reason(),
        error.limit,
        error.in_use,
        error.requested
    );
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(error.to_json()),
    )
}

/// Maps a cache failure onto its HTTP shape.
pub(super) fn pool_cache_error(
    error: PoolCacheError,
) -> (StatusCode, Json<serde_json::Value>) {
    match error {
        PoolCacheError::Budget(refusal) => budget_refusal(&refusal),
        PoolCacheError::Build(message) => sanitized_error("botdatabase::pool_build", &message),
    }
}

/// Maps a read failure onto its HTTP shape.
pub(super) fn read_failure_response(
    failure: &super::postgres_pool_stash::ReadFailure,
) -> (StatusCode, Json<serde_json::Value>) {
    match failure {
        super::postgres_pool_stash::ReadFailure::Budget(refusal) => budget_refusal(refusal),
        super::postgres_pool_stash::ReadFailure::Failed(_) => {
            sanitized_error("botdatabase::read", failure)
        }
    }
}

/// The bot's own database pool, or the typed refusal that denied it.
///
/// `BotDatabaseService::get_bot_pool` answers `Option`, so the budget records
/// the refusal under the tenant's key while admitting and this function
/// consumes it immediately — the same request always reports the reason it
/// was refused.
pub(super) fn get_bot_pool(
    state: &AppState,
    bot_id: uuid::Uuid,
) -> Result<botcore::shared::utils::DbPool, (StatusCode, Json<serde_json::Value>)> {
    match state.bot_database_manager.get_bot_pool(bot_id) {
        Some(pool) => Ok(pool),
        None => match botcore::db_budget::take_refusal(&PoolKey::bot(bot_id)) {
            Some(refusal) => Err(budget_refusal(&refusal)),
            None => Err(error_response("Bot database not available")),
        },
    }
}

/// Cached pool for an on-demand project/dev database, charged against the
/// same deployment budget as the bot pools.
fn database_pool(
    db_name: &str,
) -> Result<botcore::shared::utils::DbPool, (StatusCode, Json<serde_json::Value>)> {
    let url = botcore::project_db::database_url_for(db_name);
    let max_size = u32::try_from(PROJECT_POOL_CONNECTIONS).unwrap_or(3).max(1);
    botcore::db_budget::database_pools()
        .get_or_create(db_name.to_string(), PROJECT_POOL_CONNECTIONS, || {
            let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(url);
            diesel::r2d2::Pool::builder()
                .max_size(max_size)
                .min_idle(Some(0))
                .connection_timeout(std::time::Duration::from_secs(5))
                .idle_timeout(Some(std::time::Duration::from_secs(300)))
                .build(manager)
                .map_err(|error| format!("Project database pool: {error}"))
        })
        .map_err(pool_cache_error)
}

/// #1386 — environment override for the DB dialog. `X-Db-Env: dev` points
/// the whole dialog at the bot's dev-twin database (`bot_..._dev`, the
/// database a `{bot}-dev` twin bot would own) instead of the production one,
/// so a developer can browse both environments from the same UI. The twin
/// database is created on demand; production stays untouched.
pub(super) fn get_bot_pool_for_env(
    state: &AppState,
    bot_id: uuid::Uuid,
    env: &str,
) -> Result<botcore::shared::utils::DbPool, (StatusCode, Json<serde_json::Value>)> {
    let is_dev = matches!(env.to_ascii_lowercase().as_str(), "dev" | "test" | "development");
    if !is_dev {
        return get_bot_pool(state, bot_id);
    }
    let dev_db = dev_database_name(bot_id)?;
    database_pool(&dev_db)
}

/// Resolves (and creates on demand) the dev-twin database of a bot.
fn dev_database_name(
    bot_id: uuid::Uuid,
) -> Result<String, (StatusCode, Json<serde_json::Value>)> {
    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct BotDbRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
        database_name: Option<String>,
    }
    let row: BotDbRow = diesel::sql_query(
        "SELECT database_name FROM bots WHERE id = $1 AND is_active = true",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .get_result(&mut conn)
    .map_err(|_| error_response("Bot not found or inactive"))?;

    let prod_db = row
        .database_name
        .ok_or_else(|| error_response("Bot has no database yet"))?;
    let dev_db = if prod_db.ends_with("_dev") {
        prod_db
    } else {
        format!("{prod_db}_dev")
    };

    // #1447 S1 — identifier-safe by construction (derived from an existing
    // bot DB name); the strict allowlist check still runs at each
    // interpolation site below.
    botcore::project_db::assert_safe_db_name(&dev_db)
        .map_err(|e| error_response(&format!("Invalid dev database: {e}")))?;

    let exists: bool = diesel::sql_query(format!(
        "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = '{dev_db}') AS exists"
    ))
    .get_result::<ExistsRow>(&mut conn)
    .map(|r| r.exists)
    .map_err(|e| internal_error(&format!("Check dev database: {e}")))?;
    if !exists {
        diesel::sql_query(format!("CREATE DATABASE {dev_db}"))
            .execute(&mut conn)
            .map_err(|e| internal_error(&format!("Create dev database: {e}")))?;
    }
    Ok(dev_db)
}

/// #1386 — Vibe project context for the Database pane. `X-Vibe-Project: <uuid>`
/// selects the selected Vibe project's OWN database pair
/// (`app_{branch}_{project}` / `..._dev`), exactly like the Chat and Terminal
/// panes contextualize on the same selection. Every project kind owns its
/// pair (bots, websites and apps). The project must belong to the caller's
/// branch (resolved from the JWT claims — never client input), and `X-Db-Env`
/// keeps switching between the project's production database and its dev twin.
/// Project databases are created on demand so a fresh project can be inspected
/// before its first run.
pub(super) fn resolve_project_pool(
    project_id: uuid::Uuid,
    headers: &HeaderMap,
) -> Result<botcore::shared::utils::DbPool, (StatusCode, Json<serde_json::Value>)> {
    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct ProjectRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: uuid::Uuid,
    }
    let project: ProjectRow = diesel::sql_query(
        "SELECT name, branch_id FROM vibe_projects WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(project_id)
    .get_result(&mut conn)
    .map_err(|_| error_response("Vibe project not found"))?;

    // Tenant check: the caller's branch must own the project (nil branch =
    // global/super-admin scope, same rule as authorize_bot_access). GHSA-32c7:
    // an opaque `gb_*` session has no JWT claims, so resolve its branch from
    // the session cache instead of silently skipping the check.
    let caller_branch = botcore::shared::tenant::branch_from_request(headers, &mut conn);
    match caller_branch {
        Some(branch) if branch == uuid::Uuid::nil() || branch == project.branch_id => {}
        _ => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"error": "Project not accessible in this workspace"})),
            ));
        }
    }

    let env = headers
        .get("X-Db-Env")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("production");
    let db_name =
        botcore::project_db::project_database_name(project.branch_id, &project.name, env);
    botcore::project_db::validate_db_name(&db_name)
        .map_err(|e| error_response(&format!("Invalid project database: {e}")))?;

    // #1447 S1 — the identifier is interpolated into pg_database text and
    // DDL below; the strict allowlist check runs at each interpolation site.
    botcore::project_db::assert_safe_db_name(&db_name)
        .map_err(|e| error_response(&format!("Invalid project database: {e}")))?;

    let exists: bool = diesel::sql_query(format!(
        "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = '{db_name}') AS exists"
    ))
    .get_result::<ExistsRow>(&mut conn)
    .map(|r| r.exists)
    .map_err(|e| internal_error(&format!("Check project database: {e}")))?;
    if !exists {
        diesel::sql_query(format!("CREATE DATABASE {db_name}"))
            .execute(&mut conn)
            .map_err(|e| internal_error(&format!("Create project database: {e}")))?;
        log::info!("apps database: created project database {db_name} on demand");
    }
    drop(conn);

    database_pool(&db_name)
}

/// `GET /api/database/pool-budget` — observable connection-budget counters.
pub async fn pool_budget_snapshot(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let snapshot = botcore::db_budget::global().snapshot();
    serde_json::to_value(&snapshot)
        .map(Json)
        .map_err(|e| sanitized_error("botdatabase::pool_budget", &e))
}
