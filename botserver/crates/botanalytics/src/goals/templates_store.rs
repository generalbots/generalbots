//! Storage layer of the template library (#3253).
//!
//! Reads and writes touch **only** `okr_templates`: an applied objective is a
//! copy of the skeleton, not a link, so editing or deleting the template can
//! never change or remove what was already applied. The test suite asserts
//! that structurally on this file's source.
//!
//! Every query is scoped by `branch_id` and by `org_id` (except the seeded
//! `is_system` rows, which are a global read-only library). A row from another
//! tenant therefore answers `404 template_not_found` instead of leaking.

use super::*;

/// Build the published discovery object from a stored row plus its skeleton.
pub(crate) fn publish(record: TemplateRecord) -> GoalTemplate {
    let decoded = decode_skeleton(
        &record.name,
        record.description.clone(),
        record.category.clone(),
        &record.objective_template,
        &record.key_result_templates,
    );
    let (period_kind, tags, objective, key_results) = match decoded {
        Ok(skeleton) => (
            skeleton.period_kind,
            skeleton.tags,
            skeleton.objective,
            skeleton.key_results,
        ),
        Err(error) => {
            // A legacy row with a broken skeleton must not take the whole
            // gallery down; it is still listed, with its title only.
            log::warn!(
                "goals template {} has an unreadable skeleton: {error:?}",
                record.id
            );
            (
                PeriodKind::Quarter,
                Vec::new(),
                ObjectiveTemplate {
                    title: record.name.clone(),
                    description: record.description.clone().unwrap_or_default(),
                },
                Vec::new(),
            )
        }
    };
    GoalTemplate {
        id: record.id,
        organization_id: record.org_id,
        name: record.name,
        description: record.description,
        category: record.category,
        objective_template: objective,
        key_result_templates: key_results,
        is_system: record.is_system,
        created_at: record.created_at,
        period_kind,
        tags,
        usage_count: record.usage_count,
        created_by: record.created_by,
        updated_at: record.updated_at,
    }
}

/// The rows a member may see: their own branch's rows plus the seeded library.
pub(crate) fn list_rows(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<TemplateRecord>, TemplateError> {
    okr_templates::table
        .filter(okr_templates::branch_id.eq(branch_id))
        .filter(
            okr_templates::org_id
                .eq(org_id)
                .or(okr_templates::is_system.eq(true)),
        )
        .order((okr_templates::is_system.desc(), okr_templates::name.asc()))
        .load::<TemplateRecord>(conn)
        .map_err(TemplateError::from)
}

/// Load one template inside the caller's scope. Absent, deleted and foreign
/// rows all answer the same typed 404.
pub(crate) fn load_scoped(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<TemplateRecord, TemplateError> {
    find_scoped(conn, org_id, branch_id, template_id)?
        .ok_or_else(|| TemplateError::not_found(template_id))
}

/// The same read as [`load_scoped`], but absence is an ordinary `None`
/// (the idempotent delete needs to tell "already gone" from "forbidden").
pub(crate) fn find_scoped(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<Option<TemplateRecord>, TemplateError> {
    okr_templates::table
        .find(template_id)
        .filter(okr_templates::branch_id.eq(branch_id))
        .filter(
            okr_templates::org_id
                .eq(org_id)
                .or(okr_templates::is_system.eq(true)),
        )
        .first::<TemplateRecord>(conn)
        .optional()
        .map_err(TemplateError::from)
}

/// Insert a template row and return it as stored (`created_at`/`updated_at`
/// come from the caller, so the answer needs no second read).
pub(crate) fn insert_row(
    conn: &mut PgConnection,
    record: &TemplateRecord,
) -> Result<(), TemplateError> {
    diesel::insert_into(okr_templates::table)
        .values(record)
        .execute(conn)
        .map_err(TemplateError::from)?;
    Ok(())
}

/// Overwrite the editable columns of one org template.
pub(crate) fn update_row(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    template_id: Uuid,
    skeleton: &TemplateSkeleton,
    now: DateTime<Utc>,
) -> Result<TemplateRecord, TemplateError> {
    let (objective_template, key_result_templates) = encode_skeleton(skeleton);
    let changed = diesel::update(
        okr_templates::table
            .find(template_id)
            .filter(okr_templates::org_id.eq(org_id))
            .filter(okr_templates::branch_id.eq(branch_id))
            .filter(okr_templates::is_system.eq(false)),
    )
    .set((
        okr_templates::name.eq(&skeleton.name),
        okr_templates::description.eq(skeleton.description.clone()),
        okr_templates::category.eq(skeleton.category.clone()),
        okr_templates::objective_template.eq(objective_template),
        okr_templates::key_result_templates.eq(key_result_templates),
        okr_templates::updated_at.eq(now),
    ))
    .execute(conn)
    .map_err(TemplateError::from)?;
    if changed == 0 {
        return Err(TemplateError::not_found(template_id));
    }
    load_owned(conn, org_id, branch_id, template_id)
}

/// A strictly tenant-owned row (never a system row from another org).
fn load_owned(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<TemplateRecord, TemplateError> {
    okr_templates::table
        .find(template_id)
        .filter(okr_templates::org_id.eq(org_id))
        .filter(okr_templates::branch_id.eq(branch_id))
        .first::<TemplateRecord>(conn)
        .optional()
        .map_err(TemplateError::from)?
        .ok_or_else(|| TemplateError::not_found(template_id))
}

/// Delete one org template. Applied objectives are untouched: they live in
/// `okr_objectives` and are not referenced by this table.
pub(crate) fn delete_row(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    template_id: Uuid,
) -> Result<usize, TemplateError> {
    diesel::delete(
        okr_templates::table
            .find(template_id)
            .filter(okr_templates::org_id.eq(org_id))
            .filter(okr_templates::branch_id.eq(branch_id))
            .filter(okr_templates::is_system.eq(false)),
    )
    .execute(conn)
    .map_err(TemplateError::from)
}

/// How many seeded rows this branch already has.
pub(crate) fn count_system(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<i64, TemplateError> {
    okr_templates::table
        .filter(okr_templates::org_id.eq(org_id))
        .filter(okr_templates::branch_id.eq(branch_id))
        .filter(okr_templates::is_system.eq(true))
        .count()
        .get_result(conn)
        .map_err(TemplateError::from)
}
