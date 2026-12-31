use super::*;

/// Server-selected maximum number of ops returned by a single page. A caller
/// may request fewer via `?limit=`, but never more — this is the hard ceiling
/// that keeps a `since=0` request from loading the whole log.
pub(crate) const OPS_PAGE_LIMIT: i64 = 1000;

/// Server-selected cap (in bytes) on a single op's `payload` in the response.
/// Oversized or malformed payloads are replaced with `null` rather than
/// streamed to the caller.
pub(crate) const OPS_PAYLOAD_BYTE_CAP: usize = 64 * 1024;

/// Replay query. `lamport_ts > since`, ordered by the durable revision.
const LIST_OPS_SQL: &str = "SELECT id::text, actor_id, actor_name, actor_type, op_type, \
                            base_version, lamport_ts, payload, conflict, resolved, resolution, \
                            created_at \
                            FROM collab_ops \
                            WHERE resource_type = $1 AND resource_id = $2 AND lamport_ts > $3 \
                            ORDER BY lamport_ts ASC, id ASC \
                            LIMIT $4";

/// Clamp a caller-supplied page size into `[1, OPS_PAGE_LIMIT]`. A missing
/// `limit` uses the server default; hostile values (zero, negative, or huge)
/// are clamped, so an unbounded read is impossible.
pub(super) fn clamp_ops_limit(requested: Option<i64>) -> i64 {
    requested.unwrap_or(OPS_PAGE_LIMIT).clamp(1, OPS_PAGE_LIMIT)
}

/// Parse an op payload into JSON, replacing oversized or malformed payloads
/// with `null` so a single op cannot blow up the response size. Truncation is
/// done on a UTF-8 character boundary to avoid slicing a code point in half.
pub(super) fn capped_payload(raw: &str) -> serde_json::Value {
    let bounded = if raw.len() > OPS_PAYLOAD_BYTE_CAP {
        let mut end = OPS_PAYLOAD_BYTE_CAP;
        while end > 0 && !raw.is_char_boundary(end) {
            end -= 1;
        }
        &raw[..end]
    } else {
        raw
    };
    serde_json::from_str(bounded).unwrap_or(serde_json::Value::Null)
}

/// What a reconnect cursor can still be answered with (#3716).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReplayState {
    /// The caller has never applied an operation; send the retained head.
    FirstSync,
    /// Every operation after `since` is still retained.
    Resume,
    /// The cursor cannot be answered from the log: reload the resource body and
    /// continue from the returned durable revision.
    Resync,
}

impl ReplayState {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::FirstSync => "first_sync",
            Self::Resume => "resume",
            Self::Resync => "resync_required",
        }
    }
}

/// Decides whether `since` is still replayable from the durable log.
///
/// Resync is required when:
/// * the cursor is **ahead of the newest operation** — the cursor came from a
///   newer database than the one answering (restore, rollback, or a replica
///   that lost writes it had acknowledged);
/// * the cursor fell **below the retained floor** — the operations between the
///   cursor and the oldest retained row are gone;
/// * the cursor names a **shared stamp** written before writers were serialised,
///   so it cannot identify which sibling operation the client applied.
///
/// The comparison uses the newest appended operation, not the converged
/// revision: a conflicting operation deliberately carries a stamp above the
/// converged revision, and a client that applied it must still resume.
///
/// A first sync and a resync produce a verdict, not a page: the caller reloads
/// the resource body at the converged revision and continues from there, so a
/// change the body already contains is never applied twice.
pub(super) fn replay_state(
    since: i64,
    newest_retained: i64,
    oldest_retained: i64,
    cursor_shared: bool,
) -> ReplayState {
    if since > newest_retained.max(0) || cursor_shared {
        return ReplayState::Resync;
    }
    if since > 0 && oldest_retained > 0 && since.saturating_add(1) < oldest_retained {
        return ReplayState::Resync;
    }
    if since == 0 {
        return ReplayState::FirstSync;
    }
    ReplayState::Resume
}

/// Only a confirmed cursor is replayed.
///
/// A first sync and a resync both mean "start from the body at `to`": sending
/// the retained operations would apply changes the body already contains. They
/// therefore return no operations, and the client resumes from the converged
/// revision it just loaded.
pub(super) const fn replays(state: ReplayState) -> bool {
    matches!(state, ReplayState::Resume)
}

fn row_view(r: &OpRow) -> serde_json::Value {
    let payload = capped_payload(&r.payload);
    serde_json::json!({
        "id": r.id,
        "actor_id": r.actor_id,
        "actor_name": r.actor_name,
        "actor_type": r.actor_type,
        "op_type": r.op_type,
        "base_version": r.base_version,
        "lamport": r.lamport_ts,
        "payload": payload,
        "conflict": r.conflict,
        "resolved": r.resolved,
        "resolution": r.resolution,
        "created_at": r.created_at.to_rfc3339(),
    })
}

#[derive(QueryableByName)]
struct OpRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    actor_id: String,
    #[diesel(sql_type = Text)]
    actor_name: String,
    #[diesel(sql_type = Text)]
    actor_type: String,
    #[diesel(sql_type = Text)]
    op_type: String,
    #[diesel(sql_type = BigInt)]
    base_version: i64,
    #[diesel(sql_type = BigInt)]
    lamport_ts: i64,
    #[diesel(sql_type = Text)]
    payload: String,
    #[diesel(sql_type = Bool)]
    conflict: bool,
    #[diesel(sql_type = Bool)]
    resolved: bool,
    #[diesel(sql_type = Text)]
    resolution: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

fn load_ops(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
    since: i64,
    limit: i64,
) -> Result<Vec<OpRow>, diesel::result::Error> {
    diesel::sql_query(LIST_OPS_SQL)
        .bind::<Text, _>(ty)
        .bind::<Text, _>(id)
        .bind::<BigInt, _>(since)
        .bind::<BigInt, _>(limit)
        .load::<OpRow>(conn)
}

/// One repeatable-read cut of everything a sync response reports.
struct SyncSnapshot {
    current: i64,
    newest: i64,
    oldest: i64,
    verdict: ReplayState,
    ops: Vec<OpRow>,
    has_more: bool,
    next: i64,
}

/// Reads the converged revision, the retained log bounds and (when replaying)
/// the page inside one transaction at `REPEATABLE READ`, so a concurrent
/// submit cannot make `to`, `newest_retained` and `ops` come from different
/// snapshots.
fn read_sync_snapshot(
    conn: &mut PgConnection,
    ty: &str,
    id: &str,
    since: i64,
    limit: i64,
) -> Result<SyncSnapshot, diesel::result::Error> {
    conn.transaction::<SyncSnapshot, diesel::result::Error, _>(|tx| {
        diesel::sql_query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ").execute(tx)?;
        let current = read_current_version(tx, ty, id)?;
        let newest = read_max_lamport(tx, ty, id)?;
        let oldest = read_oldest_lamport(tx, ty, id)?;
        let shared = cursor_is_shared(tx, ty, id, since)?;
        let verdict = replay_state(since, newest, oldest, shared);
        let (ops, has_more, next) = if replays(verdict) {
            // One extra row proves the page was cut without a second count query.
            let mut rows = load_ops(tx, ty, id, since, limit.saturating_add(1))?;
            let has_more = rows.len() as i64 > limit;
            if has_more {
                rows.truncate(usize::try_from(limit).unwrap_or(0));
            }
            let next = rows.last().map_or(since, |r| r.lamport_ts);
            (rows, has_more, next)
        } else {
            (Vec::new(), false, current)
        };
        Ok(SyncSnapshot {
            current,
            newest,
            oldest,
            verdict,
            ops,
            has_more,
            next,
        })
    })
}

/// `GET /api/collab/ops?resource_type=&resource_id=&since=&limit=` — one bounded
/// page of the op-log since a Lamport timestamp (exclusive).
///
/// Pagination semantics: rows are ordered by `lamport_ts ASC`, at most
/// `OPS_PAGE_LIMIT` are returned per call (`?limit=` may ask for fewer), and the
/// cursor for the next page is the `lamport` field of the last returned item —
/// pass it back as `since`. An empty (or short) page means the end of the log.
/// Both the row count and each op's `payload` are server-capped so no caller can
/// force an unbounded DB read, heap allocation or response.
///
/// This endpoint does not say whether a cursor is still covered; a reconnecting
/// client must use `GET /api/collab/ops/sync`, which returns that verdict with
/// the operations.
pub async fn list_ops(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<OpsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !has_collab_access(&mut conn, &user, &params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    let since = params.since.unwrap_or(0);
    let limit = clamp_ops_limit(params.limit);
    let rows = load_ops(&mut conn, &params.resource_type, &params.resource_id, since, limit)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(rows.iter().map(row_view).collect()))
}

/// `GET /api/collab/ops/sync?resource_type=&resource_id=&since=&limit=` — the
/// reconnect contract (#3716).
///
/// Returns the operations after `since` together with the durable revision they
/// were cut from and an explicit verdict:
///
/// * `state: "first_sync"` — no cursor was applied; load the resource body at
///   `to` and continue from there. No operations are replayed.
/// * `state: "resume"` — replay `ops` and continue from `next`.
/// * `state: "resync_required"` — the cursor cannot be answered (see
///   [`replay_state`]). Reload the resource body, then resume from `to`.
///
/// `has_more` means this page was cut by the limit; ask again with `next` as
/// `since`. History is retained indefinitely today, so a client only resyncs
/// after a database restore/rollback, after an explicit prune, or when its
/// cursor names a legacy shared stamp.
pub async fn sync_ops(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SyncQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    let since = params.since.unwrap_or(0);
    if since < 0 {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-base-version",
        ));
    }

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !has_collab_access(&mut conn, &user, &params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    let limit = clamp_ops_limit(params.limit);
    let snapshot = read_sync_snapshot(
        &mut conn,
        &params.resource_type,
        &params.resource_id,
        since,
        limit,
    )
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let SyncSnapshot {
        current,
        newest,
        oldest,
        verdict,
        ops,
        has_more,
        next,
    } = snapshot;
    let base = serde_json::json!({
        "resource_type": &params.resource_type,
        "resource_id": &params.resource_id,
        "from": since,
        "to": current,
        "newest_retained": newest,
        "oldest_retained": oldest,
        "state": verdict.as_str(),
        "resync_required": verdict == ReplayState::Resync,
        "page_limit": limit,
    });

    // A first sync and a resync reload the body instead of replaying: the
    // operations are already reflected there, so replaying them would apply
    // them twice. `read_sync_snapshot` returns an empty page for both.
    let ops: Vec<serde_json::Value> = ops.iter().map(row_view).collect();
    let mut reply = base;
    if let Some(object) = reply.as_object_mut() {
        object.insert("next".to_string(), serde_json::json!(next));
        object.insert("has_more".to_string(), serde_json::json!(has_more));
        object.insert("ops".to_string(), serde_json::json!(ops));
    }
    Ok(Json(reply))
}

#[cfg(test)]
mod tests {
    use super::{capped_payload, clamp_ops_limit, LIST_OPS_SQL, OPS_PAGE_LIMIT, OPS_PAYLOAD_BYTE_CAP};

    #[test]
    fn page_limit_is_always_bounded() {
        assert_eq!(clamp_ops_limit(None), OPS_PAGE_LIMIT);
        assert_eq!(clamp_ops_limit(Some(0)), 1);
        assert_eq!(clamp_ops_limit(Some(-7)), 1);
        assert_eq!(clamp_ops_limit(Some(1)), 1);
        assert_eq!(clamp_ops_limit(Some(250)), 250);
        assert_eq!(clamp_ops_limit(Some(OPS_PAGE_LIMIT)), OPS_PAGE_LIMIT);
        assert_eq!(clamp_ops_limit(Some(OPS_PAGE_LIMIT + 1)), OPS_PAGE_LIMIT);
        assert_eq!(clamp_ops_limit(Some(i64::MAX)), OPS_PAGE_LIMIT);
    }

    #[test]
    fn list_ops_query_always_carries_a_limit() {
        assert!(LIST_OPS_SQL.contains("LIMIT $4"), "{LIST_OPS_SQL}");
        assert!(LIST_OPS_SQL.contains("ORDER BY lamport_ts ASC, id ASC"));
        assert!(LIST_OPS_SQL.contains("lamport_ts > $3"));
    }

    #[test]
    fn oversized_or_malformed_payloads_are_capped_to_null() {
        let small = r#"{"op":"insert","n":1}"#;
        assert_eq!(capped_payload(small)["op"], "insert");

        let huge = format!("{{\"blob\":\"{}\"}}", "x".repeat(OPS_PAYLOAD_BYTE_CAP + 64));
        assert_eq!(capped_payload(&huge), serde_json::Value::Null);
        assert_eq!(capped_payload("{not json"), serde_json::Value::Null);
    }
}
