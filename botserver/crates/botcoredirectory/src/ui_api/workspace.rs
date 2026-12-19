//! The desktop directory consumes JSON. The existing /list handlers return
//! HTMX rows and must keep their wire contract for older clients.
use super::*;
use crate::group_authz::{load_user_org_ids, resolve_caller};
use axum::extract::{Extension, Query};
use botsecurity::auth::AuthenticatedUser;
use diesel::sql_types::{BigInt, Bool, Jsonb, Text, Uuid as SqlUuid};

type Error = (StatusCode, String);

pub(crate) fn organization(
    conn: &mut diesel::PgConnection,
    user: &AuthenticatedUser,
) -> Result<Uuid, Error> {
    let caller = resolve_caller(conn, user);
    let denied = || (StatusCode::FORBIDDEN, "Directory administrator required".into());
    if !user.is_authenticated() || !caller.is_admin {
        return Err(denied());
    }
    let org = match (user.organization_id, caller.org_ids.as_slice()) {
        (Some(org), _) => org,
        (None, [org]) => *org,
        _ => return Err(denied()),
    };
    // An absent organization cannot turn an ordinary admin into a platform admin.
    if org.is_nil() && !user.is_super_admin() {
        return Err(denied());
    }
    Ok(org)
}

pub(crate) fn check_user(
    conn: &mut diesel::PgConnection,
    user: &AuthenticatedUser,
    id: Uuid,
) -> Result<(), Error> {
    let org = organization(conn, user)?;
    let target_orgs = load_user_org_ids(conn, id);
    if org.is_nil() || (!target_orgs.is_empty() && target_orgs.iter().all(|candidate| *candidate == org)) {
        return Ok(());
    }
    Err((StatusCode::FORBIDDEN, "User outside this organization".into()))
}

#[derive(Deserialize)]
pub(super) struct Page {
    q: Option<String>,
    page: Option<u32>,
    role: Option<String>,
    status: Option<String>,
    group: Option<Uuid>,
}

#[derive(diesel::QueryableByName)]
struct Results {
    #[diesel(sql_type = BigInt)]
    total: i64,
    #[diesel(sql_type = Jsonb)]
    rows: serde_json::Value,
}

const USERS: &str = "
WITH matching AS (
    SELECT id, username, email, is_active, is_admin
    FROM users u
    WHERE ($1 OR EXISTS (SELECT 1 FROM user_organizations o
        WHERE o.user_id = u.id AND o.org_id = $2))
      AND (strpos(lower(username),lower($3)) > 0 OR strpos(lower(email),lower($3)) > 0)
      AND ($5 IS NULL OR u.is_active = $5)
      AND ($6 IS NULL OR u.is_admin = $6)
      AND ($7 IS NULL OR EXISTS (SELECT 1 FROM rbac_user_groups m
        WHERE m.group_id = $7 AND m.user_id = u.id))
)
SELECT (SELECT count(*) FROM matching) AS total,
       COALESCE(jsonb_agg(to_jsonb(p) ORDER BY lower(p.username), p.id),'[]'::jsonb) AS rows
FROM (SELECT * FROM matching ORDER BY lower(username), id LIMIT 25 OFFSET $4) p";

// RBAC groups have no org_id. Show groups with a creator or member in the
// current organization. Count only members visible in the current scope.
const GROUPS: &str = "
WITH eligible AS (
    SELECT DISTINCT user_id FROM user_organizations WHERE org_id = $2
), matching AS (
    SELECT g.id, g.name, g.display_name, g.description, g.is_active,
           count(DISTINCT m.user_id) AS member_count
    FROM rbac_groups g LEFT JOIN rbac_user_groups m ON m.group_id = g.id
      AND ($1 OR m.user_id IN (SELECT user_id FROM eligible))
    WHERE ($1 OR g.created_by IN (SELECT user_id FROM eligible)
        OR g.created_by = $5 OR m.user_id IS NOT NULL)
      AND strpos(lower(concat_ws(' ',g.name,g.display_name,g.description)),lower($3)) > 0
    GROUP BY g.id
)
SELECT (SELECT count(*) FROM matching) AS total,
       COALESCE(jsonb_agg(to_jsonb(p) ORDER BY lower(p.name), p.id),'[]'::jsonb) AS rows
FROM (SELECT * FROM matching ORDER BY lower(name), id LIMIT 25 OFFSET $4) p";

pub(super) async fn list(
    State(state): State<Arc<DirectoryApiState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(kind): Path<String>,
    Query(query): Query<Page>,
) -> Result<Json<serde_json::Value>, Error> {
    let mut conn = get_conn(&state)
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Directory unavailable".into()))?;
    let org = organization(&mut conn, &user)?;
    let page = query.page.unwrap_or(1).max(1);
    let offset = i64::from(page - 1) * 25;
    let search = query.q.as_deref().unwrap_or("").trim();
    let sql = match kind.as_str() {
        "users" => USERS,
        "groups" => GROUPS,
        _ => return Err((StatusCode::NOT_FOUND, "Unknown collection".into())),
    };
    let query_base = diesel::sql_query(sql)
        .bind::<Bool, _>(org.is_nil())
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(search)
        .bind::<BigInt, _>(offset);
    let result = if kind == "users" {
        use diesel::sql_types::Nullable;
        query_base
            .bind::<Nullable<Bool>, _>(query.status.map(|s| s == "active"))
            .bind::<Nullable<Bool>, _>(query.role.map(|r| r == "admin"))
            .bind::<Nullable<SqlUuid>, _>(query.group)
            .get_result::<Results>(&mut conn)
    } else {
        query_base.bind::<SqlUuid, _>(user.user_id).get_result::<Results>(&mut conn)
    }
    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Directory query failed".to_string()))?;
    Ok(Json(serde_json::json!({
        "rows":result.rows, "total":result.total, "page":page, "per_page":25
    })))
}
