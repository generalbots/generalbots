use super::*;

impl AutoTaskRow {
    pub(super) fn into_json(self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "bot_id": self.bot_id,
            "title": self.title,
            "intent": self.intent,
            "status": self.status,
            "script_path": self.basic_program,
            "created_at": self.created_at.to_rfc3339(),
            "updated_at": self.updated_at.to_rfc3339(),
        })
    }
}

use axum::http::{HeaderMap, StatusCode};
use botcore::shared::tenant;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

struct Scope {
    bot: Uuid,
    branch: Uuid,
    actor: Uuid,
    manage: bool,
}

fn scope(conn: &mut PgConnection, user: &AuthenticatedUser, headers: &HeaderMap,
         query: &crate::api::ListTasksQuery) -> Result<Scope, StatusCode> {
    let actor = user.user_id;
    let org = tenant::org_from_request(headers).filter(|v| !v.is_nil()).ok_or(StatusCode::FORBIDDEN)?;
    if actor.is_nil() || user.organization_id.is_some_and(|id| !id.is_nil() && id != org) {
        return Err(StatusCode::FORBIDDEN);
    }
    let branch = tenant::branch_from_request(headers, conn)
        .filter(|v| !v.is_nil()).ok_or(StatusCode::FORBIDDEN)?;
    let requested = query.bot_id.as_deref().map(Uuid::parse_str).transpose()
        .map_err(|_| StatusCode::BAD_REQUEST)?.or(user.current_bot_id.filter(|v| !v.is_nil()));
    #[derive(diesel::QueryableByName)]
    struct Binding {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        manage: bool,
    }
    let rows = sql_query(
        "SELECT DISTINCT b.id, lower(m.role) IN ('admin','owner') AS manage \
         FROM bots b JOIN branches br ON br.id=b.branch_id AND br.org_id=b.org_id \
         JOIN user_organizations m ON m.org_id=b.org_id \
         WHERE b.org_id=$1 AND b.branch_id=$2 AND br.is_active AND m.user_id=$3 \
           AND ($5 OR NOT EXISTS (SELECT 1 FROM branches other \
                WHERE other.org_id=b.org_id AND other.is_active AND other.id<>br.id)) \
           AND (b.id=$4 OR ($4 IS NULL AND b.is_default_for_branch)) LIMIT 2")
        .bind::<DieselUuid, _>(org).bind::<DieselUuid, _>(branch)
        .bind::<DieselUuid, _>(actor).bind::<NullableSql<DieselUuid>, _>(requested)
        .bind::<diesel::sql_types::Bool, _>(tenant::branch_from_claims(headers).is_some())
        .load::<Binding>(conn).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let [binding] = rows.as_slice() else { return Err(StatusCode::FORBIDDEN) };
    Ok(Scope { bot: binding.id, branch, actor, manage: binding.manage || user.is_admin() })
}

async fn scoped<T: Send + 'static>(
    api: Arc<AutoTaskApi>, user: AuthenticatedUser, headers: HeaderMap,
    query: crate::api::ListTasksQuery,
    work: impl FnOnce(&mut PgConnection, Scope) -> Result<T, StatusCode> + Send + 'static,
) -> Result<Json<T>, StatusCode> {
    let pool = api.state().db_pool().clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let binding = scope(&mut conn, &user, &headers, &query)?;
        work(&mut conn, binding).map(Json)
    }).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

pub async fn list_tasks(
    State(api): State<Arc<AutoTaskApi>>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<crate::api::ListTasksQuery>,
) -> Result<Json<Vec<serde_json::Value>>, StatusCode> {
    scoped(api, user, headers, query, |conn, scope| {
        #[derive(diesel::QueryableByName)]
        struct ListRow {
            #[diesel(embed)]
            item: AutoTaskRow,
            #[diesel(sql_type = diesel::sql_types::Bool)]
            awaiting: bool,
        }
        let rows = sql_query(
            "SELECT id, bot_id, title, intent, status, basic_program, created_at, updated_at, \
                EXISTS (SELECT 1 FROM task_approvals p WHERE p.task_id=a.id AND p.bot_id=a.bot_id \
                    AND p.status='pending' AND (p.expires_at IS NULL OR p.expires_at>NOW())) AS awaiting \
             FROM auto_tasks a WHERE bot_id=$1 AND branch_id=$2 ORDER BY created_at DESC, id LIMIT 100")
            .bind::<DieselUuid, _>(scope.bot).bind::<DieselUuid, _>(scope.branch)
            .load::<ListRow>(conn).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(rows.into_iter().map(|row| {
            let can_approve = scope.manage && row.awaiting && row.item.status == "waiting_approval";
            let mut value = row.item.into_json();
            value["can_approve"] = can_approve.into();
            value["can_manage"] = scope.manage.into();
            value
        }).collect())
    }).await
}

/// Create a persisted AutoTask draft with a pending manual approval. This path
/// intentionally performs no classification, compilation, Drive write or VM
/// operation; approval is the only transition toward readiness.
pub async fn create_review_task(
    State(api): State<Arc<AutoTaskApi>>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<crate::api::ListTasksQuery>,
    Json(request): Json<crate::api::CreateReviewTaskRequest>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let intent = request.intent.trim().to_string();
    if intent.is_empty() || intent.len() > 20_000 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let title = request.title.unwrap_or_else(|| intent.clone()).trim().to_string();
    if title.is_empty() || title.chars().count() > 500 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let pool = api.state().db_pool().clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let binding = scope(&mut conn, &user, &headers, &query)?;
        let created = conn.transaction::<_, diesel::result::Error, _>(|conn| {
            let task_id: Uuid = sql_query(
                "INSERT INTO auto_tasks \
                 (bot_id, branch_id, title, intent, status, execution_mode, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, 'waiting_approval', 'manual', NOW(), NOW()) RETURNING id",
            )
            .bind::<DieselUuid, _>(binding.bot)
            .bind::<DieselUuid, _>(binding.branch)
            .bind::<Text, _>(&title)
            .bind::<Text, _>(&intent)
            .get_result::<TaskIdRow>(conn)?
            .id;
            sql_query(
                "INSERT INTO task_approvals \
                 (bot_id, task_id, action_type, action_description, risk_level, status, created_at) \
                 VALUES ($1, $2, 'manual_review', $3, 'low', 'pending', NOW())",
            )
            .bind::<DieselUuid, _>(binding.bot)
            .bind::<DieselUuid, _>(task_id)
            .bind::<Text, _>(&intent)
            .execute(conn)?;
            Ok(task_id)
        }).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(Json(serde_json::json!({
            "success": true,
            "task": { "id": created, "bot_id": binding.bot, "title": title,
                      "intent": intent, "status": "waiting_approval", "script_path": null }
        })))
    }).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

pub async fn get_stats(
    State(api): State<Arc<AutoTaskApi>>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<crate::api::ListTasksQuery>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    #[derive(diesel::QueryableByName, serde::Serialize)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        total: i64,
        #[diesel(sql_type = BigInt)]
        running: i64,
        #[diesel(sql_type = BigInt)]
        pending: i64,
        #[diesel(sql_type = BigInt)]
        completed: i64,
        #[diesel(sql_type = BigInt)]
        failed: i64,
        #[diesel(sql_type = BigInt)]
        pending_approval: i64,
        #[diesel(sql_type = BigInt)]
        pending_decision: i64,
        #[diesel(sql_type = BigInt)]
        cancelled: i64,
    }
    scoped(api, user, headers, query, |conn, scope| {
        let counts = sql_query(
            "SELECT COUNT(*) AS total, \
             COUNT(*) FILTER (WHERE status='running') AS running, \
             COUNT(*) FILTER (WHERE status IN ('pending','ready','paused')) AS pending, \
             COUNT(*) FILTER (WHERE status='completed') AS completed, \
             COUNT(*) FILTER (WHERE status='failed') AS failed, \
             COUNT(*) FILTER (WHERE status='cancelled') AS cancelled, \
             COUNT(*) FILTER (WHERE status='waiting_approval') AS pending_approval, \
             COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM task_decisions d \
                WHERE d.task_id=a.id AND d.bot_id=a.bot_id AND d.status='pending') \
                AND a.status NOT IN ('completed','failed','cancelled')) AS pending_decision \
             FROM auto_tasks a WHERE bot_id=$1 AND branch_id=$2")
            .bind::<DieselUuid, _>(scope.bot).bind::<DieselUuid, _>(scope.branch)
            .get_result::<CountRow>(conn).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(serde_json::json!(counts))
    }).await
}

fn transition(conn: &mut PgConnection, scope: Scope, id: Uuid, approve: bool)
    -> Result<TaskActionResponse, StatusCode> {
    if !scope.manage { return Err(StatusCode::FORBIDDEN); }
    let changed = conn.transaction::<_, diesel::result::Error, _>(|conn| {
        let changed = sql_query(
            "UPDATE auto_tasks SET status=$4, updated_at=NOW() \
             WHERE id=$1 AND bot_id=$2 AND branch_id=$3 AND \
             (($4='ready' AND status='waiting_approval' AND EXISTS ( \
                SELECT 1 FROM task_approvals p WHERE p.task_id=$1 AND p.bot_id=$2 \
                AND p.status='pending' AND (p.expires_at IS NULL OR p.expires_at>NOW()))) OR \
              ($4='cancelled' AND status IN ('waiting_approval','pending','ready','running','paused')))")
            .bind::<DieselUuid, _>(id).bind::<DieselUuid, _>(scope.bot)
            .bind::<DieselUuid, _>(scope.branch).bind::<Text, _>(if approve { "ready" } else { "cancelled" })
            .execute(conn)?;
        if changed == 1 {
            let resolved = sql_query(
                "UPDATE task_approvals SET status=$3, decision=$4, decided_by=$5, decided_at=NOW() \
                 WHERE task_id=$1 AND bot_id=$2 AND status='pending' \
                   AND ($4='skip' OR expires_at IS NULL OR expires_at>NOW())")
                .bind::<DieselUuid, _>(id).bind::<DieselUuid, _>(scope.bot)
                .bind::<Text, _>(if approve { "approved" } else { "skipped" })
                .bind::<Text, _>(if approve { "approve" } else { "skip" })
                .bind::<DieselUuid, _>(scope.actor).execute(conn)?;
            if approve && resolved == 0 {
                return Err(diesel::result::Error::RollbackTransaction);
            }
            if !approve {
                sql_query("UPDATE task_decisions SET status='cancelled' \
                           WHERE task_id=$1 AND bot_id=$2 AND status='pending'")
                    .bind::<DieselUuid, _>(id)
                    .bind::<DieselUuid, _>(scope.bot)
                    .execute(conn)?;
            }
        }
        Ok(changed)
    }).map_err(|error| match error {
        diesel::result::Error::RollbackTransaction => StatusCode::CONFLICT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })?;
    if changed != 1 { return Err(StatusCode::CONFLICT); }
    Ok(TaskActionResponse { success: true, message: None, error: None })
}

pub async fn approve_task(
    State(api): State<Arc<AutoTaskApi>>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<crate::api::ListTasksQuery>, Path(id): Path<Uuid>,
) -> Result<Json<TaskActionResponse>, StatusCode> {
    scoped(api, user, headers, query, move |conn, scope| transition(conn, scope, id, true)).await
}

pub async fn cancel_task(
    State(api): State<Arc<AutoTaskApi>>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<crate::api::ListTasksQuery>, Path(id): Path<Uuid>,
) -> Result<Json<TaskActionResponse>, StatusCode> {
    scoped(api, user, headers, query, move |conn, scope| transition(conn, scope, id, false)).await
}

pub async fn make_decision(
    State(api): State<Arc<AutoTaskApi>>,
    Json(req): Json<DecisionRequest>,
) -> impl IntoResponse {
    info!("API make decision: {} -> {}", req.decision_id, req.choice);
    let decision_uuid = match uuid::Uuid::parse_str(&req.decision_id) {
        Ok(u) => u,
        Err(_) => return Json(TaskActionResponse { success: false, message: None, error: Some("Invalid decision id".to_string()) }),
    };
    let choice = req.choice.clone();
    let pool = api.state().db_pool().clone();
    let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut conn = pool.get().map_err(|e| format!("DB connection failed: {e}"))?;
        diesel::sql_query(
            "UPDATE task_decisions SET status = 'answered', selected_option = $1, decided_at = NOW() WHERE id = $2 AND status = 'pending'",
        )
        .bind::<diesel::sql_types::Text, _>(&choice)
        .bind::<diesel::sql_types::Uuid, _>(decision_uuid)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to record decision: {e}"))?;
        Ok(())
    })
    .await;
    match result {
        Ok(Ok(())) => Json(TaskActionResponse { success: true, message: Some("Decision recorded".to_string()), error: None }),
        Ok(Err(e)) => {
            log::error!("Failed to record decision {}: {e}", req.decision_id);
            Json(TaskActionResponse { success: false, message: None, error: Some(e) })
        }
        Err(e) => {
            log::error!("Decision task panicked: {e}");
            Json(TaskActionResponse { success: false, message: None, error: Some("Decision execution failed".to_string()) })
        }
    }
}
