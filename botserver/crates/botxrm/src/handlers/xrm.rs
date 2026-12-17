//! #1441 — deal reads/creation and the branch summary stats. State-changing
//! deal and activity handlers live in `deals_mutate.rs` / `activities.rs` and
//! the stage catalog in `crate::stages`, so every file stays inside the
//! 450-line budget.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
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
use crate::schema::{xrm_accounts, xrm_contacts, xrm_deals};
use crate::CrateState;

fn default_bot_id(state: &CrateState) -> Uuid {
    use crate::schema::bots::dsl::{bots, id, is_default_for_branch};

    let Ok(mut conn) = state.db_pool.get() else {
        return Uuid::nil();
    };
    bots.filter(is_default_for_branch.eq(true))
        .select(id)
        .first::<Uuid>(&mut conn)
        .unwrap_or(Uuid::nil())
}

pub async fn list_deals(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<XrmDeal>>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(stage) = query.stage {
        q = q.filter(xrm_deals::stage.eq(stage));
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            xrm_deals::title
                .ilike(pattern.clone())
                .or(xrm_deals::name.ilike(pattern)),
        );
    }

    if let Some(department_id) = query.department_id {
        q = q.filter(xrm_deals::department_id.eq(department_id));
    }

    if let Some(source) = query.source {
        q = q.filter(xrm_deals::source.eq(source));
    }

    if let Some(owner_id) = query.owner_id {
        q = q.filter(xrm_deals::owner_id.eq(owner_id));
    }

    if let Some(status) = query.status {
        match status.as_str() {
            "open" => {
                q = q.filter(xrm_deals::closed_at.is_null());
            }
            "closed" => {
                q = q.filter(xrm_deals::closed_at.is_not_null());
            }
            "won" => {
                q = q.filter(xrm_deals::won.eq(true));
            }
            "lost" => {
                q = q.filter(xrm_deals::won.eq(false));
            }
            _ => {}
        }
    }

    let deals: Vec<XrmDeal> = q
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

    Ok(Json(deals))
}

pub async fn create_deal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateDealRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    // #1441 C4 — required-field validation server-side: an unnamed deal is
    // unusable in every grid and cannot be searched.
    let title = req
        .title
        .clone()
        .or_else(|| req.name.clone())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let Some(title) = title else {
        return Err((
            StatusCode::BAD_REQUEST,
            "title (or name) is required".to_string(),
        ));
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let custom_fields = merge_custom_fields("deal", None, req.custom_fields.as_ref())
        .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;

    let expected_close = req
        .expected_close_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());

    let stage = req.stage.unwrap_or_else(|| "new".to_string());
    let probability = stage_probability(&stage);

    let deal = XrmDeal {
        id,
        org_id: branch_id,
        bot_id: default_bot_id(&state),
        branch_id,
        contact_id: req.contact_id,
        account_id: req.account_id,
        am_id: None,
        lead_id: None,
        owner_id: req.owner_id,
        title: Some(title),
        name: req.name,
        description: req.description,
        value: req.value,
        currency: req.currency.or(Some("USD".to_string())),
        stage_id: None,
        stage: Some(stage.clone()),
        probability: Some(probability),
        source: req.source,
        segment_id: None,
        department_id: req.department_id,
        expected_close_date: expected_close,
        actual_close_date: None,
        period: None,
        deal_date: None,
        lost_reason: None,
        won: if stage == "won" {
            Some(true)
        } else if stage == "lost" {
            Some(false)
        } else {
            None
        },
        tags: req.tags.map(|v| v.into_iter().map(Some).collect()),
        custom_fields: Some(custom_fields),
        category_slug: None,
        created_at: Some(now),
        updated_at: Some(now),
        closed_at: if stage == "won" || stage == "lost" {
            Some(now)
        } else {
            None
        },
        notes: req.notes,
    };

    diesel::insert_into(xrm_deals::table)
        .values(&deal)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert deal error: {e}"),
            )
        })?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "deal",
            entity_id: Some(id),
            action: "create",
            before: None,
            after: Some(serde_json::to_value(&deal).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );
    Ok(Json(deal))
}

pub async fn get_deal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let deal: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Deal not found".to_string()))?;

    Ok(Json(deal))
}

pub async fn get_xrm_stats(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<XrmStats>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let total_contacts: i64 = xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let total_accounts: i64 = xrm_accounts::table
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    // #3081 — one classifier for both counts. `total_leads` used to be every
    // open deal and `total_opportunities` every deal whose `won` flag was
    // still NULL, so the same rows were reported twice under two labels.
    // Leads are open deals in a lead stage; opportunities are open deals that
    // already advanced (or were converted from a lead).
    let lead_stages: Vec<&str> = LEAD_STAGES.to_vec();
    let opportunity_stages: Vec<&str> = OPPORTUNITY_STAGES.to_vec();

    let open_deals = || {
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::closed_at.is_null())
            .into_boxed::<diesel::pg::Pg>()
    };
    let won_deals = |since: Option<chrono::DateTime<Utc>>,
                     until: Option<chrono::DateTime<Utc>>| {
        let mut query = xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::won.eq(true))
            .into_boxed::<diesel::pg::Pg>();
        if let Some(cutoff) = since {
            query = query.filter(xrm_deals::closed_at.ge(cutoff));
        }
        if let Some(cutoff) = until {
            query = query.filter(xrm_deals::closed_at.le(cutoff));
        }
        query
    };

    let total_leads: i64 = open_deals()
        .filter(
            xrm_deals::stage
                .is_null()
                .or(xrm_deals::stage.eq_any(lead_stages)),
        )
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let total_opportunities: i64 = open_deals()
        .filter(
            xrm_deals::stage
                .eq_any(opportunity_stages)
                .or(xrm_deals::lead_id.is_not_null()),
        )
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    // #3081 — the card compares against "Won This Month" as money, so the
    // aggregate now carries both the count and the value of the same rows.
    // #4407 — the window is the current calendar month in the reporting zone,
    // not the last 31 days, and excludes future-dated closes.
    let now = Utc::now();
    let (month_start, month_upper) =
        crate::reporting_period::month_to_date_bounds(&mut conn, branch_id, &headers, now);
    let won_this_month: i64 = won_deals(Some(month_start), Some(month_upper))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let won_this_month_value: Option<f64> = won_deals(Some(month_start), Some(month_upper))
        .select(diesel::dsl::sum(xrm_deals::value))
        .get_result(&mut conn)
        .unwrap_or(None);

    // #1441 C7 — the summary card reported 0.0 regardless of the real pipeline.
    // #3081 — pipeline is exactly the open set the card and the forecast show.
    let pipeline_value: Option<f64> = open_deals()
        .select(diesel::dsl::sum(xrm_deals::value))
        .get_result(&mut conn)
        .unwrap_or(None);
    let open_count: i64 = open_deals().count().get_result(&mut conn).unwrap_or(0);

    let total_deals: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let won_deals_total: i64 = won_deals(None, None).count().get_result(&mut conn).unwrap_or(0);

    let total_campaigns: i64 = crate::schema::marketing_campaigns::table
        .filter(crate::schema::marketing_campaigns::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let pipeline_value = pipeline_value.unwrap_or(0.0);
    let avg_deal_value = if open_count > 0 {
        pipeline_value / open_count as f64
    } else {
        0.0
    };

    let stats = XrmStats {
        total_contacts,
        total_accounts,
        total_leads,
        total_opportunities,
        total_campaigns,
        pipeline_value,
        won_this_month,
        won_this_month_value: won_this_month_value.unwrap_or(0.0),
        avg_deal_value,
        // #3081 — won deals over all deals, the ratio the conversion card
        // renders. The old month-only ratio divided by open leads, so it
        // disagreed with the card by construction.
        conversion_rate: if total_deals > 0 {
            (won_deals_total as f64 / total_deals as f64) * 100.0
        } else {
            0.0
        },
        currency: crate::ui::fragments::stats::dominant_currency(&mut conn, branch_id),
    };

    Ok(Json(stats))
}
