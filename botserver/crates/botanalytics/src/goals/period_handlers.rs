//! Period registry endpoints (#3250): list, read, define, edit, and the
//! per-objective carry opt-in a rollover reads.
//!
//! Every handler is workspace-scoped (`get_bot_context()`), validates before it
//! writes and answers machine codes (see `GoalsError`). The rolling windows are
//! re-derived on every read by [`super::period_resolve::PeriodResolver`], the
//! same resolver the list, the dashboard and the export use.

use chrono::{DateTime, Utc};

use super::period_custom::{
    ensure_key_immutable, find_overlap, validate_custom_range, validate_key, validate_label,
    CustomPeriodInput,
};
use super::period_resolve::PeriodResolver;
use super::period_rule::{custom_following, resolve_today, validate_timezone, PeriodRule};
use super::period_store::{self, NewPeriod};
use super::*;

/// `GET /api/goals/periods` — the registry and the resolved current key.
pub async fn list_periods(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<PeriodList>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let list = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
        Ok::<_, GoalsError>(resolver.list())
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(list))
}

/// `GET /api/goals/periods/:key` — one resolved window (`current` included).
pub async fn get_period(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(key): Path<String>,
) -> Result<Json<PeriodWindow>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let window = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
        resolver
            .resolve(&key)
            .ok_or(GoalsError::PeriodNotFound { key })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(window))
}

/// `POST /api/goals/periods` — define a custom range or register a rolling rule.
pub async fn create_period(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(req): Json<CreatePeriodRequest>,
) -> Result<Json<PeriodWindow>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor = user.user_id;
    let window = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let now = Utc::now();
        if let Some(rule_spec) = req.rule.as_deref().filter(|spec| !spec.trim().is_empty()) {
            return create_rolling(&mut conn, org_id, branch_id, &req, rule_spec, actor, now);
        }
        create_custom(&mut conn, org_id, branch_id, &req, actor, now)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(window))
}

fn create_rolling(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    req: &CreatePeriodRequest,
    rule_spec: &str,
    actor: Uuid,
    now: DateTime<Utc>,
) -> Result<PeriodWindow, GoalsError> {
    let rule = PeriodRule::parse(rule_spec)?;
    let key = rule.canonical_key();
    if let Some(requested) = req.key.as_deref() {
        // The key of a rolling period *is* its canonical rule; echo is fine, a
        // different key is refused before the row is written.
        if !requested.trim().eq_ignore_ascii_case(&key) {
            return Err(super::period_rule::invalid_period("key_mismatch", "key"));
        }
    }
    if req.start_date.is_some() || req.end_date.is_some() {
        return Err(super::period_rule::invalid_period(
            "dates_not_allowed_on_rolling",
            "start_date",
        ));
    }
    let timezone = validate_timezone(req.timezone.as_deref().unwrap_or(""))?;
    let label = match req.label.as_deref() {
        Some(label) => validate_label(label)?,
        None => rule.default_label(),
    };
    if period_store::period_by_key(conn, org_id, branch_id, &key)?.is_some() {
        return Err(GoalsError::PeriodExists { key });
    }
    let today = resolve_today(now, &timezone)?;
    let (start, end) = rule.window(today);
    period_store::insert_period(
        conn,
        org_id,
        branch_id,
        &NewPeriod {
            key: key.clone(),
            label,
            source: PeriodSource::Rolling.as_str().to_string(),
            rule: Some(key.clone()),
            start_date: start,
            end_date: end,
            timezone: timezone.clone(),
        },
        Some(actor),
    )?;
    let resolver = PeriodResolver::load(conn, org_id, branch_id, now)?;
    resolver
        .resolve(&key)
        .ok_or(GoalsError::PeriodNotFound { key })
}

fn create_custom(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    req: &CreatePeriodRequest,
    actor: Uuid,
    now: DateTime<Utc>,
) -> Result<PeriodWindow, GoalsError> {
    let key = validate_key(req.key.as_deref().unwrap_or(""))?;
    let label = validate_label(req.label.as_deref().unwrap_or(""))?;
    let start = req
        .start_date
        .ok_or_else(|| super::period_rule::invalid_period("start_required", "start_date"))?;
    let end = req
        .end_date
        .ok_or_else(|| super::period_rule::invalid_period("end_required", "end_date"))?;
    let timezone = validate_timezone(req.timezone.as_deref().unwrap_or(""))?;
    let input = CustomPeriodInput::validate(&key, &label, start, end, &timezone)?;
    if period_store::period_by_key(conn, org_id, branch_id, &input.key)?.is_some() {
        return Err(GoalsError::PeriodExists { key: input.key });
    }
    conn.transaction::<(), GoalsError, _>(|conn| {
        let existing = period_store::overlapping_keys(
            conn,
            org_id,
            branch_id,
            input.start_date,
            input.end_date,
            None,
        )?;
        if let Some(blocking) = find_overlap(
            input.start_date,
            input.end_date,
            existing.iter().map(|(key, start, end)| {
                (key.as_str(), *start, *end)
            }),
            None,
        ) {
            return Err(GoalsError::PeriodOverlap { key: blocking });
        }
        period_store::insert_period(
            conn,
            org_id,
            branch_id,
            &NewPeriod {
                key: input.key.clone(),
                label: input.label.clone(),
                source: PeriodSource::Custom.as_str().to_string(),
                rule: None,
                start_date: input.start_date,
                end_date: input.end_date,
                timezone: input.timezone.clone(),
            },
            Some(actor),
        )
    })
    .map_err(|error| match error {
        GoalsError::Database(message) if message.contains("okr_periods_key_unique") => {
            GoalsError::PeriodExists { key }
        }
        other => other,
    })?;
    let resolver = PeriodResolver::load(conn, org_id, branch_id, now)?;
    resolver
        .resolve(&input.key)
        .ok_or(GoalsError::PeriodNotFound { key: input.key })
}

/// `PUT /api/goals/periods/:key` — edit label/dates/zone. The key never moves.
pub async fn update_period(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(key): Path<String>,
    Json(req): Json<UpdatePeriodRequest>,
) -> Result<Json<PeriodWindow>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let window = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let now = Utc::now();
        let row = period_store::period_by_key(&mut conn, org_id, branch_id, &key)?
            .ok_or_else(|| GoalsError::PeriodNotFound { key: key.clone() })?;
        ensure_key_immutable(&row.period_key, req.key.as_deref())?;
        let source = PeriodSource::from_db(&row.source);
        let timezone = match req.timezone.as_deref() {
            Some(value) => validate_timezone(value)?,
            None => row.timezone.clone(),
        };
        let label = match req.label.as_deref() {
            Some(value) => validate_label(value)?,
            None => row.label.clone(),
        };
        let (start, end) = if source == PeriodSource::Rolling {
            if req.start_date.is_some() || req.end_date.is_some() {
                return Err(super::period_rule::invalid_period(
                    "dates_not_allowed_on_rolling",
                    "start_date",
                ));
            }
            let rule = PeriodRule::parse(row.rule.as_deref().unwrap_or(""))?;
            rule.window(resolve_today(now, &timezone)?)
        } else {
            let start = req.start_date.unwrap_or(row.start_date);
            let end = req.end_date.unwrap_or(row.end_date);
            validate_custom_range(start, end)?;
            conn.transaction::<(), GoalsError, _>(|conn| {
                let existing = period_store::overlapping_keys(
                    conn, org_id, branch_id, start, end, Some(&key),
                )?;
                if let Some(blocking) = find_overlap(
                    start,
                    end,
                    existing.iter().map(|(key, start, end)| {
                        (key.as_str(), *start, *end)
                    }),
                    Some(&key),
                ) {
                    return Err(GoalsError::PeriodOverlap { key: blocking });
                }
                Ok(())
            })?;
            (start, end)
        };
        period_store::update_period(
            &mut conn,
            org_id,
            branch_id,
            &key,
            &label,
            start,
            end,
            &timezone,
        )?;
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, now)?;
        resolver
            .resolve(&row.period_key)
            .ok_or(GoalsError::PeriodNotFound {
                key: row.period_key,
            })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(window))
}

/// `GET /api/goals/periods/:key/carry` — objectives of the period that opt in.
pub async fn get_carry(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(key): Path<String>,
) -> Result<Json<CarryList>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let list = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
        let resolved = resolver
            .resolve(&key)
            .ok_or_else(|| GoalsError::PeriodNotFound { key: key.clone() })?;
        let in_period = objective_ids_in_period(&mut conn, org_id, branch_id, &resolved.key)?;
        let opted_in = period_store::carried_objective_ids(&mut conn, org_id, branch_id)?;
        let mut ids: Vec<Uuid> = opted_in
            .into_iter()
            .filter(|id| in_period.contains(id))
            .collect();
        ids.sort_unstable();
        Ok::<_, GoalsError>(CarryList {
            period: resolved.key,
            objective_ids: ids,
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(list))
}

/// `PUT /api/goals/periods/:key/carry` — set the opt-in of the listed
/// objectives. Every id must belong to the period and the workspace.
pub async fn set_carry(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key): Path<String>,
    Json(req): Json<SetCarryRequest>,
) -> Result<Json<CarryList>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor = user.user_id;
    let list = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
        let resolved = resolver
            .resolve(&key)
            .ok_or_else(|| GoalsError::PeriodNotFound { key: key.clone() })?;
        let in_period = objective_ids_in_period(&mut conn, org_id, branch_id, &resolved.key)?;
        if req
            .objective_ids
            .iter()
            .any(|id| !in_period.contains(id))
        {
            return Err(super::period_rule::invalid_period(
                "objective_not_in_period",
                "objective_ids",
            ));
        }
        period_store::set_carry(
            &mut conn,
            org_id,
            branch_id,
            &req.objective_ids,
            req.carry_over,
            Some(actor),
        )?;
        let opted_in = period_store::carried_objective_ids(&mut conn, org_id, branch_id)?;
        let mut ids: Vec<Uuid> = opted_in
            .into_iter()
            .filter(|id| in_period.contains(id))
            .collect();
        ids.sort_unstable();
        Ok::<_, GoalsError>(CarryList {
            period: resolved.key,
            objective_ids: ids,
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(list))
}

/// Live objective ids whose stored period matches `key` (legacy alias too).
pub(crate) fn objective_ids_in_period(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key: &str,
) -> Result<Vec<Uuid>, GoalsError> {
    let query = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::archived_at.is_null())
        .filter(okr_objectives::period.eq(key))
        .select(okr_objectives::id)
        .load::<Uuid>(conn);
    let mut ids = query.map_err(|error| GoalsError::Database(error.to_string()))?;
    if let Some(alias) = legacy_period_alias(key) {
        let legacy = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(okr_objectives::archived_at.is_null())
            .filter(okr_objectives::period.eq(alias))
            .select(okr_objectives::id)
            .load::<Uuid>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        ids.extend(legacy);
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// A window built from fields that did not come from the registry (the next
/// period of a rollover, before it is stored).
pub(crate) fn window_from_bounds(
    key: &str,
    label: &str,
    start: NaiveDate,
    end: NaiveDate,
    timezone: &str,
) -> PeriodWindow {
    let (next_start, next_end) = custom_following(start, end);
    PeriodWindow {
        key: key.to_string(),
        label: label.to_string(),
        source: PeriodSource::Custom,
        rule: None,
        start_date: start,
        end_date: end,
        timezone: timezone.to_string(),
        is_current: false,
        next_start_date: next_start,
        next_end_date: next_end,
    }
}
