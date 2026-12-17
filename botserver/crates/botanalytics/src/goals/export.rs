//! Goals export handler and envelope assembly (#3255).
//!
//! `GET /api/goals/export?format=csv|json&period=&include_archived=&scope=`
//! answers a file over objectives, key results, the full check-in history,
//! alignment edges and the effective scores. See `export_types.rs` for the
//! contract and `export_csv.rs` for the flat CSV shape.
//!
//! Reads are scoped by `get_bot_context()` (org/branch) and gated again per row
//! by [`super::export_scope::objective_in_export_scope`], so a private
//! objective of another user never reaches a file and no cross-tenant row can
//! leak even if a query is ever widened. `scope=organization` is admin-only and
//! answers the typed `export_forbidden` code otherwise.

use super::export_csv::render_csv;
use super::export_scope::{export_file_name, objective_in_export_scope, owner_identifier};
use super::export_types::{
    ExportAlignmentEdge, ExportCounts, ExportFormat, ExportScope, ExportScopeInfo, ExportScore,
    ExportedCheckIn, ExportedKeyResult, ExportedObjective, GoalsExport, GoalsExportQuery,
    GOALS_EXPORT_SCHEMA_VERSION,
};
use super::import_parse::normalise_period;
use super::period_resolve::PeriodResolver;
use super::*;
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::IntoResponse;
use std::collections::HashMap;

/// One objective with the rows it owns, already loaded and filtered.
pub(crate) struct ExportedObjectiveSource {
    pub record: ObjectiveRecord,
    pub key_results: Vec<KeyResultRecord>,
    pub check_ins: Vec<CheckInRecord>,
    pub grade: Option<GradeRecord>,
    pub owner: Option<String>,
}

/// Pure assembly: records in, envelope out. No clock and no connection, so the
/// shape (and the round-trip contract) is tested offline.
pub(crate) fn assemble_envelope(
    scope: ExportScopeInfo,
    exported_at: DateTime<Utc>,
    today: NaiveDate,
    sources: Vec<ExportedObjectiveSource>,
) -> GoalsExport {
    let external_ids: HashMap<Uuid, String> = sources
        .iter()
        .map(|source| (source.record.id, source.record.id.to_string()))
        .collect();

    let mut alignment: Vec<ExportAlignmentEdge> = Vec::new();
    let mut scores: Vec<ExportScore> = Vec::new();
    let mut objectives: Vec<ExportedObjective> = Vec::with_capacity(sources.len());
    let mut key_result_count = 0;
    let mut check_in_count = 0;
    let mut archived_count = 0;

    for source in sources {
        let record = source.record;
        if record.archived_at.is_some() {
            archived_count += 1;
        }
        let view = grade_view(&record, &source.key_results, source.grade.as_ref(), today);
        let status = ObjectiveStatus::from_label(&record.status);
        let effective_status = view.status;
        let score_override = match view.score_source {
            ScoreSource::Manual => Some(view.score),
            ScoreSource::Derived => None,
        };
        let status_override = match view.status_source {
            StatusSource::Manual => source
                .grade
                .as_ref()
                .and_then(|grade| grade.status_override.clone()),
            StatusSource::Derived => None,
        };

        if let Some(parent_id) = record.parent_id {
            alignment.push(ExportAlignmentEdge {
                objective_id: record.id,
                parent_id,
            });
        }
        scores.push(ExportScore {
            objective_id: record.id,
            score: view.score,
            score_source: view.score_source.to_str().to_string(),
            status: effective_status.to_str().to_string(),
            status_source: view.status_source.to_str().to_string(),
            pace: view.pace,
            grade: view.grade,
        });

        let mut check_ins_by_key_result: HashMap<Uuid, Vec<CheckInRecord>> = HashMap::new();
        for check_in in source.check_ins {
            check_in_count += 1;
            check_ins_by_key_result
                .entry(check_in.key_result_id)
                .or_default()
                .push(check_in);
        }

        let key_results: Vec<ExportedKeyResult> = source
            .key_results
            .into_iter()
            .map(|key_result| {
                key_result_count += 1;
                let score = key_result_score(&KeyResultScoreInput::from_record(&key_result));
                let history = check_ins_by_key_result
                    .remove(&key_result.id)
                    .unwrap_or_default();
                ExportedKeyResult {
                    external_id: key_result.id.to_string(),
                    id: key_result.id,
                    title: key_result.title,
                    description: key_result.description,
                    metric_type: key_result.metric_type,
                    start_value: decimal_f64(&key_result.start_value),
                    target_value: decimal_f64(&key_result.target_value),
                    current_value: decimal_f64(&key_result.current_value),
                    unit: key_result.unit,
                    weight: decimal_f64(&key_result.weight),
                    due_date: key_result.due_date,
                    status: key_result.status,
                    scoring_type: key_result.scoring_type,
                    score,
                    check_ins: history.into_iter().map(exported_check_in).collect(),
                }
            })
            .collect();

        let parent = record
            .parent_id
            .and_then(|parent_id| external_ids.get(&parent_id).cloned());

        objectives.push(ExportedObjective {
            external_id: record.id.to_string(),
            id: record.id,
            title: record.title,
            description: record.description,
            owner: source.owner,
            parent,
            period: record.period,
            period_start: record.period_start,
            period_end: record.period_end,
            status: status.to_str().to_string(),
            visibility: record.visibility,
            weight: decimal_f64(&record.weight),
            tags: record.tags.into_iter().flatten().collect(),
            progress: decimal_f32(&record.progress),
            score: view.score,
            score_source: view.score_source.to_str().to_string(),
            effective_status: effective_status.to_str().to_string(),
            status_source: view.status_source.to_str().to_string(),
            pace: view.pace,
            grade: view.grade,
            score_override,
            status_override,
            archived_at: record.archived_at,
            created_at: record.created_at,
            updated_at: record.updated_at,
            key_results,
        });
    }

    let counts = ExportCounts {
        objectives: objectives.len(),
        key_results: key_result_count,
        check_ins: check_in_count,
        alignment_edges: alignment.len(),
        archived_objectives: archived_count,
    };
    GoalsExport {
        schema_version: GOALS_EXPORT_SCHEMA_VERSION,
        exported_at,
        scope,
        counts,
        objectives,
        alignment,
        scores,
    }
}

fn exported_check_in(record: CheckInRecord) -> ExportedCheckIn {
    ExportedCheckIn {
        id: record.id,
        previous_value: record.previous_value.as_ref().and_then(BigDecimal::to_f64),
        new_value: decimal_f64(&record.new_value),
        note: record.note,
        confidence: record.confidence,
        blockers: record.blockers,
        source: record.source,
        created_at: record.created_at,
        commitment_revision: record.commitment_revision,
    }
}

fn decimal_f64(value: &BigDecimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

fn decimal_f32(value: &BigDecimal) -> f32 {
    value.to_f32().unwrap_or(0.0)
}

/// The owner identifier for each owner id, in one query. A missing `users` row
/// (or an empty account) leaves the owner out rather than inventing one.
fn load_owner_identifiers(
    conn: &mut PgConnection,
    owner_ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, GoalsError> {
    if owner_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = crate::schema::users::table
        .filter(crate::schema::users::id.eq_any(owner_ids))
        .select((
            crate::schema::users::id,
            crate::schema::users::username,
            crate::schema::users::email,
        ))
        .load::<(Uuid, String, String)>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, username, email)| {
            owner_identifier(&username, Some(&email)).map(|identifier| (id, identifier))
        })
        .collect())
}

struct LoadedExport {
    sources: Vec<ExportedObjectiveSource>,
    scope: ExportScopeInfo,
    exported_at: DateTime<Utc>,
    today: NaiveDate,
}

/// `GET /api/goals/export`.
pub async fn export_goals(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<GoalsExportQuery>,
) -> Result<axum::response::Response, GoalsError> {
    let format = ExportFormat::from_query(query.format.as_deref())?;
    let scope_kind = ExportScope::from_query(query.scope.as_deref(), user.is_admin())?;
    let include_archived = query.include_archived.unwrap_or(false);
    let requested_period = query
        .period
        .as_deref()
        .map(str::trim)
        .filter(|period| !period.is_empty())
        .map(str::to_string);

    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let bot_id = bot_for_branch(&pool, branch_id);

    let loaded = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        // #3251 — one scope read feeds the same unit-aware visibility gate the
        // list and the dashboard use.
        let actor = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        // #3250 — `current` (and any registered key) resolves through the same
        // resolver the list and the dashboard use before the row gate runs.
        let period =
            match requested_period.as_deref() {
                Some(raw) => {
                    let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
                    Some(resolver.resolve_key(raw).unwrap_or_else(|| {
                        normalise_period(raw).unwrap_or_else(|_| raw.to_string())
                    }))
                }
                None => None,
            };
        let export_scope = ExportScopeInfo {
            org_id,
            branch_id,
            bot_id,
            visibility: scope_kind.as_str().to_string(),
            period: period.clone(),
            include_archived,
            viewer_id,
        };

        // The query is already tenant-scoped; the pure gate below re-checks
        // every row so visibility, period and archive rules cannot drift.
        let records: Vec<ObjectiveRecord> = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .order(okr_objectives::created_at.asc())
            .load(&mut conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let records: Vec<ObjectiveRecord> = records
            .into_iter()
            .filter(|record| {
                objective_in_export_scope(
                    record,
                    scope_kind,
                    &viewer_ids,
                    period.as_deref(),
                    include_archived,
                    org_id,
                    branch_id,
                    &actor,
                )
            })
            .collect();
        let objective_ids: Vec<Uuid> = records.iter().map(|record| record.id).collect();

        let key_results: Vec<KeyResultRecord> = if objective_ids.is_empty() {
            Vec::new()
        } else {
            okr_key_results::table
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .filter(okr_key_results::objective_id.eq_any(&objective_ids))
                .order(okr_key_results::created_at.asc())
                .load(&mut conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?
        };
        let key_result_ids: Vec<Uuid> = key_results.iter().map(|record| record.id).collect();
        let check_ins: Vec<CheckInRecord> = if key_result_ids.is_empty() {
            Vec::new()
        } else {
            okr_checkins::table
                .filter(okr_checkins::org_id.eq(org_id))
                .filter(okr_checkins::branch_id.eq(branch_id))
                .filter(okr_checkins::key_result_id.eq_any(&key_result_ids))
                .order(okr_checkins::created_at.asc())
                .load(&mut conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?
        };
        let grades = load_grades(&mut conn, org_id, branch_id, &objective_ids)?;

        let mut owner_ids: Vec<Uuid> = records.iter().map(|record| record.owner_id).collect();
        owner_ids.sort_unstable();
        owner_ids.dedup();
        let owners = load_owner_identifiers(&mut conn, &owner_ids)?;

        let mut key_results_by_objective: HashMap<Uuid, Vec<KeyResultRecord>> = HashMap::new();
        for key_result in key_results {
            key_results_by_objective
                .entry(key_result.objective_id)
                .or_default()
                .push(key_result);
        }
        let mut check_ins_by_key_result: HashMap<Uuid, Vec<CheckInRecord>> = HashMap::new();
        for check_in in check_ins {
            check_ins_by_key_result
                .entry(check_in.key_result_id)
                .or_default()
                .push(check_in);
        }

        let sources: Vec<ExportedObjectiveSource> = records
            .into_iter()
            .map(|record| {
                let key_results = key_results_by_objective
                    .remove(&record.id)
                    .unwrap_or_default();
                let mut check_ins: Vec<CheckInRecord> = Vec::new();
                for key_result in &key_results {
                    if let Some(history) = check_ins_by_key_result.remove(&key_result.id) {
                        check_ins.extend(history);
                    }
                }
                check_ins.sort_by_key(|check_in| check_in.created_at);
                let grade = grades.get(&(record.id, record.period.clone())).cloned();
                let owner = owners.get(&record.owner_id).cloned();
                ExportedObjectiveSource {
                    record,
                    key_results,
                    check_ins,
                    grade,
                    owner,
                }
            })
            .collect();

        let now = Utc::now();
        Ok::<_, GoalsError>(LoadedExport {
            sources,
            scope: export_scope,
            exported_at: now,
            today: now.date_naive(),
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    let envelope = assemble_envelope(
        loaded.scope,
        loaded.exported_at,
        loaded.today,
        loaded.sources,
    );
    let body = match format {
        ExportFormat::Json => serde_json::to_string_pretty(&envelope)
            .map_err(|error| GoalsError::Database(error.to_string()))?,
        ExportFormat::Csv => render_csv(&envelope)?,
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-goals-export-schema-version",
        HeaderValue::from_str(&GOALS_EXPORT_SCHEMA_VERSION.to_string())
            .map_err(|_| GoalsError::Validation("invalid export header".to_string()))?,
    );
    headers.insert(
        "x-goals-export-scope",
        HeaderValue::from_str(scope_kind.as_str())
            .map_err(|_| GoalsError::Validation("invalid export header".to_string()))?,
    );
    headers.insert(
        "x-goals-export-shape",
        HeaderValue::from_static(format.shape_header()),
    );
    headers.insert(
        "x-goals-export-counts",
        HeaderValue::from_str(&format!(
            "objectives={};key_results={};check_ins={};alignment={}",
            envelope.counts.objectives,
            envelope.counts.key_results,
            envelope.counts.check_ins,
            envelope.counts.alignment_edges
        ))
        .map_err(|_| GoalsError::Validation("invalid export header".to_string()))?,
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"{}\"",
            export_file_name(&envelope.scope, format.as_str())
        ))
        .map_err(|_| GoalsError::Validation("invalid export filename".to_string()))?,
    );
    Ok((headers, body).into_response())
}
