//! `POST /api/goals/templates/:id/apply` (#3253).
//!
//! Applying a template is a **copy**, not a link: the objective and every key
//! result are inserted from the validated skeleton in one transaction, so a
//! later edit or delete of the template cannot change a goal that already
//! exists. The answer reports one typed row per created entity.
//!
//! Duplicate rule: the same template applied into the same period produces an
//! objective with the same title and period. A second apply is refused with
//! `409 template_already_applied` (naming the existing objective) unless the
//! caller sends `copy: true`, which creates an independent tree. A
//! transaction-scoped advisory lock serializes concurrent applies of the same
//! key, so the check and the insert cannot interleave.

use super::templates_store::load_scoped;
use super::templates_types::{ApplyOutcome, ApplyRow, ApplyTemplateRequest};
use super::*;
use axum::body::Bytes;

/// Resolve the bot of the branch on the connection the transaction holds.
fn bot_for_branch_in(conn: &mut PgConnection, branch_id: Uuid) -> Uuid {
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .select(botschema::bots::id)
        .first(conn)
        .unwrap_or(Uuid::nil())
}

/// Serialize applies that would create the same objective title+period.
fn lock_apply_key(conn: &mut PgConnection, key: &str) -> Result<(), TemplateError> {
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind::<diesel::sql_types::Text, _>(key)
        .execute(conn)
        .map(|_| ())
        .map_err(TemplateError::from)
}

/// Find an objective from a previous apply: same branch, period and title.
fn existing_apply(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    title: &str,
    period: &str,
) -> Result<Option<Uuid>, TemplateError> {
    okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::title.eq(title))
        .filter(okr_objectives::period.eq(period))
        .filter(okr_objectives::archived_at.is_null())
        .select(okr_objectives::id)
        .first(conn)
        .optional()
        .map_err(TemplateError::from)
}

/// `POST /api/goals/templates/:id/apply`
pub async fn apply_template(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(template_id): Path<Uuid>,
    body: Bytes,
) -> Result<Json<ApplyOutcome>, TemplateError> {
    let request: ApplyTemplateRequest = parse_optional_body(&body, "body")?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let owner_name = Some(user.username.clone());
    let owner_id = request.owner_id.unwrap_or(actor_id);
    let period_start = request.period_start;
    let period_end = request.period_end;
    let copy = request.copy;
    let today = Utc::now().date_naive();

    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        conn.transaction::<ApplyOutcome, TemplateError, _>(|conn| {
            let bot_id = bot_for_branch_in(conn, branch_id);
            ensure_system_templates(conn, org_id, branch_id, bot_id)?;
            let template = load_scoped(conn, org_id, branch_id, template_id)?;
            if !can_apply(
                template.is_system,
                template.org_id,
                template.branch_id,
                org_id,
                branch_id,
            ) {
                // Unreachable because `load_scoped` already scopes; kept as a
                // guard so a future read path cannot widen it silently.
                return Err(TemplateError::not_found(template_id));
            }
            let skeleton = decode_skeleton(
                &template.name,
                template.description.clone(),
                template.category.clone(),
                &template.objective_template,
                &template.key_result_templates,
            )?;
            let plan = build_apply_plan(&skeleton, &request, today)?;

            let lock_key = format!("{branch_id}:{}:{}", plan.period, plan.objective.title);
            lock_apply_key(conn, &lock_key)?;
            let existing =
                existing_apply(conn, org_id, branch_id, &plan.objective.title, &plan.period)?;
            if let ApplyDecision::Duplicate(objective_id) = decide_apply(existing, copy) {
                return Err(TemplateError::already_applied(
                    template_id,
                    objective_id,
                    &plan.period,
                ));
            }

            let now = Utc::now();
            let objective_record = ObjectiveRecord {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                owner_id,
                parent_id: None,
                title: plan.objective.title.clone(),
                description: Some(plan.objective.description.clone()),
                period: plan.period.clone(),
                period_start,
                period_end,
                status: "draft".to_string(),
                progress: BigDecimal::from(0),
                visibility: "team".to_string(),
                weight: BigDecimal::from(1),
                tags: plan
                    .objective
                    .tags
                    .iter()
                    .map(|tag| Some(tag.clone()))
                    .collect(),
                created_at: now,
                updated_at: now,
                branch_id,
                archived_at: None,
                // #3251 — a template has no level; the applied objective is
                // owner-based until a write promotes it.
                level: "individual".to_string(),
                department_id: None,
                team_id: None,
            };
            diesel::insert_into(okr_objectives::table)
                .values(&objective_record)
                .execute(conn)
                .map_err(TemplateError::from)?;

            let mut key_results = Vec::with_capacity(plan.key_results.len());
            for draft in &plan.key_results {
                let record = KeyResultRecord {
                    id: Uuid::new_v4(),
                    org_id,
                    bot_id,
                    objective_id: objective_record.id,
                    owner_id,
                    title: draft.title.clone(),
                    description: draft.description.clone(),
                    metric_type: draft.metric_type.to_str().to_string(),
                    start_value: decimal(draft.start_value),
                    target_value: decimal(draft.target_value),
                    current_value: decimal(draft.start_value),
                    unit: draft.unit.clone(),
                    weight: BigDecimal::try_from(f64::from(draft.weight))
                        .unwrap_or_else(|_| BigDecimal::from(1)),
                    status: "not_started".to_string(),
                    due_date: None,
                    scoring_type: draft.scoring_type.as_str().to_string(),
                    created_at: now,
                    updated_at: now,
                    branch_id,
                };
                diesel::insert_into(okr_key_results::table)
                    .values(&record)
                    .execute(conn)
                    .map_err(TemplateError::from)?;
                key_results.push(record_to_key_result(record));
            }

            // Usage is bookkeeping, not a permission: the increment shares the
            // transaction so a failed insert never inflates the counter, and it
            // is scoped to the caller's own row (a seeded row is copied per
            // organization, never mutated across tenants).
            let incremented = diesel::update(
                okr_templates::table
                    .find(template_id)
                    .filter(okr_templates::org_id.eq(org_id)),
            )
            .set(okr_templates::usage_count.eq(okr_templates::usage_count + 1))
            .execute(conn)
            .map_err(TemplateError::from)?;

            let mut objective = record_to_objective(objective_record);
            objective.owner_name = owner_name.clone();
            let mut rows = vec![ApplyRow {
                kind: "objective",
                index: 0,
                id: objective.id,
                code: "created",
            }];
            rows.extend(
                key_results
                    .iter()
                    .enumerate()
                    .map(|(index, key_result)| ApplyRow {
                        kind: "key_result",
                        index,
                        id: key_result.id,
                        code: "created",
                    }),
            );
            let usage_count = if incremented > 0 {
                template.usage_count + 1
            } else {
                template.usage_count
            };
            Ok(ApplyOutcome {
                code: "applied",
                template_id,
                objective_id: objective.id,
                period: plan.period,
                objective,
                key_results,
                usage_count,
                rows,
            })
        })
    })
    .await
    .map_err(|error| TemplateError::database(error))??;

    log::info!(
        "Applied goals template: {template_id} -> objective {} ({} rows)",
        outcome.objective_id,
        outcome.rows.len()
    );
    Ok(Json(outcome))
}

/// `f64` to the stored numeric, defaulting to zero on a non-representable
/// value (validation already rejected non-finite numbers).
fn decimal(value: f64) -> BigDecimal {
    BigDecimal::try_from(value).unwrap_or_else(|_| BigDecimal::from(0))
}
