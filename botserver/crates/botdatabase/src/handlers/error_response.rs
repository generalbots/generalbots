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
/// Only an explicit nil scope is global (platform admin); every other caller
/// must resolve to its own branch. Callers resolve the request scope first
/// (JWTs and opaque `gb_*` sessions alike) and reject an unaffiliated session
/// before reaching this helper, so a missing scope never silently becomes
/// global access (GHSA-32c7-r3gr-p2wq).
fn effective_branch(claimed: Option<uuid::Uuid>) -> Option<uuid::Uuid> {
    match claimed {
        Some(branch) if !branch.is_nil() => Some(branch),
        _ => None,
    }
}

/// Decides the bot lookup scope from the resolved request scope.
///
/// `Err` is an unaffiliated session with no workspace and no explicit
/// platform-admin claim — it fails closed instead of selecting the
/// platform-wide oldest bot. `Ok(None)` is the explicit nil claim (platform
/// admin), which keeps its global scope; `Ok(Some(branch))` is tenant-scoped.
fn default_bot_scope(
    resolved: Option<uuid::Uuid>,
) -> Result<Option<uuid::Uuid>, (StatusCode, Json<serde_json::Value>)> {
    match resolved {
        Some(branch) => Ok(effective_branch(Some(branch))),
        None => Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error": "No workspace scope for this session"})),
        )),
    }
}

/// Resolves the bot the Database app targets when no `X-Bot-Id` header is sent.
///
/// SECURITY (GHSA-9x26-h36h-xr2j): the previous fallback always returned the
/// platform-wide oldest bot, which belongs to whichever tenant created a bot
/// first — every other workspace could then read and mutate that tenant's
/// database by simply omitting the header. A caller bound to a workspace branch
/// now resolves the oldest bot INSIDE that branch, and the caller re-authorizes
/// the row against the resolved request scope, so the fallback cannot cross a
/// tenant. An unaffiliated session is refused rather than treated as global
/// (GHSA-32c7-r3gr-p2wq).
fn resolve_default_bot_id(
    headers: &HeaderMap,
) -> Result<uuid::Uuid, (StatusCode, Json<serde_json::Value>)> {
    #[derive(diesel::QueryableByName)]
    struct BotIdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: uuid::Uuid,
    }

    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    // GHSA-32c7-r3gr-p2wq: `branch_from_request` covers opaque `gb_*`
    // sessions (session-cache org) as well as verified JWT claims. Only an
    // explicit nil claim is global; a session with no resolved scope is
    // refused instead of falling back to the platform-wide oldest bot.
    let branch = default_bot_scope(botcore::shared::tenant::branch_from_request(
        headers, &mut conn,
    ))?;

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
/// branch is resolved from the verified JWT `branch_id` claim or, for an
/// opaque `gb_*` suite session, from the session cache — never from client
/// input. Only an explicit nil claim (platform admin) is global; a session
/// with no resolved workspace fails closed (GHSA-32c7-r3gr-p2wq).
pub(super) fn authorize_bot_access(
    headers: &HeaderMap,
    bot_id: uuid::Uuid,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let pool = db::pool().map_err(|(code, msg)| (code, Json(serde_json::json!({"error": msg}))))?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(&format!("Main DB connection error: {e}")))?;

    // GHSA-32c7-r3gr-p2wq: opaque gb_* sessions carry no JWT claims. Resolve
    // their branch from the session cache instead of treating 'no claim' as
    // global access; only an explicit nil claim (platform admin) is global.
    let caller_branch = match default_bot_scope(
        botcore::shared::tenant::branch_from_request(headers, &mut conn),
    )? {
        Some(branch) => branch,
        None => return Ok(()),
    };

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
    // tenant-scoped: only a non-nil resolved scope selects a branch, and the
    // explicit nil scope keeps the global (platform-admin) lookup.
    #[test]
    fn effective_branch_scopes_only_a_non_nil_scope() {
        let own = uuid::Uuid::new_v4();
        assert_eq!(effective_branch(None), None);
        assert_eq!(effective_branch(Some(uuid::Uuid::nil())), None);
        assert_eq!(effective_branch(Some(own)), Some(own));
    }

    // GHSA-32c7-r3gr-p2wq — an opaque session with no resolvable workspace
    // must fail closed; only an explicit nil claim stays global.
    #[test]
    fn default_bot_scope_fails_closed_without_a_resolved_scope() {
        let own = uuid::Uuid::new_v4();
        assert!(default_bot_scope(None).is_err(), "no scope must be refused");
        match default_bot_scope(Some(uuid::Uuid::nil())) {
            Ok(scope) => assert!(scope.is_none(), "nil claim keeps global scope"),
            Err(_) => panic!("an explicit nil claim must keep the global scope"),
        }
        match default_bot_scope(Some(own)) {
            Ok(scope) => assert_eq!(scope, Some(own)),
            Err(_) => panic!("a resolved branch must stay tenant-scoped"),
        }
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
