//! HTTP handlers of the template library (#3253): list, create, edit, delete.
//!
//! The order is deliberate and identical in every write path:
//!
//! 1. **Authorize** — the row must be in the caller's org/branch (a foreign id
//!    is a typed 404, never a hint that it exists).
//! 2. **Validate the whole skeleton** — before the transaction opens, so a bad
//!    body cannot leave a partial write behind.
//! 3. **Write one row** — a template has no children; an apply copies the
//!    skeleton into `okr_objectives`/`okr_key_results`, so delete/edit here
//!    can never touch a goal that was already created.
//!
//! Seeded rows (`is_system`) are readable and applicable everywhere and are
//! refused with `409 template_system_read_only` on edit and delete.

use super::templates_store::{
    delete_row, find_scoped, insert_row, list_rows, load_scoped, publish, update_row,
};
use super::templates_types::{DeleteOutcome, SaveTemplateRequest, UpdateTemplateRequest};
use super::*;
use axum::body::Bytes;
use axum::http::StatusCode;

/// The bot a new template row belongs to, resolved on the connection the write
/// already holds.
fn bot_for_branch_in(conn: &mut PgConnection, branch_id: Uuid) -> Uuid {
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .select(botschema::bots::id)
        .first(conn)
        .unwrap_or(Uuid::nil())
}

/// `GET /api/goals/templates` — the gallery, seeded on first read.
pub async fn list_templates(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<Vec<GoalTemplate>>, TemplateError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();

    let templates = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        conn.transaction::<Vec<GoalTemplate>, TemplateError, _>(|conn| {
            let bot_id = bot_for_branch_in(conn, branch_id);
            ensure_system_templates(conn, org_id, branch_id, bot_id)?;
            Ok(list_rows(conn, org_id, branch_id)?
                .into_iter()
                .map(publish)
                .collect())
        })
    })
    .await
    .map_err(|error| TemplateError::database(error))??;

    Ok(Json(templates))
}

/// `POST /api/goals/templates` — create an org template.
pub async fn create_template(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    body: Bytes,
) -> Result<(StatusCode, Json<GoalTemplate>), TemplateError> {
    let request: SaveTemplateRequest = parse_body(&body, "body")?;
    let skeleton = validate_save(&request)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let created_by = (actor_id != Uuid::nil()).then_some(actor_id);
    let template_id = Uuid::new_v4();
    let now = Utc::now();

    let stored = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        conn.transaction::<TemplateRecord, TemplateError, _>(|conn| {
            let (objective_template, key_result_templates) = encode_skeleton(&skeleton);
            let record = TemplateRecord {
                id: template_id,
                org_id,
                bot_id: bot_for_branch_in(conn, branch_id),
                name: skeleton.name.clone(),
                description: skeleton.description.clone(),
                category: skeleton.category.clone(),
                objective_template,
                key_result_templates,
                is_system: false,
                usage_count: 0,
                created_by,
                created_at: now,
                updated_at: now,
                branch_id,
            };
            insert_row(conn, &record)?;
            Ok(record)
        })
    })
    .await
    .map_err(|error| TemplateError::database(error))??;

    log::info!(
        "Created goals template: {} ({template_id}) by {actor_id}",
        stored.name
    );
    Ok((StatusCode::CREATED, Json(publish(stored))))
}

/// `PUT /api/goals/templates/:id` — edit an org template (creator or admin).
pub async fn update_template(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(template_id): Path<Uuid>,
    body: Bytes,
) -> Result<Json<GoalTemplate>, TemplateError> {
    let request: UpdateTemplateRequest = parse_body(&body, "body")?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();

    let stored = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        conn.transaction::<TemplateRecord, TemplateError, _>(|conn| {
            let record = load_scoped(conn, org_id, branch_id, template_id)?;
            ensure_editable(&record, actor_id, is_admin)?;
            // Re-read and re-validate the merged skeleton before writing, so
            // one bad field keeps the old row intact.
            let current = decode_skeleton(
                &record.name,
                record.description.clone(),
                record.category.clone(),
                &record.objective_template,
                &record.key_result_templates,
            )?;
            let skeleton = merge_update(&current, &request)?;
            update_row(conn, org_id, branch_id, template_id, &skeleton, Utc::now())
        })
    })
    .await
    .map_err(|error| TemplateError::database(error))??;

    log::info!("Updated goals template: {} ({template_id})", stored.name);
    Ok(Json(publish(stored)))
}

/// `DELETE /api/goals/templates/:id` — idempotent delete of an org template.
pub async fn delete_template(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(template_id): Path<Uuid>,
) -> Result<Json<DeleteOutcome>, TemplateError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();

    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        conn.transaction::<DeleteOutcome, TemplateError, _>(|conn| {
            let Some(record) = find_scoped(conn, org_id, branch_id, template_id)? else {
                return Ok(DeleteOutcome {
                    template_id,
                    code: "already_deleted",
                    deleted: false,
                });
            };
            ensure_editable(&record, actor_id, is_admin)?;
            delete_row(conn, org_id, branch_id, template_id)?;
            Ok(DeleteOutcome {
                template_id,
                code: "deleted",
                deleted: true,
            })
        })
    })
    .await
    .map_err(|error| TemplateError::database(error))??;

    log::info!(
        "Deleted goals template: {template_id} (deleted={})",
        outcome.deleted
    );
    Ok(Json(outcome))
}

/// Seed rows are immutable; otherwise only the creator or an admin may change
/// a template.
fn ensure_editable(
    record: &TemplateRecord,
    actor_id: Uuid,
    is_admin: bool,
) -> Result<(), TemplateError> {
    if record.is_system {
        return Err(TemplateError::system_read_only(record.id));
    }
    if !can_edit(record.created_by, actor_id, is_admin, record.is_system) {
        return Err(TemplateError::not_owner(record.id));
    }
    Ok(())
}
