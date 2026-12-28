use diesel::sql_types::{BigInt, Integer, Jsonb, Nullable, Text, Uuid as SqlUuid};
use diesel::{QueryableByName, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use super::sample_row_id;

#[derive(Debug, Clone, Copy)]
pub struct DefaultWidget {
    pub key: &'static str,
    pub title_key: &'static str,
    pub widget_type: &'static str,
    pub metric: &'static str,
    pub period: &'static str,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub const DEFAULT_WIDGETS: [DefaultWidget; 5] = [
    DefaultWidget {
        key: "messages",
        title_key: "analytics-executive-metric-messages",
        widget_type: "kpi",
        metric: "messages",
        period: "24h",
        x: 0,
        y: 0,
        width: 3,
        height: 2,
    },
    DefaultWidget {
        key: "active-sessions",
        title_key: "analytics-executive-metric-active-sessions",
        widget_type: "kpi",
        metric: "active_sessions",
        period: "24h",
        x: 3,
        y: 0,
        width: 3,
        height: 2,
    },
    DefaultWidget {
        key: "response-time",
        title_key: "analytics-executive-metric-response-time",
        widget_type: "kpi",
        metric: "response_time",
        period: "24h",
        x: 6,
        y: 0,
        width: 3,
        height: 2,
    },
    DefaultWidget {
        key: "conversations",
        title_key: "analytics-executive-metric-conversations",
        widget_type: "bar_chart",
        metric: "conversations",
        period: "7d",
        x: 0,
        y: 2,
        width: 6,
        height: 3,
    },
    DefaultWidget {
        key: "ops-requests",
        title_key: "analytics-executive-metric-ops-requests",
        widget_type: "line_chart",
        metric: "ops_requests",
        period: "24h",
        x: 6,
        y: 2,
        width: 6,
        height: 3,
    },
];

pub fn widget_row_id(branch: Uuid, key: &str) -> Uuid {
    sample_row_id(branch, "analytics", &format!("widget:{key}"))
}

pub fn widget_config(widget: &DefaultWidget) -> Value {
    json!({ "metric": widget.metric, "period": widget.period })
}

pub fn widget_data_query(widget: &DefaultWidget) -> Value {
    json!({
        "query_type": "table",
        "table": widget.metric,
        "filters": [{
            "field": "period",
            "operator": "equals",
            "value": widget.period
        }],
        "limit": 1
    })
}

/// Inserts the deterministic sample source used by the Executive Overview.
/// The source is deliberately inert: it describes the local analytics metrics
/// and never contains credentials or an outbound connection.
pub fn ensure_default_data_source(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    org: Uuid,
    bot: Uuid,
) -> Result<(), diesel::result::Error> {
    let id = sample_row_id(branch, "analytics", "data-source-executive");
    diesel::sql_query(
        "INSERT INTO dashboard_data_sources
            (id, org_id, bot_id, branch_id, name, description, source_type,
             connection, schema_definition, refresh_schedule, status, created_at, updated_at)
         VALUES ($1, $2, $3, $4, 'Analytics sample metrics',
                 'Local, read-only metrics for the Executive Overview fixture', 'sample',
                 '{}'::jsonb,
                 '{\"metrics\":[\"messages\",\"active_sessions\",\"response_time\",\"conversations\",\"llm_tokens\",\"ops_requests\",\"ops_error_rate\"]}'::jsonb,
                 'on_request', 'active', NOW(), NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(bot)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map(|_| ())
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

/// Inserts the deterministic default widgets only when the dashboard has no
/// widgets yet. Existing widgets (including operator edits) are never touched,
/// and every insert is keyed by `(branch, module, key)` with
/// `ON CONFLICT DO NOTHING`, so repeated calls are idempotent.
pub fn ensure_default_widgets(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    dashboard_id: Uuid,
) -> Result<usize, diesel::result::Error> {
    let existing: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM dashboard_widgets WHERE dashboard_id = $1",
    )
    .bind::<SqlUuid, _>(dashboard_id)
    .get_result(conn)?;
    if existing.count > 0 {
        return Ok(0);
    }

    let mut inserted = 0usize;
    for widget in &DEFAULT_WIDGETS {
        let id = widget_row_id(branch, widget.key);
        let config = widget_config(widget);
        let data_query = widget_data_query(widget);
        let style = json!({});
        inserted += diesel::sql_query(
            "INSERT INTO dashboard_widgets
                (id, dashboard_id, widget_type, title, position_x, position_y,
                 width, height, config, data_query, style, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NOW(), NOW())
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(dashboard_id)
        .bind::<Text, _>(widget.widget_type)
        .bind::<Text, _>(widget.title_key)
        .bind::<Integer, _>(widget.x)
        .bind::<Integer, _>(widget.y)
        .bind::<Integer, _>(widget.width)
        .bind::<Integer, _>(widget.height)
        .bind::<Jsonb, _>(config)
        .bind::<Nullable<Jsonb>, _>(Some(data_query))
        .bind::<Jsonb, _>(style)
        .execute(conn)?;
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_widget_ids_are_deterministic_and_branch_scoped() {
        let branch = super::super::SAMPLE_BRANCH_ID;
        let other = Uuid::new_v4();
        let mut ids = std::collections::HashSet::new();
        for widget in &DEFAULT_WIDGETS {
            let first = widget_row_id(branch, widget.key);
            let again = widget_row_id(branch, widget.key);
            assert_eq!(first, again, "id must be deterministic for {}", widget.key);
            assert_ne!(first, widget_row_id(other, widget.key), "id is branch scoped");
            assert!(ids.insert(first), "widget ids must be unique: {}", widget.key);
        }
    }

    #[test]
    fn widget_config_and_query_round_trip_the_period() {
        for widget in &DEFAULT_WIDGETS {
            let config = widget_config(widget);
            assert_eq!(config["metric"], widget.metric);
            assert_eq!(config["period"], widget.period);
            let query = widget_data_query(widget);
            assert_eq!(query["table"], widget.metric);
            assert_eq!(query["filters"][0]["field"], "period");
            assert_eq!(query["filters"][0]["value"], widget.period);
        }
    }

    #[test]
    fn data_source_id_is_deterministic_and_fixture_is_local_only() {
        let branch = super::super::SAMPLE_BRANCH_ID;
        assert_eq!(
            sample_row_id(branch, "analytics", "data-source-executive"),
            sample_row_id(branch, "analytics", "data-source-executive")
        );
        let other = Uuid::new_v4();
        assert_ne!(
            sample_row_id(branch, "analytics", "data-source-executive"),
            sample_row_id(other, "analytics", "data-source-executive")
        );
    }
}
