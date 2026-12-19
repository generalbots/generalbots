//! #3328 — the XRM category taxonomy. Eleven canonical categories describe
//! the eXtended relationship model; a category changes the field schema and the
//! default pipeline, never the table shape.
//!
//! The catalogue is global (`branch_id` = nil) so every branch shares the same
//! slugs; an admin may edit the `field_schema` of a category.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::xrm_categories;
use crate::CrateState;

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_categories)]
pub struct XrmCategory {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub slug: String,
    pub label: String,
    pub parent_id: Option<Uuid>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i32,
    pub applies_to: String,
    pub field_schema: serde_json::Value,
    pub default_pipeline_id: Option<Uuid>,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// The exact seeded slugs; a new record may only reference one of these (or a
/// branch-created extension stored in `xrm_categories`).
pub const CANONICAL_CATEGORIES: &[&str] = &[
    "investor_fund",
    "investor_angel",
    "accelerator",
    "partner",
    "customer",
    "media",
    "program",
    "platform",
    "lead",
    "vendor",
    "other",
];

/// Maps the legacy `kind` / `contact_type` values to the canonical slug.
pub fn canonical_slug(raw: &str) -> Option<&'static str> {
    let value = raw.trim().to_ascii_lowercase();
    let slug = match value.as_str() {
        "fund" | "capital" | "investor" => "investor_fund",
        "angel" | "angel_network" => "investor_angel",
        "accelerator" | "startup-program" => "accelerator",
        "partner" | "channel" => "partner",
        "customer" => "customer",
        "media" | "press" => "media",
        "programme" | "gov_program" | "grant_program" | "credits_program"
        | "open-source-program" => "program",
        "app_store" | "review_site" | "software_directory" | "package_manager" | "marketplace" => {
            "platform"
        }
        "lead" => "lead",
        "vendor" | "supplier" => "vendor",
        "other" | "warehouse" => "other",
        _ => return None,
    };
    Some(slug)
}

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

/// Validates a category slug against the catalogue. Returns the canonical slug
/// or `422` when the category does not exist.
pub fn validate_category(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    raw: &str,
) -> Result<String, (StatusCode, String)> {
    let candidate = canonical_slug(raw).unwrap_or(raw.trim());
    if candidate.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "category is required".to_string(),
        ));
    }
    let exists: i64 = xrm_categories::table
        .filter(xrm_categories::slug.eq(candidate))
        .filter(xrm_categories::branch_id.eq_any([branch_id, Uuid::nil()]))
        .filter(xrm_categories::is_active.eq(true))
        .count()
        .get_result(conn)
        .map_err(db_err)?;
    if exists == 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("unknown category '{raw}'"),
        ));
    }
    Ok(candidate.to_string())
}

/// Resolves an optional request category to its canonical slug.
pub fn resolve_category(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    raw: Option<&str>,
) -> Result<Option<String>, (StatusCode, String)> {
    match raw.map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => validate_category(conn, branch_id, value).map(Some),
        None => Ok(None),
    }
}

/// The pipeline a new record inherits from its category: `(pipeline_id,
/// first_stage_key)`. `None` for an uncategorised record.
pub fn inherit_pipeline(
    conn: &mut diesel::PgConnection,
    slug: Option<&str>,
    branch_id: Uuid,
) -> (Option<Uuid>, Option<String>) {
    let Some(slug) = slug else {
        return (None, None);
    };
    let Some(pipeline_id) = default_pipeline_id(conn, slug) else {
        return (None, None);
    };
    let stage = first_stage_key(conn, pipeline_id, branch_id);
    (Some(pipeline_id), stage)
}

/// The category's `field_schema.fields` array, used by the detail drawer.
pub fn field_schema(
    conn: &mut diesel::PgConnection,
    slug: Option<&str>,
) -> Option<serde_json::Value> {
    let slug = slug?;
    xrm_categories::table
        .filter(xrm_categories::slug.eq(slug))
        .select(xrm_categories::field_schema)
        .first::<serde_json::Value>(conn)
        .ok()
        .and_then(|schema| schema.get("fields").cloned())
}

/// The category's default pipeline id, if one is configured.
pub fn default_pipeline_id(
    conn: &mut diesel::PgConnection,
    slug: &str,
) -> Option<Uuid> {
    xrm_categories::table
        .filter(xrm_categories::slug.eq(slug))
        .select(xrm_categories::default_pipeline_id)
        .first::<Option<Uuid>>(conn)
        .ok()
        .flatten()
}

/// Branch-aware category default pipeline: a branch row shadows the global
/// catalogue row of the same slug (including an explicit empty override).
pub fn default_pipeline_id_for(
    conn: &mut diesel::PgConnection,
    slug: &str,
    branch_id: Uuid,
) -> Option<Uuid> {
    let rows: Vec<(Uuid, Option<Uuid>)> = xrm_categories::table
        .filter(xrm_categories::slug.eq(slug))
        .filter(
            xrm_categories::branch_id
                .eq(branch_id)
                .or(xrm_categories::branch_id.eq(Uuid::nil())),
        )
        .select((xrm_categories::branch_id, xrm_categories::default_pipeline_id))
        .load(conn)
        .ok()?;
    match rows.iter().find(|(row_branch, _)| *row_branch == branch_id) {
        Some((_, pipeline_id)) => *pipeline_id,
        None => rows
            .iter()
            .find(|(row_branch, _)| *row_branch == Uuid::nil())
            .and_then(|(_, pipeline_id)| *pipeline_id),
    }
}

/// The first stage key/label of a pipeline (the stage a new record inherits).
pub fn first_stage_key(
    conn: &mut diesel::PgConnection,
    pipeline_id: Uuid,
    branch_id: Uuid,
) -> Option<String> {
    use crate::schema::xrm_pipeline_stages;
    xrm_pipeline_stages::table
        .filter(xrm_pipeline_stages::pipeline_id.eq(pipeline_id))
        .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
        .order(xrm_pipeline_stages::stage_order.asc())
        .select(xrm_pipeline_stages::name)
        .first::<String>(conn)
        .ok()
}

/// `GET /api/xrm/categories` — active categories, branch rows shadowing the
/// global catalogue of the same slug.
pub async fn list_categories(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
) -> Result<Json<Vec<XrmCategory>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let rows: Vec<XrmCategory> = xrm_categories::table
        .filter(
            xrm_categories::branch_id
                .eq(branch_id)
                .or(xrm_categories::branch_id.eq(Uuid::nil())),
        )
        .filter(xrm_categories::is_active.eq(true))
        .order((xrm_categories::sort_order.asc(), xrm_categories::slug.asc()))
        .load(&mut conn)
        .map_err(db_err)?;

    // A branch-specific row wins over the global row of the same slug.
    let mut seen = std::collections::HashSet::new();
    let mut deduped = Vec::with_capacity(rows.len());
    for row in rows.into_iter().filter(|r| r.branch_id != Uuid::nil()) {
        seen.insert(row.slug.clone());
        deduped.push(row);
    }
    for row in xrm_categories::table
        .filter(xrm_categories::branch_id.eq(Uuid::nil()))
        .filter(xrm_categories::is_active.eq(true))
        .order((xrm_categories::sort_order.asc(), xrm_categories::slug.asc()))
        .load::<XrmCategory>(&mut conn)
        .map_err(db_err)?
    {
        if !seen.contains(&row.slug) {
            deduped.push(row);
        }
    }
    deduped.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.slug.cmp(&b.slug)));
    Ok(Json(deduped))
}

/// `GET /api/xrm/categories/:slug`
pub async fn get_category(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(slug): Path<String>,
) -> Result<Json<XrmCategory>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    let row = xrm_categories::table
        .filter(xrm_categories::slug.eq(&slug))
        .filter(
            xrm_categories::branch_id
                .eq(branch_id)
                .or(xrm_categories::branch_id.eq(Uuid::nil())),
        )
        .order(xrm_categories::branch_id.desc())
        .first::<XrmCategory>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, format!("category '{slug}' not found")))?;
    Ok(Json(row))
}

#[derive(Debug, Deserialize)]
pub struct UpdateCategoryRequest {
    pub label: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: Option<i32>,
    pub applies_to: Option<String>,
    /// Full JSON object (`{"fields":[{key,label,type}]}`) the drawer renders.
    pub field_schema: Option<serde_json::Value>,
    pub is_active: Option<bool>,
}

/// `PUT /api/xrm/categories/:slug` — admin-only field-schema editor.
pub async fn update_category(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(slug): Path<String>,
    Json(req): Json<UpdateCategoryRequest>,
) -> Result<Json<XrmCategory>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    workspace.require_admin()?;

    // Catalogue rows use a global slug and are shared by every tenant.
    let target = xrm_categories::table
        .filter(xrm_categories::slug.eq(&slug))
        .filter(xrm_categories::branch_id.eq(branch_id))
        .select(xrm_categories::id)
        .first::<Uuid>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, format!("category '{slug}' not found")))?;

    diesel::update(xrm_categories::table.filter(xrm_categories::id.eq(target))
        .filter(xrm_categories::branch_id.eq(branch_id)))
        .set((
            req.label.map(|v| xrm_categories::label.eq(v)),
            req.color.map(|v| xrm_categories::color.eq(v)),
            req.icon.map(|v| xrm_categories::icon.eq(v)),
            req.sort_order.map(|v| xrm_categories::sort_order.eq(v)),
            req.applies_to.map(|v| xrm_categories::applies_to.eq(v)),
            req.field_schema
                .map(|v| xrm_categories::field_schema.eq(v)),
            req.is_active.map(|v| xrm_categories::is_active.eq(v)),
            xrm_categories::updated_at.eq(chrono::Utc::now()),
        ))
        .execute(&mut conn)
        .map_err(db_err)?;

    drop(conn);
    get_category(State(state), headers, principal, Path(slug)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_kind_maps_to_canonical_slug() {
        assert_eq!(canonical_slug("fund"), Some("investor_fund"));
        assert_eq!(canonical_slug("Capital"), Some("investor_fund"));
        assert_eq!(canonical_slug("angel_network"), Some("investor_angel"));
        assert_eq!(canonical_slug("startup-program"), Some("accelerator"));
        assert_eq!(canonical_slug("channel"), Some("partner"));
        assert_eq!(canonical_slug("press"), Some("media"));
        assert_eq!(canonical_slug("grant_program"), Some("program"));
        assert_eq!(canonical_slug("marketplace"), Some("platform"));
        assert_eq!(canonical_slug("supplier"), Some("vendor"));
        assert_eq!(canonical_slug("warehouse"), Some("other"));
        assert_eq!(canonical_slug("bogus"), None);
    }

    #[test]
    fn test_exactly_eleven_unique_categories() {
        assert_eq!(CANONICAL_CATEGORIES.len(), 11);
        let mut slugs: Vec<&str> = CANONICAL_CATEGORIES.to_vec();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), 11, "canonical slugs must be unique");
        assert!(slugs.contains(&"other"));
    }

    #[test]
    fn test_invalid_category_is_not_rejected_as_canonical() {
        // `validate_category` answers 422 for anything that is not a live row;
        // the pure mapping must already refuse unknown legacy values.
        assert_eq!(canonical_slug("not-a-category"), None);
        assert!(!CANONICAL_CATEGORIES.contains(&"not-a-category"));
    }

    #[test]
    fn test_migration_seeds_all_categories_and_backfills() {
        let up = include_str!("../../../migrations/6.9.39-xrm-categories-intel/up.sql");
        for slug in CANONICAL_CATEGORIES {
            assert!(up.contains(&format!("'{slug}'")), "missing seed for {slug}");
        }
        assert!(up.contains("UPDATE xrm_accounts"));
        assert!(up.contains("UPDATE xrm_contacts"));
        assert!(up.contains("legacy_kind"));
        assert!(up.contains("legacy_contact_type"));
    }
}
