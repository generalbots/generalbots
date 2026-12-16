use super::*;

/// Longest accepted idempotency key. The column is `VARCHAR(128)`; refusing
/// earlier keeps a retried request from failing in the database with a
/// truncation error instead of a stable 400.
const MAX_CLIENT_OP_ID_LEN: usize = 128;

/// `POST /api/collab/ops` — submit an operation.
///
/// The handler is the single writer of a resource's durable revision (#3716):
///
/// 1. The transaction takes the resource's advisory lock, so two replicas (or
///    two connections of one replica) never read the same `current_version`.
/// 2. A non-empty `client_op_id` that already committed returns the recorded
///    operation instead of appending a second one. A rolling restart can lose
///    the HTTP response; it must not lose the distinction between "stored once"
///    and "stored twice".
/// 3. Only then are the Lamport stamp, the log row and the converged state
///    written — in that transaction, so a crash never leaves a log row without
///    its revision or a revision without its log row.
///
/// Outcomes: `durable` means the row and the state are committed. `conflict`
/// means the caller's base was behind the converged revision; the operation is
/// durable but the revision does not advance until it is resolved.
pub async fn submit_op(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(body): Json<SubmitOpBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&body.resource_type, &body.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if body.base_version < 0 {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-base-version",
        ));
    }
    if body.op_type.trim().is_empty() || body.op_type.len() > 32 {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-op-type",
        ));
    }
    let client_op_id = body.client_op_id.trim().to_string();
    if client_op_id.len() > MAX_CLIENT_OP_ID_LEN
        || client_op_id.chars().any(char::is_control)
    {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-client-op-id",
        ));
    }

    let ty = body.resource_type;
    let id = body.resource_id;
    let op_type = body.op_type;
    let base_version = body.base_version;
    let actor_type = normalize_actor_type(&body.actor_type);
    let actor_id = collab_user_id(&user);
    let actor_name = collab_user_name(&user);
    let payload_json = serde_json::to_string(&body.payload).unwrap_or_else(|_| "{}".to_string());

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    // #2731 — the resource type/id are only a lookup key. Access is decided
    // from the caller's verified claims against persisted grants, never from
    // the request body, so a foreign tenant cannot append to another's log.
    if !has_collab_access(&mut conn, &user, &ty, &id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    let outcome: Result<serde_json::Value, diesel::result::Error> = conn.transaction(|tx| {
        lock_resource(tx, &ty, &id)?;

        // A retry of an operation that already committed must not append a
        // second row. The recorded outcome is authoritative even if the caller
        // resent a different payload under the same key.
        if !client_op_id.is_empty() {
            if let Some(stored) = find_stored_op(tx, &ty, &id, &actor_id, &client_op_id)? {
                let current = read_current_version(tx, &ty, &id)?;
                return Ok(serde_json::json!({
                    "op_id": stored.id,
                    "lamport": stored.lamport,
                    "current_version": current,
                    "conflict": stored.conflict,
                    "base_version": stored.base_version,
                    "replayed": true,
                    "durable": true,
                }));
            }
        }

        let current = read_current_version(tx, &ty, &id)?;
        let log_latest = read_max_lamport(tx, &ty, &id)?;
        let plan = plan_op(current, log_latest, base_version);

        let op_id = insert_op(NewOp {
            conn: tx,
            ty: &ty,
            id: &id,
            actor_id: &actor_id,
            actor_name: &actor_name,
            actor_type,
            op_type: &op_type,
            base_version,
            lamport: plan.lamport,
            payload_json: &payload_json,
            conflict: plan.conflict,
            client_op_id: &client_op_id,
        })?;

        let mut vector = read_vector(tx, &ty, &id)?;
        vector.insert(actor_id.clone(), plan.lamport);
        let vector_json = serde_json::to_string(&vector).unwrap_or_else(|e| {
            warn!("collab op: version vector encode failed: {e}");
            "{}".to_string()
        });
        upsert_state(tx, &ty, &id, plan.new_version, &vector_json)?;

        Ok(serde_json::json!({
            "op_id": op_id,
            "lamport": plan.lamport,
            "current_version": plan.new_version,
            "conflict": plan.conflict,
            "base_version": base_version,
            "replayed": false,
            "durable": true,
        }))
    });

    let reply = outcome.map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(reply))
}
