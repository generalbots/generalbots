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
use crate::schema::xrm_contacts;
use crate::CrateState;

#[path = "contact_identity.rs"]
mod contact_identity;
use contact_identity::{find_person, ContactDedupe};
pub use contact_identity::CreateContactQuery;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

pub async fn create_contact(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<CreateContactQuery>,
    Json(req): Json<CreateContactRequest>,
) -> Result<(StatusCode, Json<XrmContact>), (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let email = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| e.to_lowercase());
    // #1441: retain the existing XRM email rule for callers that depend on it.
    // #4082: People explicitly asks to distinguish people using one mailbox.
    let existing = match query.dedupe {
        ContactDedupe::Person => {
            find_person(&mut conn, branch_id, &req, email.as_deref()).map_err(db_err)?
        }
        ContactDedupe::Email => match email.as_deref() {
            Some(mail) => find_by_email(&mut conn, branch_id, mail).await,
            None => None,
        },
    };
    if let Some(found) = existing {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "contact",
                entity_id: Some(found.id),
                action: "create_deduplicated",
                before: None,
                after: Some(serde_json::json!({ "email": found.email })),
                detail: None,
            },
        );
        return Ok((StatusCode::OK, Json(found)));
    }

    // #3328 — validate the category and inherit its default pipeline/stage.
    let category_slug = crate::categories::resolve_category(&mut conn, branch_id, req.category.as_deref())?;
    let (pipeline_id, stage_key) =
        crate::categories::inherit_pipeline(&mut conn, category_slug.as_deref(), branch_id);
    let id = Uuid::new_v4();
    let now = Utc::now();
    let mut custom_fields = merge_custom_fields("contact", None, req.custom_fields.as_ref())
        .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;
    if let Some(pipeline_id) = pipeline_id {
        custom_fields["pipeline_id"] = serde_json::json!(pipeline_id);
    }
    if let Some(stage_key) = stage_key {
        custom_fields["stage"] = serde_json::json!(stage_key);
    }

    let contact = XrmContact {
        id,
        org_id: workspace.org_id,
        bot_id: state.bot_for_branch(branch_id),
        branch_id,
        first_name: req.first_name,
        last_name: req.last_name,
        email: req.email,
        phone: req.phone,
        mobile: req.mobile,
        company: req.company,
        job_title: req.job_title,
        source: req.source,
        status: "active".to_string(),
        tags: req.tags.map(|v| v.into_iter().map(Some).collect()),
        custom_fields: Some(custom_fields),
        notes: req.notes,
        owner_id: None,
        pass_hash: None,
        created_at: now,
        updated_at: now,
        address_line1: req.address_line1,
        address_line2: None,
        city: req.city,
        state: req.state,
        postal_code: req.postal_code,
        country: req.country,
        category_slug,
    };

    diesel::insert_into(xrm_contacts::table)
        .values(&contact)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert error: {e}"),
            )
        })?;

    (state.trigger_contact_change)(&mut conn, id, "created", branch_id);

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "contact",
            entity_id: Some(id),
            action: "create",
            before: None,
            after: Some(serde_json::to_value(&contact).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );

    Ok((StatusCode::CREATED, Json(contact)))
}

async fn find_by_email(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    email: &str,
) -> Option<XrmContact> {
    xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(xrm_contacts::email.ilike(super::portfolio::escaped(email)))
        .first::<XrmContact>(conn)
        .ok()
}

pub async fn list_contacts(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<ListQuery>,
) -> Result<axum::response::Response, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    let limit = query.limit.unwrap_or(50).clamp(1, 1000);
    let offset = query.offset.unwrap_or(0).max(0);

    macro_rules! matching {
        ($source:expr) => {{
            let mut q = $source.filter(xrm_contacts::branch_id.eq(branch_id)).into_boxed();
            if let Some(status) = &query.status {
                q = q.filter(xrm_contacts::status.eq(status.clone()));
            }
            if let Some(value) = query.search.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                let pattern = format!("%{}%", super::portfolio::escaped(value));
                q = q.filter(
                    xrm_contacts::first_name.ilike(pattern.clone())
                        .or(xrm_contacts::last_name.ilike(pattern.clone()))
                        .or(xrm_contacts::email.ilike(pattern.clone()))
                        .or(xrm_contacts::phone.ilike(pattern.clone()))
                        .or(xrm_contacts::mobile.ilike(pattern.clone()))
                        .or(xrm_contacts::company.ilike(pattern.clone()))
                        .or(xrm_contacts::job_title.ilike(pattern.clone()))
                        .or(diesel::dsl::sql::<diesel::sql_types::Text>(
                            "concat_ws(' ', first_name, last_name)"
                        ).ilike(pattern)),
                );
            }
            if let Some(category) = query.category.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                q = q.filter(xrm_contacts::category_slug.eq(category.to_string()));
            }
            q
        }};
    }
    let (groups, total) = super::portfolio::board_totals!(xrm_contacts, matching, headers, conn);
    let contacts = matching!(xrm_contacts::table)
        .order((xrm_contacts::created_at.desc(), xrm_contacts::id.desc()))
        .limit(limit)
        .offset(offset)
        .load::<XrmContact>(&mut conn)
        .map_err(db_err)?;
    Ok(super::portfolio::page(contacts, groups, total))
}

pub async fn get_contact(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmContact>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let contact: XrmContact = xrm_contacts::table
        .filter(xrm_contacts::id.eq(id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Contact not found".to_string()))?;

    Ok(Json(contact))
}

/// `PUT /api/xrm/contacts/:id` — one statement, one audit row. The previous
/// field-by-field update ran a query per field and wrote no audit trail, so
/// "who changed this contact" was unanswerable (C5).
pub async fn update_contact(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateContactRequest>,
) -> Result<Json<XrmContact>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let before: XrmContact = xrm_contacts::table
        .filter(xrm_contacts::id.eq(id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Contact not found".to_string()))?;

    // #3079 — merge channel consent flags into custom_fields. A `false`
    // value is a real opt-out and must not be dropped by the optional fields
    // pattern used for the other columns. #3317 merges the typed editor's
    // custom fields first so unknown legacy keys survive.
    workspace.modify(before.owner_id)?;
    super::portfolio::check_revision(&headers, before.updated_at)?;
    let mut custom_fields = merge_custom_fields(
        "contact",
        before.custom_fields.as_ref(),
        req.custom_fields.as_ref(),
    )
    .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;
    for (key, flag) in [
        ("consent_email", req.consent_email),
        ("consent_sms", req.consent_sms),
        ("consent_whatsapp", req.consent_whatsapp),
    ] {
        if let Some(flag) = flag {
            custom_fields[key] = serde_json::json!(flag);
        }
    }

    let changed = diesel::update(
        xrm_contacts::table
            .filter(xrm_contacts::id.eq(id))
            .filter(xrm_contacts::branch_id.eq(branch_id))
            .filter(xrm_contacts::updated_at.eq(before.updated_at)),
    )
    .set((
        req.first_name
            .clone()
            .map(|v| xrm_contacts::first_name.eq(v)),
        req.last_name.clone().map(|v| xrm_contacts::last_name.eq(v)),
        req.email.clone().map(|v| xrm_contacts::email.eq(v)),
        req.phone.clone().map(|v| xrm_contacts::phone.eq(v)),
        req.mobile.clone().map(|v| xrm_contacts::mobile.eq(v)),
        req.company.clone().map(|v| xrm_contacts::company.eq(v)),
        req.job_title.clone().map(|v| xrm_contacts::job_title.eq(v)),
        req.status.clone().map(|v| xrm_contacts::status.eq(v)),
        req.tags.clone().map(|v| xrm_contacts::tags.eq(v)),
        req.notes.clone().map(|v| xrm_contacts::notes.eq(v)),
        req.owner_id.map(|v| xrm_contacts::owner_id.eq(v)),
        req.category
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| crate::categories::validate_category(&mut conn, branch_id, c))
            .transpose()?
            .map(|c| xrm_contacts::category_slug.eq(c)),
        xrm_contacts::custom_fields.eq(Some(custom_fields)),
        xrm_contacts::updated_at.eq(Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    if changed == 0 {
        return Err(super::portfolio::conflict());
    }

    (state.trigger_contact_change)(&mut conn, id, "updated", branch_id);

    let after: XrmContact = xrm_contacts::table
        .filter(xrm_contacts::id.eq(id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Contact not found".to_string()))?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "contact",
            entity_id: Some(id),
            action: "update",
            before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
            after: Some(serde_json::to_value(&after).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );

    Ok(Json(after))
}

/// `DELETE /api/xrm/contacts/:id` — snapshots the row into the audit trail
/// before removing it.
pub async fn delete_contact(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let before: Option<XrmContact> = xrm_contacts::table
        .filter(xrm_contacts::id.eq(id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .first(&mut conn)
        .ok();

    // #1441 C5 — destructive action restricted to the record owner or an admin.
    workspace.modify(before.as_ref().and_then(|c| c.owner_id))?;

    diesel::delete(
        xrm_contacts::table
            .filter(xrm_contacts::id.eq(id))
            .filter(xrm_contacts::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;

    (state.trigger_contact_change)(&mut conn, id, "deleted", branch_id);

    if let Some(row) = before {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "contact",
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
