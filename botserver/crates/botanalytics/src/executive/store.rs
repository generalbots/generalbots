use diesel::sql_types::{Jsonb, Nullable, Text, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::fixture;
use super::metrics::{self, METRICS, PERIODS};
use super::scope::CallerScope;
use super::{db_error, sample_row_id, ExecError};

pub const WIDGET_TYPES: [&str; 5] = ["kpi", "line_chart", "bar_chart", "area_chart", "table"];

#[derive(Debug, Clone, Serialize, QueryableByName)]
pub struct DashboardRecord {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub description: String,
}

#[derive(Debug, Clone, QueryableByName)]
struct WidgetRecord {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    widget_type: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    position_x: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    position_y: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    width: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    height: i32,
    #[diesel(sql_type = Jsonb)]
    config: Value,
    #[diesel(sql_type = Nullable<Jsonb>)]
    data_query: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct PositionView {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Serialize)]
pub struct WidgetView {
    pub id: Uuid,
    pub widget_type: String,
    pub title: String,
    pub position: PositionView,
    pub metric: String,
    pub metric_label_key: &'static str,
    pub period: String,
    pub period_label_key: &'static str,
    pub value: f64,
    pub unit: &'static str,
    pub config: Value,
    pub data_query: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct DashboardView {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub widgets: Vec<WidgetView>,
}

#[derive(Debug, Serialize)]
pub struct MetricOption {
    pub key: &'static str,
    pub label_key: &'static str,
    pub unit: &'static str,
}

#[derive(Debug, Serialize)]
pub struct PeriodOption {
    pub key: &'static str,
    pub label_key: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ExecutiveResponse {
    pub dashboard: DashboardView,
    pub metrics: Vec<MetricOption>,
    pub periods: Vec<PeriodOption>,
    pub widget_types: Vec<&'static str>,
}

fn find_dashboard_by_id(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    dashboard_id: Uuid,
) -> Result<Option<DashboardRecord>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, name, COALESCE(description, '') AS description \
         FROM dashboards WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(dashboard_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<DashboardRecord>(conn)
    .optional()
}

fn find_dashboard_by_name(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<DashboardRecord>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, name, COALESCE(description, '') AS description \
         FROM dashboards WHERE branch_id = $1 AND name = 'Executive Overview' \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<DashboardRecord>(conn)
    .optional()
}

fn ensure_dashboard(
    conn: &mut diesel::PgConnection,
    caller: CallerScope,
) -> Result<DashboardRecord, diesel::result::Error> {
    let deterministic_id = sample_row_id(caller.branch_id, "analytics", "dashboard-executive");

    if let Some(dashboard) = find_dashboard_by_id(conn, caller.branch_id, deterministic_id)? {
        fixture::ensure_default_data_source(conn, caller.branch_id, caller.org_id, caller.bot_id)?;
        fixture::ensure_default_widgets(conn, caller.branch_id, dashboard.id)?;
        return Ok(dashboard);
    }

    if let Some(dashboard) = find_dashboard_by_name(conn, caller.branch_id)? {
        fixture::ensure_default_data_source(conn, caller.branch_id, caller.org_id, caller.bot_id)?;
        fixture::ensure_default_widgets(conn, caller.branch_id, dashboard.id)?;
        return Ok(dashboard);
    }

    let layout = json!({ "columns": 12, "row_height": 80, "gap": 16 });
    diesel::sql_query(
        "INSERT INTO dashboards
            (id, org_id, bot_id, owner_id, branch_id, name, description, layout,
             refresh_interval, is_public, is_template, tags, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, 'Executive Overview', 'Company KPIs', $6, 300,
                 FALSE, FALSE, ARRAY['kpi','finance'], NOW(), NOW())
         ON CONFLICT (id) DO UPDATE
            SET branch_id = EXCLUDED.branch_id, updated_at = NOW()
          WHERE dashboards.branch_id = '00000000-0000-0000-0000-000000000000'",
    )
    .bind::<SqlUuid, _>(deterministic_id)
    .bind::<SqlUuid, _>(caller.org_id)
    .bind::<SqlUuid, _>(caller.bot_id)
    .bind::<SqlUuid, _>(caller.user_id)
    .bind::<SqlUuid, _>(caller.branch_id)
    .bind::<Jsonb, _>(layout)
    .execute(conn)?;

    let Some(dashboard) = find_dashboard_by_id(conn, caller.branch_id, deterministic_id)? else {
        return Err(diesel::result::Error::NotFound);
    };
    fixture::ensure_default_data_source(conn, caller.branch_id, caller.org_id, caller.bot_id)?;
    fixture::ensure_default_widgets(conn, caller.branch_id, dashboard.id)?;
    Ok(dashboard)
}

fn load_widgets(
    conn: &mut diesel::PgConnection,
    dashboard_id: Uuid,
) -> Result<Vec<WidgetRecord>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, widget_type, title, position_x, position_y, width, height, config, data_query
         FROM dashboard_widgets
         WHERE dashboard_id = $1
         ORDER BY position_y ASC, position_x ASC, created_at ASC",
    )
    .bind::<SqlUuid, _>(dashboard_id)
    .load::<WidgetRecord>(conn)
}

fn json_string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).map(str::trim)
}

pub(crate) fn widget_metric(data_query: &Option<Value>, config: &Value) -> &'static str {
    let from_query = data_query
        .as_ref()
        .and_then(|query| json_string(query, "table"));
    let from_config = json_string(config, "metric");
    let candidate = from_query.or(from_config).unwrap_or("messages");
    metrics::normalize_metric(candidate).unwrap_or("messages")
}

pub(crate) fn widget_period(
    data_query: &Option<Value>,
    config: &Value,
    requested_period: Option<&'static str>,
) -> &'static str {
    if let Some(period) = requested_period {
        return period;
    }
    let from_filter = data_query
        .as_ref()
        .and_then(|query| query.get("filters"))
        .and_then(Value::as_array)
        .and_then(|filters| {
            filters.iter().find(|filter| {
                json_string(filter, "field") == Some("period")
            })
        })
        .and_then(|filter| json_string(filter, "value"));
    let from_config = json_string(config, "period");
    let candidate = from_filter
        .or(from_config)
        .unwrap_or("24h");
    metrics::normalize_period(candidate).unwrap_or("24h")
}

pub fn load_executive(
    conn: &mut diesel::PgConnection,
    caller: CallerScope,
    requested_period: Option<&'static str>,
) -> Result<ExecutiveResponse, ExecError> {
    let dashboard = ensure_dashboard(conn, caller).map_err(db_error)?;
    let records = load_widgets(conn, dashboard.id).map_err(db_error)?;
    let mut widgets = Vec::with_capacity(records.len());
    for record in records {
        let metric = widget_metric(&record.data_query, &record.config);
        let period = widget_period(&record.data_query, &record.config, requested_period);
        let value = metrics::metric_value(conn, caller.branch_id, metric, period)
            .map_err(db_error)?;
        widgets.push(WidgetView {
            id: record.id,
            widget_type: record.widget_type,
            title: record.title,
            position: PositionView {
                x: record.position_x,
                y: record.position_y,
                width: record.width,
                height: record.height,
            },
            metric: metric.to_string(),
            metric_label_key: metrics::metric_label_key(metric),
            period: period.to_string(),
            period_label_key: metrics::period_label_key(period),
            value,
            unit: metrics::metric_unit(metric),
            config: record.config,
            data_query: record.data_query,
        });
    }

    Ok(ExecutiveResponse {
        dashboard: DashboardView {
            id: dashboard.id,
            name: dashboard.name,
            description: dashboard.description,
            widgets,
        },
        metrics: METRICS
            .iter()
            .map(|metric| MetricOption {
                key: metric.key,
                label_key: metric.label_key,
                unit: metric.unit,
            })
            .collect(),
        periods: PERIODS
            .iter()
            .map(|period| PeriodOption {
                key: period.key,
                label_key: period.label_key,
            })
            .collect(),
        widget_types: WIDGET_TYPES.to_vec(),
    })
}
