//! HTTP surface for live metric sources (#3216).
//!
//! * `PUT    /api/goals/key-results/:id/source` — attach or replace the source.
//! * `DELETE /api/goals/key-results/:id/source` — back to manual.
//! * `POST   /api/goals/key-results/:id/refresh` — "Sync now".
//! * `GET    /api/goals/key-results/:id` (in `update_key_result.rs`) refreshes
//!   when the source is due, bounded by [`RefreshPolicy`].
//!
//! A source that fails is reported as a status on a `200`; it never turns a
//! dashboard read into a `500` and never overwrites the last good value.

use super::activity::ActivityContext;
use super::activity_read::load_recent_activity;
use super::metric_pace::derive_pace;
use super::metric_source::{self, KeyResultDetail, MetricSource, MetricSourceState, SourceKind};
use super::metric_source_run::resolve_source;
use super::metric_source_store::{
    load_metric_source, load_sync_attempts, save_metric_source, store_attempt,
};
use super::*;

/// Whether a read is allowed to run the source before answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefreshPolicy {
    /// Run only when the configured cadence (or the first read) says so.
    WhenDue,
    /// Always run; used by "Sync now".
    Always,
}

/// Everything a detail read needs, resolved by the handler before blocking.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DetailRequest {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub viewer_id: Uuid,
    pub actor_id: Uuid,
    pub is_admin: bool,
    pub key_result_id: Uuid,
    pub refresh: RefreshPolicy,
}

/// Body of `PUT /api/goals/key-results/:id/source`. `expression` carries the
/// SQL; credentials belong in the bot configuration, never here.
#[derive(Debug, Clone, Deserialize)]
pub struct MetricSourceRequest {
    pub kind: SourceKind,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub refresh_seconds: Option<i64>,
}

/// `PUT /api/goals/key-results/:id/source` — admin only for `sql` and
/// `api_command`, because the expression is executed by the server against the
/// bot database / the catalogued backend surface.
pub async fn configure_key_result_source(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(request): Json<MetricSourceRequest>,
) -> Result<Json<MetricSourceState>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let source =
        metric_source::normalize_source(request.kind, request.expression, request.refresh_seconds)
            .map_err(|error| GoalsError::Validation(error.as_str().to_string()))?;
    if matches!(source.kind, SourceKind::Sql | SourceKind::ApiCommand) && !is_admin {
        return Err(GoalsError::Forbidden(
            "source_kind_requires_admin".to_string(),
        ));
    }

    let state = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let record = load_scoped_key_result(&mut conn, org_id, branch_id, key_result_id)?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            save_metric_source(
                conn,
                ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                record.objective_id,
                key_result_id,
                &source,
            )
        })?;
        let attempts = load_sync_attempts(&mut conn, org_id, branch_id, key_result_id)?;
        Ok::<_, GoalsError>(build_state(
            Some(source),
            &metric_source::summarize_sync(&attempts),
            record.current_value.to_f64().unwrap_or(0.0),
            Utc::now(),
        ))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!("Configured metric source for key result: {key_result_id}");
    Ok(Json(state))
}

/// `DELETE /api/goals/key-results/:id/source` — a manual key result again.
pub async fn clear_key_result_source(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<MetricSourceState>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let source = MetricSource::manual();

    let state = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let record = load_scoped_key_result(&mut conn, org_id, branch_id, key_result_id)?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            save_metric_source(
                conn,
                ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                record.objective_id,
                key_result_id,
                &source,
            )
        })?;
        let attempts = load_sync_attempts(&mut conn, org_id, branch_id, key_result_id)?;
        Ok::<_, GoalsError>(build_state(
            None,
            &metric_source::summarize_sync(&attempts),
            record.current_value.to_f64().unwrap_or(0.0),
            Utc::now(),
        ))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!("Cleared metric source for key result: {key_result_id}");
    Ok(Json(state))
}

/// `POST /api/goals/key-results/:id/refresh` — run the source now.
pub async fn refresh_key_result_source(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<KeyResultDetail>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let request = DetailRequest {
        org_id,
        branch_id,
        viewer_id: user.user_id,
        actor_id: user.user_id,
        is_admin: user.is_admin(),
        key_result_id,
        refresh: RefreshPolicy::Always,
    };
    let eval_pool = pool.clone();
    let detail = run_detail(pool, request).await?;
    // #3217 — "Sync now" is a refresh, so it re-evaluates the alerts for the
    // key result (a fresh value can cross or clear a threshold).
    super::alerts_eval::evaluate_key_result_best_effort(
        &eval_pool,
        org_id,
        branch_id,
        key_result_id,
    );
    info!("Refreshed metric source for key result: {key_result_id}");
    Ok(Json(detail))
}

/// Load the key result, refresh it when the policy allows, and return the
/// detail view. Runs the source outside the connection: SQL inside a bounded
/// read-only transaction, a sheet/API command through the host provider.
pub(crate) async fn run_detail(
    pool: Arc<DbPool>,
    request: DetailRequest,
) -> Result<KeyResultDetail, GoalsError> {
    let prepared = {
        let pool = pool.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool
                .get()
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            prepare_detail(&mut conn, &request)
        })
        .await
        .map_err(|error| GoalsError::Database(error.to_string()))??
    };

    if let Some(kind) = prepared.refresh {
        let actor_id = prepared.request.actor_id;
        let result = match kind {
            SourceKind::Sql => {
                let pool = pool.clone();
                let source = prepared
                    .source
                    .clone()
                    .ok_or(GoalsError::NotFound("Key result not found".to_string()))?;
                let record = prepared.record.clone();
                tokio::task::spawn_blocking(move || {
                    let mut conn = pool
                        .get()
                        .map_err(|error| GoalsError::Database(error.to_string()))?;
                    let result = resolve_source(&mut conn, &source);
                    let context = ActivityContext::new(
                        record.org_id,
                        record.bot_id,
                        record.branch_id,
                        actor_id,
                    );
                    conn.transaction::<(), GoalsError, _>(|conn| {
                        store_attempt(conn, context, &record, &result)
                    })?;
                    Ok::<(), GoalsError>(())
                })
                .await
                .map_err(|error| GoalsError::Database(error.to_string()))??;
                None
            }
            SourceKind::Sheet | SourceKind::ApiCommand => {
                let source = prepared
                    .source
                    .clone()
                    .ok_or(GoalsError::NotFound("Key result not found".to_string()))?;
                Some(
                    super::metric_source_live::resolve_live_source(
                        source.kind,
                        source.expression.as_deref(),
                        prepared.request.org_id,
                        prepared.request.branch_id,
                        prepared.request.actor_id,
                    )
                    .await,
                )
            }
            SourceKind::Manual => None,
        };
        if let Some(result) = result {
            let pool = pool.clone();
            let record = prepared.record.clone();
            let actor_id = prepared.request.actor_id;
            tokio::task::spawn_blocking(move || {
                let mut conn = pool
                    .get()
                    .map_err(|error| GoalsError::Database(error.to_string()))?;
                let context =
                    ActivityContext::new(record.org_id, record.bot_id, record.branch_id, actor_id);
                conn.transaction::<(), GoalsError, _>(|conn| {
                    store_attempt(conn, context, &record, &result)
                })
            })
            .await
            .map_err(|error| GoalsError::Database(error.to_string()))??;
        }
    }

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        finish_detail(&mut conn, &prepared.request)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
}

/// Everything a detail read decides before running the source.
struct PreparedDetail {
    request: DetailRequest,
    record: KeyResultRecord,
    source: Option<MetricSource>,
    /// `Some(kind)` when this read must run the source first.
    refresh: Option<SourceKind>,
}

fn prepare_detail(
    conn: &mut PgConnection,
    request: &DetailRequest,
) -> Result<PreparedDetail, GoalsError> {
    let key_result_id = request.key_result_id;
    if !super::target_visible(
        conn,
        super::ActivityTarget::KeyResult(key_result_id),
        request.org_id,
        request.branch_id,
        request.viewer_id,
        request.is_admin,
    )? {
        return Err(GoalsError::NotFound("Key result not found".to_string()));
    }
    let record = load_scoped_key_result(conn, request.org_id, request.branch_id, key_result_id)?;
    let source = load_metric_source(conn, request.org_id, request.branch_id, key_result_id)?;
    let attempts = load_sync_attempts(conn, request.org_id, request.branch_id, key_result_id)?;
    let mut refresh = None;
    if let Some(source) = &source {
        let requires_admin =
            matches!(source.kind, SourceKind::Sql | SourceKind::ApiCommand);
        if requires_admin && request.refresh == RefreshPolicy::Always && !request.is_admin {
            return Err(GoalsError::Forbidden(
                "source_kind_requires_admin".to_string(),
            ));
        }
        // "Sync now" must run even inside the configured cadence: the cadence
        // only gates passive detail reads. Without this the button answered
        // with the previous attempt (and its stale failure) until the window
        // elapsed.
        let due = request.refresh == RefreshPolicy::Always
            || refresh_due(&attempts, source, Utc::now());
        // SQL and a catalogued command are admin-only. A sheet follows the
        // normal goal visibility rules.
        if due
            && source.kind != SourceKind::Manual
            && (!requires_admin || request.is_admin)
        {
            refresh = Some(source.kind);
        }
    }
    Ok(PreparedDetail {
        request: *request,
        record,
        source,
        refresh,
    })
}

/// Read the (possibly just updated) key result and assemble the detail view.
fn finish_detail(
    conn: &mut PgConnection,
    request: &DetailRequest,
) -> Result<KeyResultDetail, GoalsError> {
    let record =
        load_scoped_key_result(conn, request.org_id, request.branch_id, request.key_result_id)?;
    let source = load_metric_source(
        conn,
        request.org_id,
        request.branch_id,
        request.key_result_id,
    )?;
    let attempts = load_sync_attempts(
        conn,
        request.org_id,
        request.branch_id,
        request.key_result_id,
    )?;
    let summary = metric_source::summarize_sync(&attempts);
    let current_value = record.current_value.to_f64().unwrap_or(0.0);
    let state = build_state(source, &summary, current_value, Utc::now());
    let (period_start, period_end) =
        objective_period(conn, request.org_id, request.branch_id, record.objective_id)?;
    let pace = derive_pace(
        period_start,
        period_end,
        record.start_value.to_f64().unwrap_or(0.0),
        record.target_value.to_f64().unwrap_or(0.0),
        current_value,
        Utc::now().date_naive(),
    );
    let recent_activity = load_recent_activity(
        conn,
        request.org_id,
        request.branch_id,
        None,
        Some(request.key_result_id),
    )?;
    Ok(KeyResultDetail {
        entity: record_to_key_result(record),
        source: state,
        pace,
        recent_activity,
    })
}

pub(crate) fn build_state(
    source: Option<MetricSource>,
    summary: &metric_source::SyncSummary,
    current_value: f64,
    now: DateTime<Utc>,
) -> MetricSourceState {
    let refresh_seconds = source
        .as_ref()
        .map(|source| source.refresh_seconds)
        .unwrap_or(metric_source::DEFAULT_REFRESH_SECONDS);
    let status = match &source {
        // Nothing to be stale: a manual key result is fed by check-ins.
        None => metric_source::SourceStatus::Ok,
        Some(source) if source.kind == SourceKind::Manual => metric_source::SourceStatus::Ok,
        Some(_) => metric_source::summary_status(summary, refresh_seconds, now),
    };
    MetricSourceState {
        source,
        status,
        current_value,
        last_synced_at: summary.last_success_at,
        last_checked_at: summary.last_attempt_at,
        last_error: summary.last_error.clone(),
    }
}

fn refresh_due(
    attempts: &[metric_source::SyncAttempt],
    source: &MetricSource,
    now: DateTime<Utc>,
) -> bool {
    let cadence = source
        .refresh_seconds
        .max(metric_source::MIN_REFRESH_SECONDS);
    match attempts.first() {
        None => true,
        Some(attempt) => now.signed_duration_since(attempt.at).num_seconds() >= cadence,
    }
}

fn load_scoped_key_result(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<KeyResultRecord, GoalsError> {
    okr_key_results::table
        .find(key_result_id)
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .first::<KeyResultRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Key result not found".to_string()))
}

fn objective_period(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), GoalsError> {
    let period = okr_objectives::table
        .find(objective_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .select((okr_objectives::period_start, okr_objectives::period_end))
        .first::<(Option<NaiveDate>, Option<NaiveDate>)>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(period.unwrap_or((None, None)))
}
