use std::fmt::Write as FmtWrite;
use std::sync::Arc;

use axum::{extract::{Query, State}, http::StatusCode, response::Html, response::IntoResponse};
use chrono::{DateTime, Duration, Utc};
use diesel::sql_types::{Double, Integer, Timestamptz};
use diesel::RunQueryDsl;
use serde::Deserialize;

use crate::analytics_types::*;
use crate::series_payload::render_timed_series;
use crate::DbPool;

#[derive(Debug, Deserialize)]
pub struct ChartTypeQuery {
    #[serde(alias = "type")]
    pub chart_type: Option<String>,
    range: Option<DashboardRange>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
enum DashboardRange {
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "6h")]
    SixHours,
    #[default]
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl DashboardRange {
    fn window(self, now: DateTime<Utc>) -> BucketWindow {
        let (interval, seconds, count) = match self {
            Self::Hour => ("5m", 300, 12),
            Self::SixHours => ("15m", 900, 24),
            Self::Day => ("1h", 3600, 24),
            Self::Week => ("6h", 21600, 28),
            Self::Month => ("1d", 86400, 30),
            Self::Quarter => ("1d", 86400, 90),
        };
        // Keep bucket boundaries on whole minutes for the brush date fields.
        let end = now - Duration::seconds(now.timestamp().rem_euclid(60))
            - Duration::nanoseconds(i64::from(now.timestamp_subsec_nanos()));
        let start = end - Duration::seconds(i64::from(seconds) * count as i64);
        BucketWindow { interval, seconds, count, start, end }
    }
}

#[derive(Clone, Copy)]
struct BucketWindow {
    interval: &'static str,
    seconds: i32,
    count: usize,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}

impl BucketWindow {
    fn labels(self) -> Vec<String> {
        let format = match self.seconds {
            86400.. => "%Y-%m-%d",
            21600.. => "%m-%d %H:%M",
            _ => "%H:%M",
        };
        (0..self.count)
            .map(|index| {
                let instant = self.start + Duration::seconds(index as i64 * i64::from(self.seconds));
                instant.format(format).to_string()
            })
            .collect()
    }
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct SeriesBucket {
    #[diesel(sql_type = Integer)]
    bucket: i32,
    #[diesel(sql_type = Double)]
    value: f64,
}

const MESSAGE_SERIES: &str =
    "SELECT floor(extract(epoch from (created_at - $1)) / $3)::integer AS bucket,
            count(*)::double precision AS value
     FROM message_history WHERE created_at >= $1 AND created_at < $2
     GROUP BY bucket";

const RESPONSE_SERIES: &str =
    "SELECT floor(extract(epoch from (created_at - $1)) / $3)::integer AS bucket,
            (avg(processing_time_ms) / 1000)::double precision AS value
     FROM message_history WHERE created_at >= $1 AND created_at < $2
       AND role = 1 AND processing_time_ms >= 0
     GROUP BY bucket";

async fn load_series(
    pool: Arc<DbPool>,
    window: BucketWindow,
    query: &'static str,
) -> Result<Option<Vec<f64>>, StatusCode> {
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|err| err.to_string())?;
        diesel::sql_query(query)
            .bind::<Timestamptz, _>(window.start)
            .bind::<Timestamptz, _>(window.end)
            .bind::<Integer, _>(window.seconds)
            .load::<SeriesBucket>(&mut conn)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|error| {
        log::warn!("analytics series task failed: {error}");
        StatusCode::SERVICE_UNAVAILABLE
    })?
    .map_err(|error| {
        log::warn!("analytics series query failed: {error}");
        StatusCode::SERVICE_UNAVAILABLE
    })?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut values = vec![0.0; window.count];
    for row in rows {
        if let Ok(index) = usize::try_from(row.bucket) {
            if let Some(value) = values.get_mut(index) {
                *value = row.value;
            }
        }
    }
    Ok(Some(values))
}

/// Renders an SVG line/area chart from `values` (raw magnitudes) with labels
/// spaced across the selected range. `fill` toggles the area fill under the polyline.
fn render_line_chart(values: &[f64], max: f64, labels: &[String], fill: bool) -> String {
    // A non-positive scale would turn every coordinate into inf/NaN, which
    // SVG silently drops; fall back to a unit scale so the chart stays valid.
    let max = if max.is_finite() && max > 0.0 { max } else { 1.0 };
    let width_intervals = values.len().saturating_sub(1).max(1) as f64;
    let label_step = labels.len().div_ceil(6).max(1);
    let mut html = String::new();
    if let Err(e) = write!(html, "<div class=\"chart-container line-chart\">") { log::warn!("chart HTML write failed: {e}"); }
    if let Err(e) = write!(html, "<svg viewBox=\"0 0 480 200\" preserveAspectRatio=\"none\">") { log::warn!("chart HTML write failed: {e}"); }
    if fill {
        if let Err(e) = write!(html, "<polygon fill=\"var(--primary)\" fill-opacity=\"0.15\" stroke=\"none\" points=\"") {
            log::warn!("chart HTML write failed: {e}");
        }
        for (i, v) in values.iter().enumerate() {
            let x = (i as f64 / width_intervals) * 480.0;
            let y = 180.0f64.mul_add(-(v / max), 200.0);
            if let Err(e) = write!(html, "{x},{y} ") { log::warn!("chart HTML write failed: {e}"); }
        }
        if let Err(e) = write!(html, "480,200 0,200\"/>") { log::warn!("chart HTML write failed: {e}"); }
    }
    if let Err(e) = write!(html, "<polyline fill=\"none\" stroke=\"var(--primary)\" stroke-width=\"2\" points=\"") {
        log::warn!("chart HTML write failed: {e}");
    }
    for (i, v) in values.iter().enumerate() {
        let x = (i as f64 / width_intervals) * 480.0;
        let y = 180.0f64.mul_add(-(v / max), 200.0);
        if let Err(e) = write!(html, "{x},{y} ") { log::warn!("chart HTML write failed: {e}"); }
    }
    if let Err(e) = write!(html, "\"/></svg>") { log::warn!("chart HTML write failed: {e}"); }
    if let Err(e) = write!(html, "<div class=\"chart-labels\">") { log::warn!("chart HTML write failed: {e}"); }
    for (i, label) in labels.iter().enumerate() {
        if i % label_step == 0 {
            if let Err(e) = write!(html, "<span>{label}</span>") { log::warn!("chart HTML write failed: {e}"); }
        }
    }
    if let Err(e) = write!(html, "</div></div>") { log::warn!("chart HTML write failed: {e}"); }
    html
}

fn render_empty_series() -> Html<String> {
    Html("<p class=\"chart-loading\" data-i18n=\"analytics-period-empty\">No data for this period.</p>".into())
}

pub async fn handle_timeseries_messages(
    State(pool): State<Arc<DbPool>>,
    Query(query): Query<ChartTypeQuery>,
) -> Result<Html<String>, StatusCode> {
    let window = query.range.unwrap_or_default().window(Utc::now());
    let Some(counts) = load_series(pool, window, MESSAGE_SERIES).await? else {
        return Ok(render_empty_series());
    };
    let labels = window.labels();
    let max_count = counts.iter().copied().fold(1.0, f64::max);
    let start = window.start.to_rfc3339();
    let series = render_timed_series(
        "messages", "messages", "sum", &counts, &labels, &["messages.timeseries"],
        (&start, window.interval),
    );
    if query.chart_type.as_deref() == Some("line") {
        let mut html = render_line_chart(&counts, max_count, &labels, false);
        html.push_str(&series);
        return Ok(Html(html));
    }

    let mut html = series;
    html.push_str("<div class=\"chart-container\"><div class=\"chart-bars\">");
    for (count, label) in counts.iter().zip(&labels) {
        let height_pct = count / max_count * 100.0;
        if let Err(error) = write!(
            html,
            "<div class=\"chart-bar\" style=\"height: {height_pct}%\" title=\"{label}: {count}\"></div>",
        ) {
            log::warn!("chart HTML write failed: {error}");
        }
    }
    html.push_str("</div><div class=\"chart-labels\">");
    for label in labels.iter().step_by(labels.len().div_ceil(6).max(1)) {
        if let Err(error) = write!(html, "<span>{label}</span>") {
            log::warn!("chart HTML write failed: {error}");
        }
    }
    html.push_str("</div></div>");
    Ok(Html(html))
}

pub async fn handle_timeseries_response(
    State(pool): State<Arc<DbPool>>,
    Query(query): Query<ChartTypeQuery>,
) -> Result<Html<String>, StatusCode> {
    let window = query.range.unwrap_or_default().window(Utc::now());
    let Some(avgs) = load_series(pool, window, RESPONSE_SERIES).await? else {
        return Ok(render_empty_series());
    };
    let labels = window.labels();
    let max_avg = avgs.iter().copied().fold(0.1, f64::max);
    let fill = query.chart_type.as_deref() != Some("line");
    let start = window.start.to_rfc3339();
    let mut html = render_line_chart(&avgs, max_avg, &labels, fill);
    html.push_str(&render_timed_series(
        "response_time", "s", "avg", &avgs, &labels, &["messages.timeseries", "role=assistant"],
        (&start, window.interval),
    ));
    Ok(Html(html))
}

pub async fn handle_channels_distribution(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
    let conn = pool.clone();

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct ChannelCount {
        #[diesel(sql_type = diesel::sql_types::Text)]
        channel: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }

    let channel_data = match tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return Vec::new();
            }
        };

        match diesel::sql_query(
            "SELECT COALESCE(channel, 'web') as channel, COUNT(*) as count
             FROM sessions
             WHERE created_at > NOW() - INTERVAL '7 days'
             GROUP BY channel
             ORDER BY count DESC
             LIMIT 5",
        )
        .load::<ChannelCount>(&mut db_conn)
        {
            Ok(rows) => rows,
            Err(error) => {
                log::warn!("channel distribution query failed: {error}");
                Vec::new()
            }
        }
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("channel distribution task failed: {error}");
            Vec::new()
        }
    };

    let total: i64 = channel_data.iter().map(|c| c.count).sum();
    let colors = ["#4f46e5", "#10b981", "#f59e0b", "#ef4444", "#8b5cf6"];

    let mut html = String::new();
    html.push_str("<div class=\"pie-chart-container\">");
    html.push_str("<div class=\"pie-chart\">");

    let mut offset = 0.0f64;
    for (i, data) in channel_data.iter().enumerate() {
        let pct = if total > 0 {
            (data.count as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let color = colors[i % colors.len()];
        if let Err(e) = write!(
            html,
            "<div class=\"pie-segment\" style=\"--offset: {}; --value: {}; --color: {};\"></div>",
            offset, pct, color
        ) {
            log::warn!("chart HTML write failed: {e}");
        }
        offset += pct;
    }

    html.push_str("</div>");
    html.push_str("<div class=\"pie-legend\">");

    for (i, data) in channel_data.iter().enumerate() {
        let pct = if total > 0 {
            (data.count as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let color = colors[i % colors.len()];
        if let Err(e) = write!(
            html,
            "<div class=\"legend-item\"><span class=\"legend-color\" style=\"background: {};\"></span>{} ({:.0}%)</div>",
            color, html_escape(&data.channel), pct
        ) {
            log::warn!("chart HTML write failed: {e}");
        }
    }

    html.push_str("</div>");
    html.push_str("</div>");

    Html(html)
}

pub async fn handle_bots_performance(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
    let conn = pool.clone();

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BotStats {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }

    let bot_data = match tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return Vec::new();
            }
        };

        match diesel::sql_query(
            "SELECT b.name, COUNT(mh.id) as count
             FROM bots b
             LEFT JOIN sessions s ON s.bot_id = b.id
             LEFT JOIN message_history mh ON mh.session_id = s.id
             WHERE mh.created_at > NOW() - INTERVAL '24 hours' OR mh.created_at IS NULL
             GROUP BY b.id, b.name
             ORDER BY count DESC
             LIMIT 5",
        )
        .load::<BotStats>(&mut db_conn)
        {
            Ok(rows) => rows,
            Err(error) => {
                log::warn!("bot performance query failed: {error}");
                Vec::new()
            }
        }
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("bot performance task failed: {error}");
            Vec::new()
        }
    };

    let max_count = bot_data.iter().map(|b| b.count).max().unwrap_or(1).max(1);

    let mut html = String::new();
    html.push_str("<div class=\"horizontal-bars\">");

    for data in bot_data.iter() {
        let pct = (data.count as f64 / max_count as f64) * 100.0;
        html.push_str("<div class=\"bar-row\">");
        if let Err(e) = write!(
            html,
            "<span class=\"bar-label\">{}</span>",
            html_escape(&data.name)
        ) {
            log::warn!("chart HTML write failed: {e}");
        }
        if let Err(e) = write!(
            html,
            "<div class=\"bar-track\"><div class=\"bar-fill\" style=\"width: {pct}%;\"></div></div>"
        ) {
            log::warn!("chart HTML write failed: {e}");
        }
        if let Err(e) = write!(html, "<span class=\"bar-value\">{}</span>", data.count) { log::warn!("chart HTML write failed: {e}"); }
        html.push_str("</div>");
    }

    html.push_str("</div>");

    Html(html)
}

#[cfg(test)]
#[path = "handlers_charts_tests.rs"]
mod tests;
