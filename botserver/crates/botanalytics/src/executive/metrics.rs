use diesel::sql_types::{Double, Integer, Uuid as SqlUuid};
use diesel::{QueryableByName, RunQueryDsl};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetricSpec {
    pub key: &'static str,
    pub label_key: &'static str,
    pub unit: &'static str,
}

pub const METRICS: [MetricSpec; 7] = [
    MetricSpec {
        key: "messages",
        label_key: "analytics-executive-metric-messages",
        unit: "count",
    },
    MetricSpec {
        key: "active_sessions",
        label_key: "analytics-executive-metric-active-sessions",
        unit: "count",
    },
    MetricSpec {
        key: "response_time",
        label_key: "analytics-executive-metric-response-time",
        unit: "ms",
    },
    MetricSpec {
        key: "conversations",
        label_key: "analytics-executive-metric-conversations",
        unit: "count",
    },
    MetricSpec {
        key: "llm_tokens",
        label_key: "analytics-executive-metric-llm-tokens",
        unit: "count",
    },
    MetricSpec {
        key: "ops_requests",
        label_key: "analytics-executive-metric-ops-requests",
        unit: "count",
    },
    MetricSpec {
        key: "ops_error_rate",
        label_key: "analytics-executive-metric-ops-error-rate",
        unit: "percent",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeriodSpec {
    pub key: &'static str,
    pub label_key: &'static str,
    pub minutes: i32,
}

pub const PERIODS: [PeriodSpec; 6] = [
    PeriodSpec {
        key: "1h",
        label_key: "analytics-last-hour",
        minutes: 60,
    },
    PeriodSpec {
        key: "6h",
        label_key: "analytics-last-6h",
        minutes: 360,
    },
    PeriodSpec {
        key: "24h",
        label_key: "analytics-last-24h",
        minutes: 1_440,
    },
    PeriodSpec {
        key: "7d",
        label_key: "analytics-last-7d",
        minutes: 10_080,
    },
    PeriodSpec {
        key: "30d",
        label_key: "analytics-last-30d",
        minutes: 43_200,
    },
    PeriodSpec {
        key: "90d",
        label_key: "analytics-last-90d",
        minutes: 129_600,
    },
];

pub fn normalize_metric(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    METRICS
        .iter()
        .find(|metric| metric.key == trimmed)
        .map(|metric| metric.key)
}

pub fn normalize_period(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    PERIODS
        .iter()
        .find(|period| period.key == trimmed)
        .map(|period| period.key)
}

pub fn period_minutes(period: &str) -> i32 {
    PERIODS
        .iter()
        .find(|candidate| candidate.key == period.trim())
        .map(|candidate| candidate.minutes)
        .unwrap_or(1_440)
}

pub fn metric_label_key(metric: &str) -> &'static str {
    METRICS
        .iter()
        .find(|candidate| candidate.key == metric)
        .map(|candidate| candidate.label_key)
        .unwrap_or("analytics-executive-metric-messages")
}

pub fn metric_unit(metric: &str) -> &'static str {
    METRICS
        .iter()
        .find(|candidate| candidate.key == metric)
        .map(|candidate| candidate.unit)
        .unwrap_or("count")
}

pub fn period_label_key(period: &str) -> &'static str {
    PERIODS
        .iter()
        .find(|candidate| candidate.key == period)
        .map(|candidate| candidate.label_key)
        .unwrap_or("analytics-last-24h")
}

#[derive(QueryableByName)]
struct MetricValueRow {
    #[diesel(sql_type = Double)]
    value: f64,
}

const MESSAGES_SQL: &str = "SELECT COUNT(*)::float8 AS value
    FROM message_history m
    JOIN user_sessions s ON s.id = m.session_id
    WHERE s.branch_id = $1
      AND m.created_at >= NOW() - ($2::int * INTERVAL '1 minute')";

const ACTIVE_SESSIONS_SQL: &str = "SELECT COUNT(DISTINCT m.session_id)::float8 AS value
    FROM message_history m
    JOIN user_sessions s ON s.id = m.session_id
    WHERE s.branch_id = $1
      AND m.created_at >= NOW() - ($2::int * INTERVAL '1 minute')";

const RESPONSE_TIME_SQL: &str = "SELECT COALESCE(AVG(m.processing_time_ms), 0)::float8 AS value
    FROM message_history m
    JOIN user_sessions s ON s.id = m.session_id
    WHERE s.branch_id = $1
      AND m.created_at >= NOW() - ($2::int * INTERVAL '1 minute')
      AND m.processing_time_ms IS NOT NULL";

const CONVERSATIONS_SQL: &str = "SELECT COUNT(DISTINCT m.session_id)::float8 AS value
    FROM message_history m
    JOIN user_sessions s ON s.id = m.session_id
    WHERE s.branch_id = $1
      AND m.role = 0
      AND m.created_at >= NOW() - ($2::int * INTERVAL '1 minute')";

const LLM_TOKENS_SQL: &str = "SELECT COALESCE(SUM(m.token_count), 0)::float8 AS value
    FROM message_history m
    JOIN user_sessions s ON s.id = m.session_id
    WHERE s.branch_id = $1
      AND m.created_at >= NOW() - ($2::int * INTERVAL '1 minute')";

const OPS_REQUESTS_SQL: &str = "SELECT COALESCE(SUM(request_count), 0)::float8 AS value
    FROM ops_request_metrics
    WHERE bucket > NOW() - ($1::int * INTERVAL '1 minute')";

const OPS_ERROR_RATE_SQL: &str = "SELECT COALESCE(
        (COALESCE(SUM(request_count) FILTER (WHERE status_class = '5xx'), 0)::float8
         / NULLIF(SUM(request_count), 0)::float8) * 100.0,
        0
    )::float8 AS value
    FROM ops_request_metrics
    WHERE bucket > NOW() - ($1::int * INTERVAL '1 minute')";

fn branch_metric(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    minutes: i32,
    sql: &str,
) -> Result<f64, diesel::result::Error> {
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Integer, _>(minutes)
        .get_result::<MetricValueRow>(conn)
        .map(|row| row.value)
}

fn ops_metric(
    conn: &mut diesel::PgConnection,
    minutes: i32,
    sql: &str,
) -> Result<f64, diesel::result::Error> {
    diesel::sql_query(sql)
        .bind::<Integer, _>(minutes)
        .get_result::<MetricValueRow>(conn)
        .map(|row| row.value)
}

pub fn metric_value(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    metric: &str,
    period: &str,
) -> Result<f64, diesel::result::Error> {
    let minutes = period_minutes(period);
    match metric {
        "active_sessions" => branch_metric(conn, branch_id, minutes, ACTIVE_SESSIONS_SQL),
        "response_time" => branch_metric(conn, branch_id, minutes, RESPONSE_TIME_SQL),
        "conversations" => branch_metric(conn, branch_id, minutes, CONVERSATIONS_SQL),
        "llm_tokens" => branch_metric(conn, branch_id, minutes, LLM_TOKENS_SQL),
        "ops_requests" => ops_metric(conn, minutes, OPS_REQUESTS_SQL),
        "ops_error_rate" => ops_metric(conn, minutes, OPS_ERROR_RATE_SQL),
        _ => branch_metric(conn, branch_id, minutes, MESSAGES_SQL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_cover_the_supported_windows() {
        assert_eq!(period_minutes("1h"), 60);
        assert_eq!(period_minutes("6h"), 360);
        assert_eq!(period_minutes("24h"), 1_440);
        assert_eq!(period_minutes("7d"), 10_080);
        assert_eq!(period_minutes("30d"), 43_200);
        assert_eq!(period_minutes("90d"), 129_600);
        assert_eq!(normalize_period(" 7d "), Some("7d"));
        assert_eq!(normalize_period("2h"), None);
    }

    #[test]
    fn metrics_are_whitelisted_and_carry_units() {
        assert_eq!(normalize_metric("messages"), Some("messages"));
        assert_eq!(normalize_metric(" ops_error_rate "), Some("ops_error_rate"));
        assert_eq!(normalize_metric("secret_table"), None);
        assert_eq!(metric_unit("response_time"), "ms");
        assert_eq!(metric_unit("ops_error_rate"), "percent");
        assert_eq!(metric_unit("messages"), "count");
    }

    #[test]
    fn queries_join_the_caller_branch_for_chat_metrics() {
        for sql in [
            MESSAGES_SQL,
            ACTIVE_SESSIONS_SQL,
            RESPONSE_TIME_SQL,
            CONVERSATIONS_SQL,
            LLM_TOKENS_SQL,
        ] {
            assert!(sql.contains("s.branch_id = $1"));
            assert!(sql.contains("user_sessions"));
        }
        assert!(OPS_REQUESTS_SQL.contains("ops_request_metrics"));
        assert!(OPS_ERROR_RATE_SQL.contains("status_class = '5xx'"));
    }
}
