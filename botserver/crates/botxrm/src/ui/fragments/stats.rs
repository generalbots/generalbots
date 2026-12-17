//! #1441 C4/C7 — pipeline summary cards, the kanban column fragments and the
//! reporting fragments (conversion funnel by source, weighted forecast).
//!
//! Every monetary card formats with the branch's dominant currency instead of
//! a hardcoded `$`, and the funnel/forecast fragments give the suite the
//! reporting the epic asks for without a second round trip to another app.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Html,
};
use diesel::dsl::sum;
use diesel::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use super::lists::or_dash;
use super::{branch_ctx, format_money, GridQuery};
use crate::models::html_escape;
use crate::schema::{xrm_deals, xrm_pipeline_stages};
use crate::CrateState;

/// Stage probability fallback used only when the branch has no
/// `xrm_pipeline_stages` row for that stage. The org-configured weights are
/// the source of truth (see `crate::stages`); the built-ins mirror
/// `models::stage_probability` so a fresh branch still renders.
fn stage_weight(stage: &str) -> f64 {
    match stage {
        "new" => 0.10,
        "qualified" | "qualification" => 0.25,
        "proposal" => 0.50,
        "negotiation" => 0.75,
        "won" | "converted" => 1.0,
        _ => 0.0,
    }
}

/// The currency most used by the branch's open pipeline; falls back to USD so
/// a card never renders a bare number. Shared with the JSON aggregate
/// (`handlers::xrm::get_xrm_stats`) so every surface reports the same unit.
pub(crate) fn dominant_currency(conn: &mut diesel::PgConnection, branch_id: Uuid) -> String {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        currency: Option<String>,
    }
    // The `uses` aggregate only ranks the rows (ORDER BY … DESC LIMIT 1), so it
    // is projected away rather than bound to an unread field.
    diesel::sql_query(
        "SELECT currency FROM xrm_deals \
         WHERE branch_id = $1 AND currency IS NOT NULL \
         GROUP BY currency ORDER BY COUNT(*) DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load::<Row>(conn)
    .ok()
    .and_then(|rows| rows.into_iter().next())
    .and_then(|r| r.currency)
    .unwrap_or_else(|| "USD".to_string())
}

/// One monetary card body, escaped and formatted in the branch currency.
fn money_card(total: Option<f64>, currency: &str) -> String {
    html_escape(&format_money(total.unwrap_or(0.0), Some(currency)))
}

/// `/api/xrm/stats/pipeline-value` — sum of open deal values.
pub async fn handle_xrm_stats_pipeline_value(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(format_money(0.0, Some("USD")));
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    // #3081 — "open" is `closed_at IS NULL`, the same predicate `/api/xrm/stats`
    // and the weighted forecast use. The previous `won IS DISTINCT FROM true`
    // also counted closed-lost deals, so this card could never match the
    // aggregate the API reports.
    let total: Option<f64> = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::closed_at.is_null())
        .select(sum(xrm_deals::value))
        .get_result(&mut conn)
        .unwrap_or(None);
    let currency = dominant_currency(&mut conn, branch_id);
    Html(money_card(total, &currency))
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

/// `/api/xrm/stats/avg-deal` — average value of open deals, the same ratio
/// `/api/xrm/stats` returns so the card and the aggregate agree.
pub async fn handle_xrm_stats_avg_deal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(format_money(0.0, Some("USD")));
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let total: Option<f64> = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::closed_at.is_null())
        .select(sum(xrm_deals::value))
        .get_result(&mut conn)
        .unwrap_or(None);
    let count: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::closed_at.is_null())
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let avg = match (total, count) {
        (Some(t), c) if c > 0 => t / c as f64,
        _ => 0.0,
    };
    let currency = dominant_currency(&mut conn, branch_id);
    Html(money_card(Some(avg), &currency))
}

/// `/api/xrm/stats/won-month` — value of deals won in the current calendar
/// month in the branch's reporting timezone, up to the current instant.
pub async fn handle_xrm_stats_won_month(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(format_money(0.0, Some("USD")));
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let (month_start, upper) =
        crate::reporting_period::month_to_date_bounds(&mut conn, branch_id, &headers, now);
    let total: Option<f64> = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::won.eq(true))
        .filter(xrm_deals::closed_at.ge(month_start))
        .filter(xrm_deals::closed_at.le(upper))
        .select(sum(xrm_deals::value))
        .get_result(&mut conn)
        .unwrap_or(None);
    let currency = dominant_currency(&mut conn, branch_id);
    Html(money_card(total, &currency))
}

/// `/api/ui/xrm/stats/forecast` — weighted pipeline forecast (open pipeline ×
/// stage probability) with the open count and the currency it is in.
pub async fn handle_xrm_stats_forecast(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="report-empty">Forecast unavailable</div>"#.to_string());
    };
    let branch_id = branch_ctx(&state, &headers, &mut conn);

    let rows: Vec<(Option<String>, Option<f64>)> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::closed_at.is_null())
            .select((xrm_deals::stage, xrm_deals::value))
            .load(&mut conn),
        "forecast stages",
    );

    // #3081 — the weighted forecast used hardcoded 10/25/50/75/100% weights
    // even when the branch configured its own stage probabilities. Read the
    // real catalog first and fall back to the built-ins only for stages the
    // branch has not configured.
    let stage_rows: Vec<(String, i32)> = crate::default_on_error(
        xrm_pipeline_stages::table
            .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
            .select((xrm_pipeline_stages::name, xrm_pipeline_stages::probability))
            .load(&mut conn),
        "forecast stage probabilities",
    );
    let configured: HashMap<String, f64> = stage_rows
        .iter()
        .map(|(name, probability)| (name.to_ascii_lowercase(), f64::from(*probability) / 100.0))
        .collect();

    let currency = dominant_currency(&mut conn, branch_id);
    let mut open_value = 0.0;
    let mut weighted = 0.0;
    let mut open_count = 0i64;
    for (stage, value) in &rows {
        let v = value.unwrap_or(0.0);
        let key = stage.as_deref().unwrap_or("new").to_ascii_lowercase();
        let weight = configured
            .get(&key)
            .copied()
            .unwrap_or_else(|| stage_weight(&key));
        open_value += v;
        weighted += v * weight;
        open_count += 1;
    }
    let confidence = if open_count > 0 {
        (weighted / open_value.max(1.0) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    Html(format!(
        r#"<div class="report-card"><div class="report-label">Weighted forecast</div><div class="report-value">{weighted}</div><div class="report-meta">{open_count} open · {open_value} pipeline · {confidence:.0}% confidence</div></div>"#,
        weighted = html_escape(&format_money(weighted, Some(&currency))),
        open_value = html_escape(&format_money(open_value, Some(&currency))),
    ))
}

/// `/api/ui/xrm/stats/funnel` — conversion funnel by lead source: how many
/// leads each source produced and how many converted.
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
    let currency = dominant_currency(&mut conn, branch_id);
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
    html.push_str(&format!(
        r#"</tbody></table><div class="report-meta">Values in {currency}</div></div>"#,
        currency = html_escape(&currency)
    ));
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
    let currency = dominant_currency(&mut conn, branch_id);

    let mut html = String::new();
    for lead in leads {
        let contact = super::lists::contact_name(contacts.iter().find(|c| Some(c.id) == lead.contact_id));
        let value = match lead.value {
            Some(v) => html_escape(&format_money(v, lead.currency.as_deref().or(Some(&currency)))),
            None => "-".to_string(),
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
