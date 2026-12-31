use botcore::shared::schema::rbac_groups;
use botcore::shared::schema::rbac_user_groups;
use botcore::shared::utils::DbPool;
use botsecurity::rbac_middleware::is_admin_group_name;
use diesel::prelude::*;
use log::{debug, info};
use uuid::Uuid;

pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_USER: &str = "user";

/// Derives a stable UUID from a raw user identifier.
///
/// Zitadel/OIDC numeric user_ids (e.g. `380726576955786242`) are not valid
/// UUIDs; mapping them through `UUIDv5(zitadel:{id})` produces a deterministic
/// UUID so RBAC group membership survives across sessions and channels.
pub fn derive_stable_user_uuid(user_id: &str) -> Uuid {
    match Uuid::parse_str(user_id) {
        Ok(uuid) => uuid,
        Err(_) => Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("zitadel:{user_id}").as_bytes(),
        ),
    }
}

/// Stable identity for an anonymous chat socket.
///
/// The id is derived from the session UUID the client already holds, so a
/// reconnect keeps the same guest identity without trusting a caller-supplied
/// `user_id` (GHSA-qggc). It namespaces away from real ids: no account or group
/// is ever keyed by this value.
pub fn guest_session_uuid(session_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("guest-session:{session_id}").as_bytes(),
    )
}

pub fn resolve_user_role(pool: &DbPool, user_id: Uuid) -> String {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            debug!("resolve_user_role: DB pool error for user {user_id}: {e}");
            return ROLE_USER.to_string();
        }
    };

    // The login resolver and the directory authorization helpers treat the
    // canonical `users.is_admin` flag as an administrator. Honour the same flag
    // here so `/api/auth` does not report `user` for an account whose login
    // session carries `roles: ["admin"]`.
    #[derive(diesel::QueryableByName)]
    struct AdminFlag {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_admin: bool,
    }
    let flag_admin = diesel::sql_query(
        "SELECT COALESCE(is_admin, FALSE) AS is_admin \
         FROM users WHERE id = $1 AND COALESCE(is_active, TRUE) = TRUE LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<AdminFlag>(&mut conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.is_admin)
    .unwrap_or(false);
    if flag_admin {
        debug!("resolve_user_role: user {user_id} is admin via users.is_admin");
        return ROLE_ADMIN.to_string();
    }

    let group_ids: Vec<Uuid> = rbac_user_groups::table
        .filter(rbac_user_groups::user_id.eq(user_id))
        .select(rbac_user_groups::group_id)
        .load::<Uuid>(&mut conn)
        .unwrap_or(Default::default());

    if group_ids.is_empty() {
        debug!("resolve_user_role: user {user_id} has no groups, role=user");
        return ROLE_USER.to_string();
    }

    let group_names: Vec<String> = rbac_groups::table
        .filter(rbac_groups::id.eq_any(&group_ids))
        .filter(rbac_groups::is_active.eq(true))
        .select(rbac_groups::name)
        .load::<String>(&mut conn)
        .unwrap_or(Default::default());

    for name in &group_names {
        if is_admin_group_name(name) {
            debug!("resolve_user_role: user {user_id} is admin via group '{name}'");
            return ROLE_ADMIN.to_string();
        }
    }

    // #3154 — a group mapped to Admin in the directory group → role map is
    // mirrored into `rbac_group_roles` (SCIM writes `global_admin`). The name
    // heuristic above cannot see that mapping, so honour the explicit link
    // before answering `user`.
    if !group_ids.is_empty() {
        #[derive(diesel::QueryableByName)]
        struct MappedAdminGroup {
            #[diesel(sql_type = diesel::sql_types::Text)]
            name: String,
        }
        let admin_roles: Vec<String> = vec![
            "global_admin".to_string(),
            "admin".to_string(),
            "administrator".to_string(),
            "super_admin".to_string(),
            "superadmin".to_string(),
        ];
        let mapped: Vec<MappedAdminGroup> = diesel::sql_query(
            "SELECT g.name FROM rbac_groups g \
             JOIN rbac_group_roles gr ON gr.group_id = g.id \
             JOIN rbac_roles r ON r.id = gr.role_id \
             WHERE g.id = ANY($1) AND g.is_active = TRUE \
               AND lower(btrim(r.name)) = ANY($2)",
        )
        .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(group_ids)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(admin_roles)
        .load::<MappedAdminGroup>(&mut conn)
        .unwrap_or_default();
        if let Some(group) = mapped.first() {
            info!(
                "resolve_user_role: user {user_id} is admin via mapped group '{}'",
                group.name
            );
            return ROLE_ADMIN.to_string();
        }
    }

    debug!("resolve_user_role: user {user_id} groups={group_names:?}, role=user");
    ROLE_USER.to_string()
}

/// Resolves the role a caller may claim **inside one bot's tenant**.
///
/// SECURITY (GHSA-x7gf-79ph-f85m): the global resolver returns `admin` for any
/// admin-named RBAC group, which also holds plain org admins. A public bot in
/// another tenant used to hand that role straight to `start.bas`, letting an
/// admin of tenant A run role-gated `USE TOOL`/TOOL_EXEC in tenant B. A caller
/// is `admin` here only when they are a platform admin (member of the root
/// org) or an owner/admin of the target bot's own organisation.
pub fn resolve_user_role_for_bot(
    pool: &DbPool,
    user_id: Uuid,
    bot_id: Uuid,
    session_org: Option<Uuid>,
) -> String {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            debug!("resolve_user_role_for_bot: DB pool error for user {user_id}: {e}");
            return ROLE_USER.to_string();
        }
    };
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let target_org: Option<Uuid> = session_org.or_else(|| {
        diesel::sql_query("SELECT org_id AS id FROM bots WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .get_result::<IdRow>(&mut conn)
            .ok()
            .map(|row| row.id)
    });
    let root_org: Option<Uuid> = diesel::sql_query(
        "SELECT org_id AS id FROM organizations WHERE slug = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>("default")
    .get_result::<IdRow>(&mut conn)
    .ok()
    .map(|row| row.id);

    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let is_org_member = |conn: &mut diesel::PgConnection, org: Uuid| -> bool {
        diesel::sql_query(
            "SELECT COUNT(*) AS count FROM user_organizations \
             WHERE user_id = $1 AND org_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .get_result::<CountRow>(conn)
        .map(|row| row.count > 0)
        .unwrap_or(false)
    };
    let is_tenant_admin = |conn: &mut diesel::PgConnection, org: Uuid| -> bool {
        diesel::sql_query(
            "SELECT COUNT(*) AS count FROM user_organizations \
             WHERE user_id = $1 AND org_id = $2 \
               AND lower(role) IN ('owner', 'admin')",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .get_result::<CountRow>(conn)
        .map(|row| row.count > 0)
        .unwrap_or(false)
    };

    // Platform admin: any membership in the reserved root organisation
    // (`slug = 'default'`), matching `platform_admin::is_platform_admin`.
    if let Some(root) = root_org {
        if is_org_member(&mut conn, root) {
            return ROLE_ADMIN.to_string();
        }
    }
    if let Some(org) = target_org {
        if is_tenant_admin(&mut conn, org) {
            return ROLE_ADMIN.to_string();
        }
    }
    debug!("resolve_user_role_for_bot: user {user_id} is not admin of bot {bot_id}'s organisation");
    ROLE_USER.to_string()
}

/// Resolves the effective role for an authenticated user, falling back to the
/// canonical `users` row matched by email when the supplied (derived) user_id
/// has no group memberships.
///
/// Background: cloud JWTs carry numeric Zitadel `sub` claims that are mapped
/// to a deterministic UUIDv5. Older deployments created the `users` row (and
/// its `rbac_user_groups` memberships) under a *different* derivation, so the
/// derived id finds no groups and every role-gated endpoint 403s even for
/// real admins. Matching the canonical row by email keeps role resolution
/// robust to identity-id derivation drift.
pub fn resolve_user_role_with_email(pool: &DbPool, user_id: Uuid, email: Option<&str>) -> String {
    if resolve_user_role(pool, user_id) == ROLE_ADMIN {
        return ROLE_ADMIN.to_string();
    }
    let email = match email {
        Some(e) if !e.is_empty() => e,
        _ => return ROLE_USER.to_string(),
    };
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            debug!("resolve_user_role_with_email: DB pool error: {e}");
            return ROLE_USER.to_string();
        }
    };
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let canonical: Option<IdRow> = match diesel::sql_query(
        "SELECT id FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .get_result(&mut conn)
    {
        Ok(v) => Some(v),
        Err(e) => {
            log::debug!("canonical user lookup failed: {e}");
            None
        }
    };
    match canonical {
        Some(row) if row.id != user_id => resolve_user_role(pool, row.id),
        _ => ROLE_USER.to_string(),
    }
}

/// #2671 — code-level baseline of the default-deny admin matrix. The
/// state-changing billing/store/voucher/organization/product surfaces used to
/// rely on the coarse bearer check only, so the LLM api-command catalog could
/// propose and execute them for ordinary users. The same prefixes are seeded
/// in migration `6.9.4-rbac-billing-store` and enforced by the HTTP middleware
/// route table (`rbac_middleware::routes_user::rest_routes`); this constant
/// keeps the catalog gate effective even when a deployment has not applied the
/// DB row. Keep all three in sync. Reads (GET) are deliberately absent.
const DEFAULT_DENY_ADMIN_ROUTES: &[(&str, &str)] = &[
    ("POST", "/api/billing"),
    ("PUT", "/api/billing"),
    ("DELETE", "/api/billing"),
    ("POST", "/api/products"),
    ("PUT", "/api/products"),
    ("DELETE", "/api/products"),
    ("POST", "/api/cloud/store"),
    ("POST", "/api/cloud/vouchers"),
    ("PUT", "/api/cloud/vouchers"),
    ("DELETE", "/api/cloud/vouchers"),
    ("POST", "/api/cloud/organizations"),
    ("PUT", "/api/cloud/organizations"),
    ("DELETE", "/api/cloud/organizations"),
    ("POST", "/api/ui/billing"),
    ("PUT", "/api/ui/billing"),
    // #3171 — the generic SQL runner and the schema-shaping endpoints run
    // arbitrary SQL/DDL against the workspace database; the HTTP middleware
    // route table also lists them as administrator-only. The prefix keeps the
    // LLM `api.exec`/catalog gate effective even when the deployment has not
    // applied a DB matrix row. Reads (GET schema/grid/export) stay open.
    ("POST", "/api/database/query"),
    ("POST", "/api/database/fixture"),
    ("POST", "/api/database/saved-queries"),
    ("PUT", "/api/database/saved-queries"),
    ("DELETE", "/api/database/saved-queries"),
    ("POST", "/api/database/table"),
    ("PUT", "/api/database/table"),
    ("DELETE", "/api/database/table"),
];

/// Whether a (method, path) endpoint is denied to non-admin users, per the
/// `rbac_api_permissions` matrix plus the code-level baseline above. Admins are
/// never denied.
pub fn is_admin_only_endpoint(pool: &DbPool, user_id: Uuid, method: &str, path: &str) -> bool {
    let role = resolve_user_role(pool, user_id);
    if role == ROLE_ADMIN {
        return false;
    }
    let routes = admin_only_routes(pool);
    admin_only_for_role(&routes, &role, method, path)
}

/// One `rbac_api_permissions` admin row: the HTTP method (`*` = every verb) and
/// the path prefix it gates.
pub type AdminRoute = (String, String);

/// Every `rbac_api_permissions` admin row, read once (#3104).
///
/// A caller that classifies many routes — the `commands.list` catalog answers up
/// to forty rows per call — feeds this result to [`admin_only_for_role`] per row
/// instead of issuing one query per route. `Err` is the fail-closed case.
pub fn admin_only_routes(pool: &DbPool) -> Result<Vec<AdminRoute>, String> {
    let mut conn = pool.get().map_err(|e| format!("pool error: {e}"))?;
    diesel::sql_query(
        "SELECT method, path_pattern FROM rbac_api_permissions WHERE group_name = 'admin'",
    )
    .load::<PatternRow>(&mut conn)
    .map(|rows| {
        rows.into_iter()
            .map(|r| (r.method, r.path_pattern))
            .collect::<Vec<AdminRoute>>()
    })
    .map_err(|e| e.to_string())
}

/// Pure decision table combining the DB matrix rows with the code-level
/// baseline. `Err` is the fail-closed case: a matrix lookup that could not be
/// completed denies non-admins instead of silently disabling the gate (#2632).
/// Admins are never denied (#2671).
pub(crate) fn admin_only_for_role(
    routes: &Result<Vec<AdminRoute>, String>,
    role: &str,
    method: &str,
    path: &str,
) -> bool {
    if role == ROLE_ADMIN {
        return false;
    }
    let from_matrix = match routes {
        Ok(rows) => rows.iter().any(|(row_method, pattern)| {
            (row_method == "*" || row_method.eq_ignore_ascii_case(method))
                && path.starts_with(pattern.trim_end_matches('%'))
        }),
        Err(e) => {
            log::error!("is_admin_only_endpoint: query error, denying: {e}");
            return true;
        }
    };
    from_matrix || static_admin_only_route(method, path)
}

/// Matches the code-level default-deny baseline for a (method, path) pair.
fn static_admin_only_route(method: &str, path: &str) -> bool {
    DEFAULT_DENY_ADMIN_ROUTES
        .iter()
        .any(|(m, base)| m.eq_ignore_ascii_case(method) && path.starts_with(base))
}

#[derive(diesel::QueryableByName)]
struct PatternRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    method: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    path_pattern: String,
}

#[cfg(test)]
mod tests {
    use super::{
        admin_only_for_role, static_admin_only_route, DEFAULT_DENY_ADMIN_ROUTES, ROLE_ADMIN,
        ROLE_USER,
    };

    #[test]
    fn matrix_lookup_failure_denies() {
        assert!(admin_only_for_role(
            &Err("pool closed".to_string()),
            ROLE_USER,
            "POST",
            "/api/admin/x"
        ));
    }

    #[test]
    fn empty_matrix_allows_non_admin_routes() {
        assert!(!admin_only_for_role(
            &Ok(Vec::new()),
            ROLE_USER,
            "GET",
            "/api/chat/messages"
        ));
    }

    #[test]
    fn matching_prefix_denies() {
        let routes = Ok(vec![("*".to_string(), "/api/billing%".to_string())]);
        assert!(admin_only_for_role(
            &routes,
            ROLE_USER,
            "POST",
            "/api/billing/invoices"
        ));
        assert!(!admin_only_for_role(
            &routes,
            ROLE_USER,
            "POST",
            "/api/chat/messages"
        ));
    }

    /// #3104 — the matrix row names a verb: a POST-only gate must not hide the
    /// GET route from the same prefix in the catalog.
    #[test]
    fn a_method_specific_row_gates_only_its_verb() {
        let routes = Ok(vec![("POST".to_string(), "/api/reports%".to_string())]);
        assert!(admin_only_for_role(
            &routes,
            ROLE_USER,
            "POST",
            "/api/reports/run"
        ));
        assert!(!admin_only_for_role(
            &routes,
            ROLE_USER,
            "GET",
            "/api/reports"
        ));
    }

    /// #2671 — every state-changing billing/store/voucher/organization/product
    /// prefix is denied for a non-admin even with an empty DB matrix, and stays
    /// allowed for an admin. This is the code-level mirror of migration 6.9.4.
    #[test]
    fn default_deny_prefixes_cover_both_roles() {
        const CASES: &[(&str, &str)] = &[
            ("POST", "/api/billing/invoices"),
            ("PUT", "/api/billing/invoices/abc/void"),
            ("DELETE", "/api/billing/invoices/abc"),
            ("POST", "/api/billing/payments"),
            ("POST", "/api/products/items"),
            ("PUT", "/api/products/items/abc"),
            ("DELETE", "/api/products/items/abc"),
            ("POST", "/api/cloud/store/purchase"),
            ("POST", "/api/cloud/vouchers"),
            ("PUT", "/api/cloud/vouchers/redeem"),
            ("DELETE", "/api/cloud/vouchers/redeem"),
            ("POST", "/api/cloud/organizations"),
            ("PUT", "/api/cloud/organizations/org/branches/b"),
            (
                "DELETE",
                "/api/cloud/organizations/org/workspaces/w/resources/r",
            ),
            ("POST", "/api/ui/billing/subscription/upgrade"),
            ("PUT", "/api/ui/billing/subscription/cancel"),
            // #3171 — SQL execution and schema DDL are administrator-only.
            ("POST", "/api/database/query"),
            ("POST", "/api/database/fixture"),
            ("POST", "/api/database/saved-queries"),
            ("PUT", "/api/database/saved-queries"),
            ("DELETE", "/api/database/saved-queries"),
            ("POST", "/api/database/table"),
            ("PUT", "/api/database/table/users"),
            ("DELETE", "/api/database/table/users"),
            ("POST", "/api/database/table/users/column"),
            ("POST", "/api/database/table/users/rows/batch-delete"),
        ];
        for (method, path) in CASES {
            assert!(
                admin_only_for_role(&Ok(Vec::new()), ROLE_USER, method, path),
                "{method} {path} must be denied for a non-admin user"
            );
            assert!(
                !admin_only_for_role(&Ok(Vec::new()), ROLE_ADMIN, method, path),
                "{method} {path} must stay allowed for an admin"
            );
        }
    }

    /// The baseline must stay write-only: reads and unrelated surfaces remain
    /// reachable by tenant users.
    #[test]
    fn baseline_keeps_reads_and_unrelated_writes_open() {
        for path in [
            "/api/billing/invoices",
            "/api/products/items",
            "/api/cloud/store",
        ] {
            assert!(
                !static_admin_only_route("GET", path),
                "GET {path} must stay readable for tenant users"
            );
        }
        assert!(!static_admin_only_route("POST", "/api/chat/messages"));
        // #3171 — database reads stay reachable; only SQL execution / DDL is
        // administrator-only.
        assert!(!static_admin_only_route("GET", "/api/database/schema"));
        assert!(!static_admin_only_route(
            "GET",
            "/api/database/table/users/data"
        ));
        assert!(!admin_only_for_role(
            &Ok(Vec::new()),
            ROLE_USER,
            "GET",
            "/api/billing/invoices"
        ));
    }

    /// Guard the matrix itself: only POST/PUT/DELETE prefixes under /api/ may
    /// be added, so a future edit cannot accidentally lock out read traffic.
    #[test]
    fn baseline_is_write_only_api_prefixes() {
        for (method, base) in DEFAULT_DENY_ADMIN_ROUTES {
            assert!(
                matches!(*method, "POST" | "PUT" | "DELETE"),
                "{method} {base} is not a state-changing method"
            );
            assert!(base.starts_with("/api/"), "{base} is not an API prefix");
        }
    }
}
