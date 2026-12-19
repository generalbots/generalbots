//! #1441 — accounts CRUD. `PUT /api/xrm/accounts/:id` was missing entirely
//! (the suite could only create, read and delete), so account edits were
//! impossible from the XRM app; every mutation here is now audited (#1441 P2)
//! and creation dedupes by name inside the branch (A2).

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::custom_fields::merge_custom_fields;
use crate::models::*;
use crate::requests::*;
use crate::schema::{xrm_accounts, xrm_deals};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

/// A single record lookup answers 404 only when the row genuinely does not
/// exist inside the caller's branch. Mapping every diesel error to 404 used to
/// hide row-decoding failures (e.g. a `NUMERIC` money column against an `f64`
/// model) behind a misleading "not found".
fn not_found_or_500(
    result: Result<XrmAccount, diesel::result::Error>,
) -> Result<XrmAccount, (StatusCode, String)> {
    use diesel::result::Error as DieselError;
    match result {
        Ok(row) => Ok(row),
        Err(DieselError::NotFound) => Err((StatusCode::NOT_FOUND, "Account not found".to_string())),
        Err(e) => {
            log::error!("[xrm] account lookup failed: {e}");
            Err(db_err(e))
        }
    }
}

/// `POST /api/xrm/accounts` — find-or-create by name so the same company is
/// never duplicated by two captures (A2).
pub async fn create_account(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Json(req): Json<CreateAccountRequest>,
) -> Result<Json<XrmAccount>, (StatusCode, String)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    if let Some(existing) = find_by_name(&mut conn, branch_id, name).await {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "account",
                entity_id: Some(existing.id),
                action: "create_deduplicated",
                before: None,
                after: Some(serde_json::json!({ "name": existing.name })),
                detail: None,
            },
        );
        return Ok(Json(existing));
    }

    // #3064 — the same domain under a different display name used to create
    // a second account in the branch. Treat the normalized host as the
    // business identity and return the existing record instead.
    if let Some(existing) =
        find_by_website_domain(&mut conn, branch_id, req.website.as_deref()).await
    {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "account",
                entity_id: Some(existing.id),
                action: "create_deduplicated_domain",
                before: None,
                after: Some(serde_json::json!({ "website": existing.website })),
                detail: None,
            },
        );
        return Ok(Json(existing));
    }

    // #3328 — a category is validated against the catalogue and the record
    // inherits its default pipeline/stage.
    let category_slug = crate::categories::resolve_category(&mut conn, branch_id, req.category.as_deref())?;
    let (pipeline_id, stage_key) =
        crate::categories::inherit_pipeline(&mut conn, category_slug.as_deref(), branch_id);
    let id = Uuid::new_v4();
    let now = Utc::now();
    let mut custom_fields = merge_custom_fields("account", None, req.custom_fields.as_ref())
        .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;
    if let Some(pipeline_id) = pipeline_id {
        custom_fields["pipeline_id"] = serde_json::json!(pipeline_id);
    }
    if let Some(stage_key) = stage_key {
        custom_fields["stage"] = serde_json::json!(stage_key);
    }
    let account = XrmAccount {
        id,
        org_id: workspace.org_id,
        bot_id: state.bot_for_branch(branch_id),
        branch_id,
        name: name.to_string(),
        industry: req.industry,
        website: req.website,
        phone: req.phone,
        email: req.email,
        owner_id: None,
        created_at: now,
        updated_at: now,
        employees_count: req.employees_count,
        annual_revenue: req.annual_revenue,
        address_line1: req.address_line1,
        address_line2: req.address_line2,
        city: req.city,
        state: req.state,
        postal_code: req.postal_code,
        country: req.country,
        description: req.description,
        tags: req.tags.map(|v| v.into_iter().map(Some).collect()),
        custom_fields: Some(custom_fields),
        category_slug,
    };

    diesel::insert_into(xrm_accounts::table)
        .values(&account)
        .execute(&mut conn)
        .map_err(db_err)?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "account",
            entity_id: Some(id),
            action: "create",
            before: None,
            after: Some(serde_json::to_value(&account).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );
    Ok(Json(account))
}

async fn find_by_name(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    name: &str,
) -> Option<XrmAccount> {
    xrm_accounts::table
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .filter(xrm_accounts::name.ilike(super::portfolio::escaped(name)))
        .first::<XrmAccount>(conn)
        .ok()
}

fn normalize_domain(website: &str) -> Option<String> {
    let lower = website.trim().to_ascii_lowercase();
    let without_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(lower.as_str());
    let host = without_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let host = host
        .strip_prefix("www.")
        .unwrap_or(host)
        .trim_end_matches('.');
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    Some(host.to_string())
}

async fn find_by_website_domain(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    website: Option<&str>,
) -> Option<XrmAccount> {
    let domain = normalize_domain(website?)?;
    xrm_accounts::table
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .filter(xrm_accounts::website.ilike(format!("%{}%", super::portfolio::escaped(&domain))))
        .load::<XrmAccount>(conn)
        .ok()?
        .into_iter()
        .find(|account| {
            account
                .website
                .as_deref()
                .and_then(normalize_domain)
                .as_deref()
                == Some(domain.as_str())
        })
}

pub async fn list_accounts(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<ListQuery>,
) -> Result<axum::response::Response, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    let limit = query.limit.unwrap_or(50).clamp(1, 1000);
    let offset = query.offset.unwrap_or(0).max(0);

    macro_rules! matching {
        ($source:expr) => {{
            let mut q = $source.filter(xrm_accounts::branch_id.eq(branch_id)).into_boxed();
            if let Some(value) = query.search.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                let pattern = format!("%{}%", super::portfolio::escaped(value));
                q = q.filter(
                    xrm_accounts::name.ilike(pattern.clone())
                        .or(xrm_accounts::industry.ilike(pattern.clone()))
                        .or(xrm_accounts::phone.ilike(pattern.clone()))
                        .or(xrm_accounts::email.ilike(pattern.clone()))
                        .or(xrm_accounts::website.ilike(pattern)),
                );
            }
            if let Some(category) = query.category.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                q = q.filter(xrm_accounts::category_slug.eq(category.to_string()));
            }
            q
        }};
    }
    let (groups, total) = super::portfolio::board_totals!(xrm_accounts, matching, headers, conn);
    let accounts = matching!(xrm_accounts::table)
        .order((xrm_accounts::created_at.desc(), xrm_accounts::id.desc()))
        .limit(limit)
        .offset(offset)
        .load::<XrmAccount>(&mut conn)
        .map_err(db_err)?;
    Ok(super::portfolio::page(accounts, groups, total))
}

pub async fn get_account(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmAccount>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let account = not_found_or_500(
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(id))
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .first(&mut conn),
    )?;

    Ok(Json(account))
}

/// `PUT /api/xrm/accounts/:id` — partial update; only the fields present in
/// the request are written, and the whole row is snapshotted before/after.
pub async fn update_account(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAccountRequest>,
) -> Result<Json<XrmAccount>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let before = not_found_or_500(
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(id))
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .first(&mut conn),
    )?;

    workspace.modify(before.owner_id)?;
    super::portfolio::check_revision(&headers, before.updated_at)?;
    let custom_fields = merge_custom_fields(
        "account",
        before.custom_fields.as_ref(),
        req.custom_fields.as_ref(),
    )
    .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;

    let changed = diesel::update(
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(id))
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .filter(xrm_accounts::updated_at.eq(before.updated_at)),
    )
    .set((
        req.name
            .as_deref()
            .map(|n| xrm_accounts::name.eq(n.trim().to_string())),
        req.industry.clone().map(|v| xrm_accounts::industry.eq(v)),
        req.website.clone().map(|v| xrm_accounts::website.eq(v)),
        req.phone.clone().map(|v| xrm_accounts::phone.eq(v)),
        req.email.clone().map(|v| xrm_accounts::email.eq(v)),
        req.employees_count
            .map(|v| xrm_accounts::employees_count.eq(v)),
        req.annual_revenue
            .map(|v| xrm_accounts::annual_revenue.eq(v)),
        req.city.clone().map(|v| xrm_accounts::city.eq(v)),
        req.state.clone().map(|v| xrm_accounts::state.eq(v)),
        req.postal_code
            .clone()
            .map(|v| xrm_accounts::postal_code.eq(v)),
        req.country.clone().map(|v| xrm_accounts::country.eq(v)),
        req.description
            .clone()
            .map(|v| xrm_accounts::description.eq(v)),
        req.owner_id.map(|v| xrm_accounts::owner_id.eq(v)),
        req.tags.clone().map(|v| xrm_accounts::tags.eq(v)),
        req.category
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| crate::categories::validate_category(&mut conn, branch_id, c))
            .transpose()?
            .map(|c| xrm_accounts::category_slug.eq(c)),
        xrm_accounts::custom_fields.eq(Some(custom_fields)),
        xrm_accounts::updated_at.eq(Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    if changed == 0 {
        return Err(super::portfolio::conflict());
    }

    let after = not_found_or_500(
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(id))
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .first(&mut conn),
    )?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "account",
            entity_id: Some(id),
            action: "update",
            before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
            after: Some(serde_json::to_value(&after).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );
    Ok(Json(after))
}

pub async fn delete_account(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let before: Option<XrmAccount> = xrm_accounts::table
        .filter(xrm_accounts::id.eq(id))
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .first(&mut conn)
        .ok();

    // #1441 — an account still referenced by deals is refused with the count
    // instead of failing later on the `xrm_deals.account_id` foreign key (the
    // raw error surfaced as a 500 with no explanation).
    let linked_deals: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::account_id.eq(id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    if linked_deals > 0 {
        return Err((
            StatusCode::CONFLICT,
            format!("account backs {linked_deals} deal(s); delete or reassign them first"),
        ));
    }

    // #1441 C5 — destructive action restricted to the record owner or an admin.
    workspace.modify(before.as_ref().and_then(|a| a.owner_id))?;

    diesel::delete(
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(id))
            .filter(xrm_accounts::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;

    if let Some(row) = before {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "account",
                entity_id: Some(id),
                action: "delete",
                before: Some(serde_json::to_value(&row).unwrap_or(serde_json::Value::Null)),
                after: None,
                detail: None,
            },
        );
    }
    Ok(StatusCode::NO_CONTENT)
}
