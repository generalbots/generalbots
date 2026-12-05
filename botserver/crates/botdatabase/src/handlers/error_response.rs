use super::*;

pub(super) fn error_response(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"error": msg})),
    )
}
pub(super) fn internal_error(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({"error": msg})),
    )
}
/// Builds the `DEFAULT ...` clause for a column. A UUID primary key with no
/// explicit default gets `gen_random_uuid()` so the first row insert (which
/// omits the auto-generated PK) doesn't fail with a not-null violation.
/// #2772 — a client-supplied default is never interpolated directly: it must
/// pass the strict literal allowlist in [`validate_default`] first.
pub(super) fn column_default(
    col: &ColumnDef,
    data_type: &str,
) -> Result<String, (StatusCode, Json<serde_json::Value>)> {
    match col.default.as_ref() {
        Some(d) => Ok(format!(" DEFAULT {}", validate_default(d)?)),
        None if col.primary_key.unwrap_or(false) && data_type.eq_ignore_ascii_case("uuid") => {
            Ok(" DEFAULT gen_random_uuid()".to_string())
        }
        None => Ok(String::new()),
    }
}
pub(super) fn extract_bot_id(headers: &HeaderMap) -> Result<uuid::Uuid, (StatusCode, Json<serde_json::Value>)> {
    if let Some(v) = headers.get("X-Bot-Id").and_then(|v| v.to_str().ok()) {
        let bot_id = uuid::Uuid::parse_str(v)
            .map_err(|_| error_response("Invalid X-Bot-Id header"))?;
        authorize_bot_access(headers, bot_id)?;
        return Ok(bot_id);
    }

    // Fall back to the default bot when no header is provided so the
    // database app works without an explicit bot context. The fallback is
    // still tenant-scoped and re-authorized: omitting the header must never
    // select a bot outside the caller's workspace (GHSA-9x26-h36h-xr2j).
    let bot_id = resolve_default_bot_id(headers)?;
    authorize_bot_access(headers, bot_id)?;
    Ok(bot_id)
}

/// Workspace branch a caller may address when it does not name a bot.
///
/// Only a verified, non-nil `branch_id` claim scopes the lookup; a missing
/// claim (super admin, legacy token) and the nil branch are global scope — the
/// same rule [`authorize_bot_access`] applies.
fn effective_branch(claimed: Option<uuid::Uuid>) -> Option<uuid::Uuid> {
    match claimed {
        Some(branch) if !branch.is_nil() => Some(branch),
        _ => None,
    }
}

/// Resolves the bot the Database app targets when no `X-Bot-Id` header is sent.
///
/// SECURITY (GHSA-9x26-h36h-xr2j): the previous fallback always returned the
/// platform-wide oldest bot, which belongs to whichever tenant created a bot
/// first — every other workspace could then read and mutate that tenant's
/// database by simply omitting the header. A caller bound to a workspace branch
/// now resolves the oldest bot INSIDE that branch, and the caller re-authorizes
/// the row against the signed claim, so the fallback cannot cross a tenant.
fn resolve_default_bot_id(
    headers: &HeaderMap,
) -> Result<uuid::Uuid, (StatusCode, Json<serde_json::Value>)> {
    #[derive(diesel::QueryableByName)]
    struct BotIdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: uuid::Uuid,
    }

    let branch = effective_branch(botcore::shared::tenant::branch_from_claims(headers));
    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    let row: Option<BotIdRow> = match branch {
        Some(branch) => diesel::sql_query(
            "SELECT id FROM bots WHERE is_active = true AND branch_id = $1 \
             ORDER BY created_at ASC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result(&mut conn)
        .optional(),
        None => {
            diesel::sql_query("SELECT id FROM bots WHERE is_active = true ORDER BY created_at ASC LIMIT 1")
                .get_result(&mut conn)
                .optional()
        }
    }
    .map_err(|e| internal_error(&format!("Default bot lookup failed: {e}")))?;

    match row {
        Some(row) => Ok(row.id),
        None => Err(error_response(
            "No bot database is available in this workspace",
        )),
    }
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
    // global/super-admin scope, same rule as authorize_bot_access).
    if let Some(branch) = botcore::shared::tenant::branch_from_claims(headers) {
        if branch != uuid::Uuid::nil() && branch != project.branch_id {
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
        botcore::project_db::assert_safe_db_name(&db_name)
            .map_err(|e| error_response(&format!("Invalid project database: {e}")))?;
        diesel::sql_query(format!("CREATE DATABASE {db_name}"))
            .execute(&mut conn)
            .map_err(|e| internal_error(&format!("Create project database: {e}")))?;
        log::info!("apps database: created project database {db_name} on demand");
    }
    drop(conn);

    let url = botcore::project_db::database_url_for(&db_name);
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(url);
    diesel::r2d2::Pool::builder()
        .max_size(3)
        .build(manager)
        .map_err(|e| internal_error(&format!("Project database pool: {e}")))
}
/// Process-lifetime cache of the resolved per-bot database URL, so the
/// `bots.database_name` lookup does not run on every schema/table/query
/// request. The resolved name is stable within a process lifetime, so a
/// static cache is safe here.
pub(super) fn bot_db_url_cache() -> &'static std::sync::Mutex<std::collections::HashMap<uuid::Uuid, String>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<uuid::Uuid, String>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}
/// Tenant authorization for a client-supplied bot id (issue #850, following
/// the #734 pattern in botbanking::cashflow::resolve_bot_scope): a caller may
/// only address a bot that belongs to their workspace branch. The caller's
/// branch is resolved exclusively from the server-minted JWT `branch_id`
/// claim — never from client input. Callers without a branch claim
/// (global/super-admin tokens) and the legacy nil branch are unrestricted.
pub(super) fn authorize_bot_access(
    headers: &HeaderMap,
    bot_id: uuid::Uuid,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let caller_branch = match botcore::shared::tenant::branch_from_claims(headers) {
        Some(branch) if branch != uuid::Uuid::nil() => branch,
        _ => return Ok(()),
    };

    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: uuid::Uuid,
    }
    let row: Option<BotRow> = diesel::sql_query(
        "SELECT branch_id FROM bots WHERE id = $1 AND is_active = true",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .get_result(&mut conn)
    .ok();

    match row {
        Some(r) if r.branch_id == caller_branch => Ok(()),
        Some(_) => Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error": "Bot not accessible in this workspace"})),
        )),
        None => Err(error_response("Bot not found or inactive")),
    }
}
pub(super) fn get_bot_pool(
    state: &AppState,
    bot_id: uuid::Uuid,
) -> Result<botcore::shared::utils::DbPool, (StatusCode, Json<serde_json::Value>)> {
    state
        .bot_database_manager
        .get_bot_pool(bot_id)
        .ok_or_else(|| error_response("Bot database not available"))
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
    // Resolve the bot's own database name, derive the `_dev` twin name from
    // it, and open a dedicated pool. Cached per process (same rationale as
    // the resolved-name cache above).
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
        prod_db.clone()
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
        botcore::project_db::assert_safe_db_name(&dev_db)
            .map_err(|e| error_response(&format!("Invalid dev database: {e}")))?;
        diesel::sql_query(format!("CREATE DATABASE {dev_db}"))
            .execute(&mut conn)
            .map_err(|e| internal_error(&format!("Create dev database: {e}")))?;
    }
    drop(conn);

    let base = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/botserver".to_string());
    let url = match base.rfind('/') {
        Some(pos) => format!("{}/{}{}", &base[..pos], dev_db, base[pos..].split('?').nth(1).map(|q| format!("?{q}")).unwrap_or_else(String::new)),
        None => format!("{base}/{dev_db}"),
    };
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(url);
    diesel::r2d2::Pool::builder()
        .max_size(3)
        .build(manager)
        .map_err(|e| internal_error(&format!("Dev database pool: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(default: Option<&str>, pk: bool) -> ColumnDef {
        ColumnDef {
            name: "id".to_string(),
            data_type: Some("UUID".to_string()),
            col_type: None,
            nullable: None,
            not_null: None,
            primary_key: Some(pk),
            default: default.map(str::to_string),
        }
    }

    #[test]
    fn column_default_rejects_injection_payloads() {
        for payload in [
            "'; DROP TABLE users; --",
            "0, x); DROP TABLE users; --",
            "1; --",
            "now(); DELETE FROM users",
        ] {
            assert!(
                column_default(&col(Some(payload), true), "uuid").is_err(),
                "default payload wasn't rejected: {payload}"
            );
        }
    }

    #[test]
    fn column_default_emits_only_allowlisted_fragments() {
        fn clause(column: ColumnDef) -> String {
            match column_default(&column, "uuid") {
                Ok(v) => v,
                Err(_) => panic!("unexpected column_default error"),
            }
        }
        assert_eq!(clause(col(None, true)), " DEFAULT gen_random_uuid()");
        assert_eq!(clause(col(None, false)), "");
        assert_eq!(clause(col(Some("'active'"), false)), " DEFAULT 'active'");
    }

    // GHSA-9x26-h36h-xr2j — the bot fallback used by `/api/database/*` must be
    // tenant-scoped: only a verified, non-nil branch claim restricts it.
    #[test]
    fn effective_branch_scopes_only_a_verified_non_nil_claim() {
        let own = uuid::Uuid::new_v4();
        assert_eq!(effective_branch(None), None);
        assert_eq!(effective_branch(Some(uuid::Uuid::nil())), None);
        assert_eq!(effective_branch(Some(own)), Some(own));
    }

    #[test]
    fn extract_bot_id_rejects_a_malformed_header_before_any_lookup() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "X-Bot-Id",
            axum::http::HeaderValue::from_static("not-a-uuid"),
        );
        match extract_bot_id(&headers) {
            Ok(id) => panic!("a malformed X-Bot-Id must not resolve a bot: {id}"),
            Err((status, body)) => {
                assert_eq!(status, StatusCode::BAD_REQUEST);
                assert_eq!(body.0["error"], "Invalid X-Bot-Id header");
            }
        }
    }
}
