//! Offline contract checks for the Analytics executive dashboard (#4722).

use super::metrics::{normalize_metric, normalize_period};
use super::store::{widget_metric, widget_period};
use super::SAMPLE_BRANCH_ID;
use serde_json::json;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_default()
}

#[test]
fn ids_and_widget_defaults_are_deterministic_and_branch_scoped() {
    let first = super::sample_row_id(SAMPLE_BRANCH_ID, "analytics", "dashboard-executive");
    let again = super::sample_row_id(SAMPLE_BRANCH_ID, "analytics", "dashboard-executive");
    assert_eq!(first, again);
    assert_ne!(first, SAMPLE_BRANCH_ID);
    assert_ne!(
        first,
        super::sample_row_id(uuid::Uuid::new_v4(), "analytics", "dashboard-executive")
    );
    assert_eq!(SAMPLE_BRANCH_ID, uuid::Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003));
}

#[test]
fn widget_metric_and_period_are_read_from_saved_query_or_config() {
    let config = json!({});
    let query = json!({
        "query_type": "table",
        "table": "active_sessions",
        "filters": [{ "field": "period", "operator": "equals", "value": "7d" }]
    });
    assert_eq!(widget_metric(&Some(query.clone()), &config), "active_sessions");
    assert_eq!(widget_period(&Some(query.clone()), &config, None), "7d");
    assert_eq!(
        widget_period(&Some(query.clone()), &config, Some("30d")),
        "30d"
    );
    assert_eq!(
        widget_metric(&None, &json!({ "metric": "llm_tokens" })),
        "llm_tokens"
    );
    assert_eq!(
        widget_period(&None, &json!({ "period": "90d" }), None),
        "90d"
    );
    assert_eq!(widget_metric(&None, &json!({ "metric": "bad" })), "messages");
    assert_eq!(normalize_metric("messages"), Some("messages"));
    assert_eq!(normalize_period("24h"), Some("24h"));
    assert_eq!(normalize_period("bogus"), None);
}

#[test]
fn backend_registers_scoped_executive_route_and_fixture_sql() {
    let routes = read_repo("botserver/crates/botanalytics/src/routes.rs");
    assert!(routes.contains("/api/ui/analytics/executive"));
    assert!(routes.contains("/api/analytics/executive"));
    let store = read_repo("botserver/crates/botanalytics/src/executive/store.rs");
    assert!(store.contains("branch_id = $1"));
    assert!(store.contains("owner_id, branch_id, name, description, layout"));
    assert!(store.contains("VALUES ($1, $2, $3, $4, $5, 'Executive Overview'"));
    assert!(store.contains(".bind::<SqlUuid, _>(caller.branch_id)"));
    assert!(store.contains("ON CONFLICT (id) DO UPDATE"));
    assert!(store.contains("dashboards.branch_id = '00000000-0000-0000-0000-000000000000'"));
    let fixture = read_repo("botserver/crates/botanalytics/src/executive/fixture.rs");
    assert!(fixture.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(fixture.contains("dashboard_data_sources"));
    assert!(fixture.contains("data-source-executive"));
    assert!(fixture.contains("Local, read-only metrics for the Executive Overview fixture"));
    assert!(fixture.contains("ensure_default_data_source"));
    assert!(fixture.contains("ensure_default_widgets"));
    let scope = read_repo("botserver/crates/botanalytics/src/executive/scope.rs");
    assert!(scope.contains("branch_from_request"));
    assert!(scope.contains("organization_id"));
    let metrics = read_repo("botserver/crates/botanalytics/src/executive/metrics.rs");
    assert!(metrics.contains("s.branch_id = $1"));
    assert!(metrics.contains("ops_request_metrics"));
}

#[test]
fn ui_wires_executive_widget_form_reports_and_operations() {
    let html = read_repo("botui/ui/suite/analytics/analytics.html");
    assert!(html.contains("analyticsExecutiveSlot"));
    assert!(html.contains("analyticsReportsSlot"));
    assert!(html.contains("analytics-executive-template.js"));
    assert!(html.contains("analytics-executive.js"));
    assert!(html.contains("analytics-ops.js"));
    assert!(html.contains("analytics-executive.css"));
    assert_eq!(html.matches("role=\"tab\"").count(), 3);
    let template = read_repo("botui/ui/suite/analytics/analytics-executive-template.js");
    assert!(template.contains("analytics-executive-title"));
    assert!(template.contains("data-exec-add-widget"));
    assert!(template.contains("data-exec-form"));
    let script = read_repo("botui/ui/suite/analytics/analytics-executive.js");
    assert!(script.contains("/api/analytics/executive"));
    assert!(script.contains("data-exec-edit"));
    let form = read_repo("botui/ui/suite/analytics/analytics-executive-form.js");
    assert!(form.contains("/api/dashboards/"));
    assert!(form.contains("X-CSRF-Token"));
    assert!(form.contains("data_query"));
    assert!(form.contains("filters"));
    let css = read_repo("botui/ui/suite/analytics/analytics-executive.css");
    assert!(css.contains("--id-"));
    assert!(!css.contains("#fff"));
    assert!(!css.contains("rgba("));
    let reports = read_repo("botui/ui/suite/analytics/analytics-reports-template.js");
    assert!(reports.contains("business-reports.html"));
    assert!(reports.contains("analytics-reports-title"));
}

#[test]
fn executive_keys_exist_in_all_ten_locale_catalogs() {
    let keys = [
        "analytics-executive-title",
        "analytics-executive-subtitle",
        "analytics-executive-period",
        "analytics-executive-period-default",
        "analytics-executive-add-widget",
        "analytics-executive-edit-widget",
        "analytics-executive-widget",
        "analytics-executive-widget-title",
        "analytics-executive-widget-title-placeholder",
        "analytics-executive-widget-type",
        "analytics-executive-widget-metric",
        "analytics-executive-widget-period",
        "analytics-executive-type-kpi",
        "analytics-executive-type-line",
        "analytics-executive-type-bar",
        "analytics-executive-type-area",
        "analytics-executive-type-table",
        "analytics-executive-metric-messages",
        "analytics-executive-metric-active-sessions",
        "analytics-executive-metric-response-time",
        "analytics-executive-metric-conversations",
        "analytics-executive-metric-llm-tokens",
        "analytics-executive-metric-ops-requests",
        "analytics-executive-metric-ops-error-rate",
        "analytics-executive-loading",
        "analytics-executive-empty",
        "analytics-executive-error",
        "analytics-executive-no-tenant",
        "analytics-executive-save",
        "analytics-executive-cancel",
        "analytics-executive-edit",
        "analytics-executive-saving",
        "analytics-executive-saved",
        "analytics-executive-save-failed",
        "analytics-executive-invalid",
        "analytics-executive-no-data",
        "analytics-last-90d",
        "analytics-reports-title",
        "analytics-reports-subtitle",
        "analytics-reports-loading",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read_repo(&format!("botlib/locales/{locale}/analytics.ftl"));
        for key in keys {
            let prefix = format!("{key} = ");
            assert!(
                catalog.lines().any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} carries {key}"
            );
        }
    }
}
