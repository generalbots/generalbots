use super::*;
use crate::main_module::routes::collab_ops::{lock_resource, read_current_version};

/// Failure of the conditional snapshot commit (#3716).
#[derive(Debug)]
enum SnapshotError {
    Diesel(diesel::result::Error),
    /// The caller's base is not the converged revision.
    Stale(i64),
}

impl From<diesel::result::Error> for SnapshotError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

/// What the snapshot transaction produced.
#[derive(Debug)]
enum SnapshotOutcome {
    /// Same content as the latest snapshot; nothing stored.
    Skipped { version: i64 },
    /// A new snapshot row.
    Created {
        id: String,
        created_at: chrono::DateTime<chrono::Utc>,
        version: i64,
    },
}

/// `POST /api/collab/versions` — snapshot a document/presentation. Unchanged
/// content (same SHA-256 as the latest snapshot) is deduped into a no-op.
///
/// A caller that sends `base_version` makes the commit conditional: the
/// resource lock, the revision read and the insert run in one transaction, so a
/// snapshot taken from a revision the resource has left behind is refused with
/// `409` instead of becoming the newest snapshot. Without `base_version` the
/// endpoint keeps its legacy dedupe-by-hash behaviour.
pub async fn snapshot_version(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(req): Json<SnapshotBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if req.content.is_empty() {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-content-required",
        ));
    }
    if req.content.len() > 2_000_000 {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-content-too-large",
        ));
    }
    let actor_id = collab_user_id(&user);
    let actor_name = collab_user_name(&user);
    let content_hash = sha256_hex(&req.content);
    let name = req.name.trim().to_string();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    // #2768 — a snapshot write is only allowed on a resource the caller can
    // access; the actor id is bound from verified claims, never the payload.
    if !has_collab_access(&mut conn, &user, &req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    let outcome = conn
        .transaction::<SnapshotOutcome, SnapshotError, _>(|tx| {
            lock_resource(tx, &req.resource_type, &req.resource_id)?;
            let version = read_current_version(tx, &req.resource_type, &req.resource_id)?;
            if let Some(base) = req.base_version {
                if base != version {
                    return Err(SnapshotError::Stale(version));
                }
            }

            #[derive(QueryableByName)]
            struct LatestHash {
                #[diesel(sql_type = Text)]
                pub(crate) content_hash: String,
            }
            let latest_hash = diesel::sql_query(
                "SELECT content_hash FROM collab_versions \
                 WHERE resource_type = $1 AND resource_id = $2 \
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind::<Text, _>(&req.resource_type)
            .bind::<Text, _>(&req.resource_id)
            .load::<LatestHash>(tx)?
            .into_iter()
            .next();

            if latest_hash.is_some_and(|latest| latest.content_hash == content_hash) {
                return Ok(SnapshotOutcome::Skipped { version });
            }

            #[derive(QueryableByName)]
            struct CreatedVersion {
                #[diesel(sql_type = Text)]
                pub(crate) id: String,
                #[diesel(sql_type = Timestamptz)]
                pub(crate) created_at: chrono::DateTime<chrono::Utc>,
            }
            let created = diesel::sql_query(
                "INSERT INTO collab_versions \
                 (resource_type, resource_id, actor_id, actor_name, content, content_hash, name, revision) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id::text, created_at",
            )
            .bind::<Text, _>(&req.resource_type)
            .bind::<Text, _>(&req.resource_id)
            .bind::<Text, _>(&actor_id)
            .bind::<Text, _>(&actor_name)
            .bind::<Text, _>(&req.content)
            .bind::<Text, _>(&content_hash)
            .bind::<Text, _>(&name)
            .bind::<BigInt, _>(version)
            .get_result::<CreatedVersion>(tx)?;

            Ok(SnapshotOutcome::Created {
                id: created.id,
                created_at: created.created_at,
                version,
            })
        })
        .map_err(|e| match e {
            SnapshotError::Stale(current) => {
                let mut body =
                    botcore::i18n::error_body(locale, "error-collab-stale-base-version");
                if let Some(map) = body.as_object_mut() {
                    map.insert(
                        "current_version".to_string(),
                        serde_json::json!(current),
                    );
                }
                (StatusCode::CONFLICT, Json(body))
            }
            SnapshotError::Diesel(error) => {
                err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error)
            }
        })?;

    match outcome {
        SnapshotOutcome::Skipped { version } => {
            Ok(Json(serde_json::json!({ "skipped": true, "version": version })))
        }
        SnapshotOutcome::Created {
            id,
            created_at,
            version,
        } => Ok(Json(serde_json::json!({
            "id": id,
            "actor_id": actor_id,
            "actor_name": actor_name,
            "name": name,
            "content_hash": content_hash,
            "size": req.content.len(),
            "version": version,
            "revision": version,
            "created_at": created_at.to_rfc3339(),
        }))),
    }
}

