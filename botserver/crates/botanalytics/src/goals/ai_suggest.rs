use super::*;

pub async fn ai_suggest(
    Json(_req): Json<AISuggestRequest>,
) -> Result<Json<Vec<AISuggestion>>, GoalsError> {
    let suggestions = vec![AISuggestion {
        objective: ObjectiveTemplate {
            title: "Improve customer satisfaction".to_string(),
            description: "Enhance customer experience across all touchpoints".to_string(),
        },
        key_results: vec![
            KeyResultTemplate {
                title: "Increase NPS score".to_string(),
                metric_type: MetricType::Number,
                suggested_target: Some(50.0),
            },
            KeyResultTemplate {
                title: "Reduce support ticket resolution time".to_string(),
                metric_type: MetricType::Number,
                suggested_target: Some(24.0),
            },
        ],
        rationale: "Customer satisfaction directly impacts retention and growth".to_string(),
    }];
    Ok(Json(suggestions))
}
pub async fn list_templates(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<Vec<GoalTemplate>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, _bot_id) = get_bot_context();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;

        okr_templates::table
            .filter(
                okr_templates::org_id
                    .eq(org_id)
                    .or(okr_templates::is_system.eq(true)),
            )
            .order(okr_templates::name.asc())
            .load::<TemplateRecord>(&mut conn)
            .map_err(|e| GoalsError::Database(e.to_string()))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let templates: Vec<GoalTemplate> = result
        .into_iter()
        .map(|t| {
            let objective_template: ObjectiveTemplate =
                serde_json::from_value(t.objective_template).unwrap_or(ObjectiveTemplate {
                    title: String::new(),
                    description: String::new(),
                });
            let key_result_templates: Vec<KeyResultTemplate> =
                match serde_json::from_value(t.key_result_templates) {
                    Ok(templates) => templates,
                    Err(error) => {
                        log::warn!(
                            "template {} has invalid key_result_templates: {error}",
                            t.id
                        );
                        Vec::new()
                    }
                };

            GoalTemplate {
                id: t.id,
                organization_id: t.org_id,
                name: t.name,
                description: t.description,
                category: t.category,
                objective_template,
                key_result_templates,
                is_system: t.is_system,
                created_at: t.created_at,
            }
        })
        .collect();

    Ok(Json(templates))
}
pub fn configure_goals_routes() -> Router<(Arc<DbPool>, GetBotContextFn)> {
    Router::new()
        .route(
            "/api/goals/objectives",
            get(list_objectives).post(create_objective),
        )
        .route(
            "/api/goals/objectives/:id",
            get(get_objective)
                .put(update_objective)
                .delete(delete_objective),
        )
        // #3249 — reversible lifecycle: archive hides the objective from the
        // active views without deleting anything, restore brings it back whole.
        .route("/api/goals/objectives/:id/archive", post(archive_objective))
        .route("/api/goals/objectives/:id/restore", post(restore_objective))
        .route(
            "/api/goals/objectives/:id/key-results",
            get(list_key_results).post(create_key_result),
        )
        // #3221 — first read of the key result itself, with its audit feed.
        .route(
            "/api/goals/key-results/:id",
            get(get_key_result)
                .put(update_key_result)
                .delete(delete_key_result),
        )
        .route(
            "/api/goals/key-results/:id/check-in",
            get(check_in_form).post(create_check_in),
        )
        .route(
            "/api/goals/key-results/:id/history",
            get(get_check_in_history),
        )
        // #3248 — grading: derive the 0–1 score from the key results, read a
        // pace-derived suggestion, and store a validated manual override.
        .route(
            "/api/goals/objectives/:id/grade",
            get(get_objective_grade).put(set_objective_grade),
        )
        .route(
            "/api/goals/key-results/:id/grade",
            get(get_key_result_grade),
        )
        // #3216 — live metric sources: attach/clear the SQL that feeds a key
        // result, and run it now ("Sync now"). SQL is admin-only.
        .route(
            "/api/goals/key-results/:id/source",
            axum::routing::put(configure_key_result_source).delete(clear_key_result_source),
        )
        .route(
            "/api/goals/key-results/:id/refresh",
            post(refresh_key_result_source),
        )
        // #3221 — audit trail and collaboration.
        .route("/api/goals/activity", get(list_activity))
        // #3218 — one goal picker for every suite activity: the link is an
        // `entity_links` row (source = activity, target = goal), so the
        // Related panel and the picker render the same record.
        .route(
            "/api/goals/links",
            get(list_goal_links)
                .post(create_goal_link)
                .delete(delete_goal_link),
        )
        .route(
            "/api/goals/comments",
            get(list_comments).post(create_comment),
        )
        .route("/api/goals/comments/:id", delete(delete_comment))
        .route("/api/goals/dashboard", get(get_dashboard))
        // #3217 — thresholds, reminders and the weekly digest. Rule changes are
        // admin-only inside the handlers; every query is branch-scoped.
        .route(
            "/api/goals/alert-rules",
            get(list_alert_rules).put(upsert_alert_rule),
        )
        .route("/api/goals/alert-rules/:id", delete(delete_alert_rule))
        .route("/api/goals/alerts", get(list_goal_alerts))
        .route("/api/goals/alerts/:id/ack", post(ack_goal_alert))
        .route("/api/goals/alerts/evaluate", post(evaluate_goal_alerts))
        .route("/api/goals/digest", get(goals_digest))
        .route("/api/goals/alignment", get(get_alignment))
        .route("/api/goals/templates", get(list_templates))
        .route("/api/goals/ai/suggest", post(ai_suggest))
        // #3214 — CSV/JSON import with a dry-run report, idempotent upsert by
        // source key, and an undo token that deletes only what the batch made.
        .route("/api/goals/import", post(import_goals))
        .route("/api/goals/import/undo", post(undo_import))
        // #3255 — export objectives, key results, check-in history, alignment
        // and scores as JSON (round-trip) or one flat CSV (review).
        .route("/api/goals/export", get(export_goals))
}
