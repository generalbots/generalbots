use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::custom_fields::merge_custom_fields;
use crate::models::*;
use crate::requests::*;
use crate::schema::{xrm_accounts, xrm_contacts, xrm_deals, xrm_pipeline_stages};
use crate::CrateState;

fn get_bot_context(state: &CrateState) -> Uuid {
    state.get_bot_context()
}

/// #2888 — Form-capture entry point. `site_branch` is resolved server-side by
/// the WebA handler from the site/form owner; it is never supplied by the
/// visitor. A nil branch is refused and a conflicting verified claim from a
/// different tenant is rejected before any write happens.
pub async fn create_lead_form_for_site(
    site_branch: Uuid,
    state: Arc<CrateState>,
    headers: HeaderMap,
    req: CreateLeadForm,
) -> Result<XrmDeal, (StatusCode, String)> {
    create_lead_form_scoped(state, headers, req, Some(site_branch)).await
}

pub async fn create_lead_form(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateLeadForm>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let lead = create_lead_form_scoped(state, headers, req, None).await?;
    Ok(Json(lead))
}

async fn create_lead_form_scoped(
    state: Arc<CrateState>,
    headers: HeaderMap,
    req: CreateLeadForm,
    site_branch: Option<Uuid>,
) -> Result<XrmDeal, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    // #2888 — with a site branch the tenant is fixed by the form owner; a
    // verified claim from another tenant is a mismatch, never an override.
    let branch_id = match site_branch {
        Some(site) => match crate::scope::branch_from_jwt(&headers, &mut conn) {
            Some(claim) if claim != site => {
                return Err((StatusCode::FORBIDDEN, "tenant mismatch".to_string()));
            }
            _ => site,
        },
        None => crate::scope::branch_from_jwt(&headers, &mut conn)
            .unwrap_or_else(|| get_bot_context(&state)),
    };
    if branch_id.is_nil() {
        return Err((StatusCode::CONFLICT, "form site has no tenant".to_string()));
    }
    let effective_branch_id = branch_id;
    let id = Uuid::new_v4();
    let now = Utc::now();

    let title = req
        .title
        .or_else(
            || match (req.first_name.as_deref(), req.last_name.as_deref()) {
                (Some(first), Some(last)) => Some(format!("{first} {last}")),
                (Some(first), None) => Some(first.to_string()),
                (None, Some(last)) => Some(last.to_string()),
                (None, None) => Some("New Lead".to_string()),
            },
        )
        .unwrap_or_else(|| "New Lead".to_string());

    // #1441 A1/A2 — the lead form captures the prospect's contact data, so it
    // must never be discarded: find-or-create the contact (dedupe by email,
    // branch-scoped) and the account (dedupe by company name), then link both
    // on the deal. Returns the created/attached ids on the lead.
    let contact_id = match req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        Some(email) => {
            let existing: Option<XrmContact> = xrm_contacts::table
                .filter(xrm_contacts::branch_id.eq(effective_branch_id))
                // ILIKE without wildcards = case-insensitive exact match (A2 dedupe)
                .filter(xrm_contacts::email.ilike(email))
                .first::<XrmContact>(&mut conn)
                .ok();
            match existing {
                Some(c) => Some(c.id),
                None => {
                    let cid = Uuid::new_v4();
                    let contact = XrmContact {
                        id: cid,
                        org_id: effective_branch_id,
                        bot_id: state.bot_for_branch(effective_branch_id),
                        branch_id: effective_branch_id,
                        first_name: req.first_name.clone(),
                        last_name: req.last_name.clone(),
                        email: Some(email.to_string()),
                        phone: req.phone.clone(),
                        mobile: None,
                        company: req.company.clone(),
                        job_title: req.job_title.clone(),
                        source: req.source.clone(),
                        status: "lead".to_string(),
                        tags: None,
                        custom_fields: None,
                        notes: None,
                        owner_id: None,
                        pass_hash: None,
                        created_at: now,
                        updated_at: now,
                        address_line1: None,
                        address_line2: None,
                        city: None,
                        state: None,
                        postal_code: None,
                        country: None,
                        category_slug: None,
                    };
                    diesel::insert_into(xrm_contacts::table)
                        .values(&contact)
                        .execute(&mut conn)
                        .map_err(|e| {
                            (
                                StatusCode::INTERNAL_SERVER_ERROR,
                                format!("Insert contact error: {e}"),
                            )
                        })?;
                    Some(cid)
                }
            }
        }
        None => None,
    };

    let account_id = match req
        .company
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        Some(company) => {
            let existing: Option<XrmAccount> = xrm_accounts::table
                .filter(xrm_accounts::branch_id.eq(effective_branch_id))
                .filter(xrm_accounts::name.ilike(company))
                .first::<XrmAccount>(&mut conn)
                .ok();
            match existing {
                Some(a) => Some(a.id),
                None => {
                    let aid = Uuid::new_v4();
                    let account = XrmAccount {
                        id: aid,
                        org_id: effective_branch_id,
                        bot_id: state.bot_for_branch(effective_branch_id),
                        branch_id: effective_branch_id,
                        name: company.to_string(),
                        industry: None,
                        website: None,
                        phone: None,
                        email: None,
                        owner_id: None,
                        created_at: now,
                        updated_at: now,
                        employees_count: None,
                        annual_revenue: None,
                        address_line1: None,
                        address_line2: None,
                        city: None,
                        state: None,
                        postal_code: None,
                        country: None,
                        description: None,
                        tags: None,
                        custom_fields: Some(serde_json::json!({})),
                        category_slug: None,
                    };
                    diesel::insert_into(xrm_accounts::table)
                        .values(&account)
                        .execute(&mut conn)
                        .map_err(|e| {
                            (
                                StatusCode::INTERNAL_SERVER_ERROR,
                                format!("Insert account error: {e}"),
                            )
                        })?;
                    Some(aid)
                }
            }
        }
        None => None,
    };

    let category_slug = crate::categories::resolve_category(&mut conn, effective_branch_id, req.category.as_deref())?;
    let (pipeline_id, stage_key) =
        crate::categories::inherit_pipeline(&mut conn, category_slug.as_deref(), effective_branch_id);
    let mut custom_fields = merge_custom_fields("lead", None, req.custom_fields.as_ref())
        .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;
    if let Some(pipeline_id) = pipeline_id {
        custom_fields["pipeline_id"] = serde_json::json!(pipeline_id);
    }
    if let Some(stage_key) = stage_key {
        custom_fields["stage"] = serde_json::json!(stage_key);
    }

    let lead = XrmDeal {
        id,
        org_id: effective_branch_id,
        bot_id: state.bot_for_branch(effective_branch_id),
        branch_id: effective_branch_id,
        contact_id,
        account_id,
        am_id: None,
        lead_id: None,
        title: Some(title),
        name: Some(String::new()),
        description: req.description,
        value: req.value,
        currency: Some(req.currency.unwrap_or_else(|| "USD".to_string())),
        stage_id: None,
        stage: Some("new".to_string()),
        probability: Some(10),
        source: req.source.clone(),
        segment_id: None,
        department_id: None,
        expected_close_date: None,
        actual_close_date: None,
        period: None,
        deal_date: None,
        owner_id: None,
        lost_reason: req.lost_reason,
        won: None,
        tags: None,
        custom_fields: Some(custom_fields),
        created_at: Some(now),
        updated_at: Some(now),
        closed_at: None,
        notes: None,
        category_slug: category_slug.clone(),
    };

    diesel::insert_into(xrm_deals::table)
        .values(&lead)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert lead error: {e}"),
            )
        })?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id: effective_branch_id,
            entity: "lead",
            entity_id: Some(id),
            action: "create",
            before: None,
            after: Some(serde_json::to_value(&lead).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );

    Ok(lead)
}

pub async fn create_lead(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateLeadRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));
    let category_slug = crate::categories::resolve_category(&mut conn, branch_id, req.category.as_deref())?;
    let (pipeline_id, stage_key) =
        crate::categories::inherit_pipeline(&mut conn, category_slug.as_deref(), branch_id);
    let mut custom_fields = serde_json::json!({});
    if let Some(pipeline_id) = pipeline_id {
        custom_fields["pipeline_id"] = serde_json::json!(pipeline_id);
    }
    if let Some(stage_key) = stage_key {
        custom_fields["stage"] = serde_json::json!(stage_key);
    }
    let id = Uuid::new_v4();
    let now = Utc::now();

    let expected_close = req
        .expected_close_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());

    let lead = XrmDeal {
        id,
        org_id: branch_id,
        bot_id: state.bot_for_branch(branch_id),
        branch_id,
        contact_id: req.contact_id,
        account_id: req.account_id,
        am_id: None,
        lead_id: None,
        title: Some(req.title),
        name: Some(String::new()),
        description: req.description,
        value: req.value,
        currency: req.currency.or(Some("USD".to_string())),
        stage_id: None,
        stage: Some("new".to_string()),
        probability: Some(10),
        source: req.source,
        segment_id: None,
        department_id: None,
        expected_close_date: expected_close,
        actual_close_date: None,
        period: None,
        deal_date: None,
        owner_id: None,
        lost_reason: None,
        won: None,
        tags: None,
        custom_fields: Some(custom_fields),
        created_at: Some(now),
        updated_at: Some(now),
        closed_at: None,
        notes: None,
        category_slug: category_slug.clone(),
    };

    diesel::insert_into(xrm_deals::table)
        .values(&lead)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert error: {e}"),
            )
        })?;

    Ok(Json(lead))
}

pub async fn list_leads(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    // Built twice (count + page) because boxed diesel queries are consumed
    // on execution; the closure keeps the filter list in one place (#1441 P2).
    let make_q = || {
        let mut q = xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .into_boxed();
        if let Some(stage) = &query.stage {
            q = q.filter(xrm_deals::stage.eq(stage.clone()));
        }
        if let Some(search) = &query.search {
            let pattern = format!("%{search}%");
            q = q.filter(xrm_deals::title.ilike(pattern));
        }
        if let Some(department_id) = query.department_id {
            q = q.filter(xrm_deals::department_id.eq(department_id));
        }
        if let Some(source) = &query.source {
            q = q.filter(xrm_deals::source.eq(source.clone()));
        }
        if let Some(category) = query.category.as_deref().filter(|c| !c.is_empty()) {
            q = q.filter(xrm_deals::category_slug.eq(category.to_string()));
        }
        q
    };

    // #1441 P2 — X-Total-Count lets the UI paginate without a second probe.
    let total: i64 = make_q().count().get_result(&mut conn).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Count error: {e}"),
        )
    })?;

    let leads: Vec<XrmDeal> = make_q()
        .order(xrm_deals::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    Ok(([("X-Total-Count", total.to_string())], Json(leads)))
}

pub async fn get_lead(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));

    let lead: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Lead not found".to_string()))?;

    Ok(Json(lead))
}

pub async fn update_lead_stage(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<LeadStageQuery>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let now = Utc::now();
    let stage = query.stage;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));

    let old_stage: Option<Option<String>> = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .select(xrm_deals::stage)
        .first(&mut conn)
        .ok();

    let old_stage_str = old_stage.flatten();
    let probability = stage_probability(&stage);

    // #3328 — a category pipeline may require fields before a stage is entered.
    // Only a stage that belongs to a category pipeline is enforced; the legacy
    // global stages keep their pre-existing behaviour (empty required list).
    let lead_row: Option<(Option<serde_json::Value>, Option<String>)> = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .select((xrm_deals::custom_fields, xrm_deals::category_slug))
        .first(&mut conn)
        .ok();
    if let Some((custom_fields, category_slug)) = lead_row {
        let pipeline_id = custom_fields
            .as_ref()
            .and_then(|value| value.get("pipeline_id"))
            .and_then(|value| value.as_str())
            .and_then(|value| Uuid::parse_str(value).ok())
            .or_else(|| {
                category_slug
                    .as_deref()
                    .and_then(|slug| crate::categories::default_pipeline_id(&mut conn, slug))
            });
        if let Some(pipeline_id) = pipeline_id {
            let stage_row: Option<XrmPipelineStage> = xrm_pipeline_stages::table
                .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
                .filter(xrm_pipeline_stages::pipeline_id.eq(pipeline_id))
                .filter(xrm_pipeline_stages::name.eq(stage.clone()))
                .first(&mut conn)
                .ok();
            if let Some(stage_row) = stage_row {
                let required = stage_row
                    .required_fields
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let stored = custom_fields
                    .as_ref()
                    .and_then(|value| value.as_object());
                let missing: Vec<String> = required
                    .iter()
                    .filter_map(|value| value.as_str())
                    .filter(|key| {
                        stored.map(|map| !map.contains_key(*key)).unwrap_or(true)
                    })
                    .map(str::to_string)
                    .collect();
                if !missing.is_empty() {
                    return Err((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        format!(
                            "missing required fields for stage '{stage}': {}",
                            missing.join(", ")
                        ),
                    ));
                }
            }
        }
    }

    diesel::update(
        xrm_deals::table
            .filter(xrm_deals::id.eq(id))
            .filter(xrm_deals::branch_id.eq(branch_id)),
    )
    .set((
        xrm_deals::stage.eq(&stage),
        xrm_deals::probability.eq(probability),
        xrm_deals::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Update error: {e}"),
        )
    })?;

    if stage == "won" || stage == "lost" || stage == "converted" {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::closed_at.eq(Some(now)))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(old) = old_stage_str {
        if old != stage {
            (state.trigger_deal_stage_change)(&mut conn, id, &old, &stage, branch_id);
            audit::record(
                &state,
                audit::AuditRecord {
                    headers: &headers,
                    branch_id,
                    entity: "lead",
                    entity_id: Some(id),
                    action: "stage_change",
                    before: Some(serde_json::json!({ "stage": old })),
                    after: Some(serde_json::json!({ "stage": stage })),
                    detail: None,
                },
            );
        }
    }

    get_lead(State(state), headers, Path(id)).await
}
