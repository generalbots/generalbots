//! #1441 C4/C7 — pipeline summary cards, the kanban column fragments and the
//! reporting fragments (conversion funnel by source, weighted forecast).
//!
//! #4405 — every money card and aggregate groups its own records by normalized
//! currency with exact decimal arithmetic. Mixed currencies stay grouped;
//! missing currencies render unavailable rather than borrowing another row's
//! code. The funnel/forecast fragments give the suite the reporting the epic
//! asks for without a second round trip to another app.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Html,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use super::lists::or_dash;
use super::{branch_ctx, format_money, GridQuery};
use crate::models::html_escape;
use crate::schema::xrm_deals;
use crate::stats_money::{self, DealMoneyRow, ForecastDealRow};
use crate::CrateState;

type MoneyTuple = (Option<String>, Option<f64>, Option<String>);
type ForecastTuple = (
    Option<String>,
    Option<f64>,
    Option<String>,
    Option<i32>,
    Option<serde_json::Value>,
    Option<String>,
);

fn deal_money_rows(rows: Vec<MoneyTuple>) -> Vec<DealMoneyRow> {
    rows.into_iter()
        .map(|(stage, value, currency)| DealMoneyRow {
            stage,
            value,
            currency,
        })
        .collect()
}

/// Open deals for the pipeline, average and forecast metrics. Filtering to
/// `closed_at IS NULL` keeps historical rows in any currency out of these
/// metrics entirely.
pub(crate) fn load_open_deal_money(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> diesel::QueryResult<Vec<DealMoneyRow>> {
    let rows = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::closed_at.is_null())
        .select((xrm_deals::stage, xrm_deals::value, xrm_deals::currency))
        .load::<MoneyTuple>(conn)?;
    Ok(deal_money_rows(rows))
}

/// Open rows with their stored probability and pipeline context so the
/// forecast resolves each deal's own stage weight in one batch (#4404).
pub(crate) fn load_open_forecast_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> diesel::QueryResult<Vec<ForecastDealRow>> {
    let rows = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::closed_at.is_null())
        .select((
            xrm_deals::stage,
            xrm_deals::value,
            xrm_deals::currency,
            xrm_deals::probability,
            xrm_deals::custom_fields,
            xrm_deals::category_slug,
        ))
        .load::<ForecastTuple>(conn)?;
    Ok(rows
        .into_iter()
        .map(
            |(stage, value, currency, probability, custom_fields, category_slug)| {
                ForecastDealRow {
                    stage,
                    value,
                    currency,
                    probability,
                    custom_fields,
                    category_slug,
                }
            },
        )
        .collect())
}

/// Won deals inside the #4407 calendar-month reporting window.
pub(crate) fn load_won_month_deal_money(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    month_start: chrono::DateTime<chrono::Utc>,
    upper: chrono::DateTime<chrono::Utc>,
) -> diesel::QueryResult<Vec<DealMoneyRow>> {
    let rows = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::won.eq(true))
        .filter(xrm_deals::closed_at.ge(month_start))
        .filter(xrm_deals::closed_at.le(upper))
        .select((xrm_deals::stage, xrm_deals::value, xrm_deals::currency))
        .load::<MoneyTuple>(conn)?;
    Ok(deal_money_rows(rows))
}

/// `/api/xrm/stats/pipeline-value` — open pipeline grouped by currency.
pub async fn handle_xrm_stats_pipeline_value(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(stats_money::render_unavailable());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let rows = match load_open_deal_money(&mut conn, branch_id) {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("XRM pipeline stats query failed: {error}");
            return Html(stats_money::render_unavailable());
        }
    };
    let metrics = stats_money::summarize_open(&rows);
    Html(stats_money::render_money_fragment(&metrics.pipeline))
}

/// `/api/xrm/stats/conversion-rate` — won deals over total deals.
pub async fn handle_xrm_stats_conversion_rate(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html("0%".to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let total: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let won: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::won.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let rate = if total > 0 { (won as f64 / total as f64) * 100.0 } else { 0.0 };
    // #3081 — one decimal, the same precision `GET /api/xrm/stats` returns and
    // the summary card hydrates with.
    Html(format!("{rate:.1}%"))
}

/// `/api/xrm/stats/avg-deal` — average open deal per currency, never a mixed
/// sum divided by all currencies' rows.
pub async fn handle_xrm_stats_avg_deal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(stats_money::render_unavailable());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let rows = match load_open_deal_money(&mut conn, branch_id) {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("XRM average deal stats query failed: {error}");
            return Html(stats_money::render_unavailable());
        }
    };
    let metrics = stats_money::summarize_open(&rows);
    Html(stats_money::render_money_fragment(&metrics.average))
}

/// `/api/xrm/stats/won-month` — value of deals won in the current calendar
/// month in the branch's reporting timezone, up to the current instant,
/// grouped by the actual currency of those won rows.
pub async fn handle_xrm_stats_won_month(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(stats_money::render_unavailable());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let (month_start, upper) =
        crate::reporting_period::month_to_date_bounds(&mut conn, branch_id, &headers, now);
    let rows = match load_won_month_deal_money(&mut conn, branch_id, month_start, upper) {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("XRM won-month stats query failed: {error}");
            return Html(stats_money::render_unavailable());
        }
    };
    let total = stats_money::summarize_won(&rows);
    Html(stats_money::render_money_fragment(&total))
}

/// `/api/ui/xrm/stats/forecast` — weighted open pipeline per currency with the
/// currency-independent open count and configured stage probabilities.
pub async fn handle_xrm_stats_forecast(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="report-empty">Forecast unavailable</div>"#.to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let rows = match load_open_forecast_rows(&mut conn, branch_id) {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("XRM forecast stages query failed: {error}");
            return Html(r#"<div class="report-empty">Forecast unavailable</div>"#.to_string());
        }
    };
    // #4404 — resolve each deal's pipeline from the branch-scoped stage
    // catalogue once, matching preview and write. Equal stage names in
    // different pipelines never overwrite one another, stored probabilities
    // stay authoritative when present, and terminal rows leave the open
    // forecast and its open value/count.
    let catalog = match crate::handlers::stage_preview::load_stage_catalog(&mut conn, branch_id) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::warn!("XRM forecast stage catalogue query failed: {error}");
            return Html(r#"<div class="report-empty">Forecast unavailable</div>"#.to_string());
        }
    };
    let metrics = stats_money::summarize_forecast(&rows, &|row| {
        let stage_name = row.stage.as_deref().unwrap_or("new");
        let pipeline_id =
            catalog.pipeline_for(row.custom_fields.as_ref(), row.category_slug.as_deref());
        if catalog.is_terminal_for(stage_name, pipeline_id) {
            return None;
        }
        let probability = row
            .probability
            .unwrap_or_else(|| catalog.probability_for(stage_name, pipeline_id));
        Some(f64::from(probability) / 100.0)
    });
    Html(stats_money::render_forecast_fragment(&metrics))
}

/// `/api/ui/xrm/stats/funnel` — conversion funnel by lead source: how many
/// leads each source produced and how many converted. Counts are
/// non-monetary and independent of currency.
pub async fn handle_xrm_stats_funnel(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="report-empty">Funnel unavailable</div>"#.to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);

    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        source: Option<String>,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        won: i64,
    }
    let rows: Vec<Row> = match diesel::sql_query(
        "SELECT source, COUNT(*) AS total, \
                COUNT(*) FILTER (WHERE won = true) AS won \
         FROM xrm_deals WHERE branch_id = $1 \
         GROUP BY source ORDER BY total DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(&mut conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("XRM funnel query failed, using default value: {error}");
            Vec::new()
        }
    };

    if rows.is_empty() {
        return Html(r#"<div class="report-empty">No funnel data yet</div>"#.to_string());
    }
    let mut html = String::from(r#"<div class="report-card"><div class="report-label">Funnel by source</div><table class="xrm-table report-table"><thead><tr><th>Source</th><th>Leads</th><th>Won</th><th>Rate</th></tr></thead><tbody>"#);
    for row in rows {
        let rate = if row.total > 0 {
            (row.won as f64 / row.total as f64) * 100.0
        } else {
            0.0
        };
        html.push_str(&format!(
            "<tr><td>{source}</td><td>{total}</td><td>{won}</td><td>{rate:.0}%</td></tr>",
            source = or_dash(row.source.as_deref()),
            total = row.total,
            won = row.won,
        ));
    }
    html.push_str("</tbody></table></div>");
    Html(html)
}

/// `/api/xrm/count?stage=` — column badge count for the kanban.
pub async fn handle_xrm_count(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<GridQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html("0".to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let stage = query.stage.unwrap_or_else(|| "all".to_string());

    let count: i64 = if stage == "all" || stage.is_empty() {
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0)
    } else {
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::stage.eq(&stage))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0)
    };
    Html(count.to_string())
}

/// `/api/xrm/pipeline?stage=` — the kanban column body.
pub async fn handle_xrm_pipeline(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<GridQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="pipeline-empty"><p>No items yet</p></div>"#.to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let stage = query.stage.unwrap_or_else(|| "new".to_string());

    let leads: Vec<crate::models::XrmDeal> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::stage.eq(&stage))
            .order(xrm_deals::created_at.desc())
            .limit(20)
            .load(&mut conn),
        "pipeline items",
    );

    if leads.is_empty() {
        return Html(format!(
            r#"<div class="pipeline-empty"><p>No {} items yet</p></div>"#,
            html_escape(&stage)
        ));
    }

    let contact_ids: Vec<Uuid> = leads.iter().filter_map(|l| l.contact_id).collect();
    let contacts = super::lists::load_contacts(&mut conn, &contact_ids);

    let mut html = String::new();
    for lead in leads {
        let contact = super::lists::contact_name(contacts.iter().find(|c| Some(c.id) == lead.contact_id));
        let value = match (lead.value, lead.currency.as_deref()) {
            (Some(v), Some(currency)) if !currency.trim().is_empty() => {
                html_escape(&format_money(v, Some(currency)))
            }
            (Some(_), _) => stats_money::render_unavailable(),
            (None, _) => "-".to_string(),
        };
        html.push_str(&format!(
            r##"<div class="pipeline-card" draggable="true" data-id="{id}">
<div class="pipeline-card-header">
<span class="lead-title">{title}</span>
<span class="lead-value">{value}</span>
</div>
<div class="pipeline-card-body">
<span class="lead-contact">{contact}</span>
<span class="lead-probability">{probability}%</span>
</div>
<div class="pipeline-card-actions">
<button class="btn-sm" hx-put="/api/xrm/leads/{id}/stage?stage=qualified" hx-swap="none">Qualify</button>
<button class="btn-sm btn-accent" hx-post="/api/xrm/leads/{id}/convert" hx-swap="none">Convert</button>
<button class="btn-sm btn-secondary" data-action="view" data-entity="lead" data-id="{id}">View</button>
</div>
</div>"##,
            id = lead.id,
            title = or_dash(lead.title.as_deref().or(lead.name.as_deref())),
            value = value,
            contact = contact,
            probability = lead.probability.unwrap_or(0),
        ));
    }
    Html(html)
}
