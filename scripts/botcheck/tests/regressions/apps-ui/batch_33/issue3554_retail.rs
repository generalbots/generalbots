//! Retail metrics, slides and vision checks for `issue_3554_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::{read_repo, read_suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DASH: &str = "—";

fn finite(value: &Value) -> Option<f64> {
    match value {
        Value::Null => None,
        Value::Number(number) => number.as_f64().filter(|n| n.is_finite()),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
        }
        _ => None,
    }
}

fn metric_money(value: f64) -> String {
    format!("${value:.2}")
}

fn revenue(products: &Value, loaded: bool) -> Option<f64> {
    if !loaded {
        return None;
    }
    let rows = match products.as_array() {
        Some(rows) => rows,
        None => return Some(0.0),
    };
    if rows.is_empty() {
        return Some(0.0);
    }
    let mut total = 0.0;
    for row in rows {
        let value = finite(row.get("revenue").unwrap_or(&Value::Null))?;
        total += value;
    }
    Some(total)
}

fn orders(products: &Value, loaded: bool) -> Option<f64> {
    if !loaded {
        return None;
    }
    let rows = match products.as_array() {
        Some(rows) => rows,
        None => return Some(0.0),
    };
    if rows.is_empty() {
        return Some(0.0);
    }
    let mut total = 0.0;
    for row in rows {
        let field = row
            .get("orders")
            .filter(|v| !v.is_null())
            .or_else(|| row.get("units_sold").filter(|v| !v.is_null()))
            .or_else(|| row.get("sales_count").filter(|v| !v.is_null()))
            .unwrap_or(&Value::Null);
        total += finite(field)?;
    }
    Some(total)
}

fn classify(row: &Value) -> &'static str {
    let available = finite(row.get("available").unwrap_or(&Value::Null));
    let minimum = finite(row.get("min").unwrap_or(&Value::Null));
    match (available, minimum) {
        (Some(a), Some(m)) => {
            if a <= m {
                "low"
            } else {
                "ok"
            }
        }
        _ => "unknown",
    }
}

struct StockAssessment {
    state: String,
    loaded: bool,
    total: usize,
    low: usize,
    unknown: usize,
    ok: usize,
}

fn stock_assessment(stock: &Value, loaded: bool) -> StockAssessment {
    let rows = stock.as_array().cloned().unwrap_or_default();
    let mut assessment = StockAssessment {
        state: "unloaded".to_string(),
        loaded,
        total: rows.len(),
        low: 0,
        unknown: 0,
        ok: 0,
    };
    if !loaded {
        return assessment;
    }
    if rows.is_empty() {
        assessment.state = "empty".to_string();
        return assessment;
    }
    for row in &rows {
        match classify(row) {
            "unknown" => assessment.unknown += 1,
            "low" => assessment.low += 1,
            _ => assessment.ok += 1,
        }
    }
    let state = if assessment.unknown == assessment.total {
        "unmeasurable"
    } else if assessment.low > 0 && assessment.unknown > 0 {
        "mixed"
    } else if assessment.low > 0 {
        "low"
    } else if assessment.unknown > 0 {
        "partial"
    } else {
        "healthy"
    };
    assessment.state = state.to_string();
    assessment
}

fn low_stock_value(assessment: &StockAssessment) -> Option<usize> {
    if assessment.state == "unloaded" {
        return None;
    }
    if assessment.unknown > 0 && assessment.low == 0 {
        return None;
    }
    Some(assessment.low)
}

fn active_promos(promos: &Value, loaded: bool, branch: Option<&str>) -> Option<usize> {
    if !loaded {
        return None;
    }
    let rows = promos.as_array().cloned().unwrap_or_default();
    Some(
        rows.iter()
            .filter(|promo| {
                if promo.get("status").and_then(Value::as_str) != Some("active") {
                    return false;
                }
                let promo_branch = promo.get("branch_id").and_then(Value::as_str).unwrap_or("");
                promo_branch.is_empty()
                    || branch.is_none()
                    || branch == Some("all")
                    || Some(promo_branch) == branch
            })
            .count(),
    )
}

fn stat_values(state: &Value) -> BTreeMap<String, String> {
    let products = state.get("topProducts").cloned().unwrap_or_else(|| json!([]));
    let top_loaded = state.get("topProductsLoaded").and_then(Value::as_bool) == Some(true);
    let revenue_value = revenue(&products, top_loaded);
    let order_value = orders(&products, top_loaded);
    let stock = stock_assessment(
        &state.get("stock").cloned().unwrap_or_else(|| json!([])),
        state.get("stockLoaded").and_then(Value::as_bool) == Some(true),
    );
    let low_value = low_stock_value(&stock);
    let promo_value = active_promos(
        &state.get("promos").cloned().unwrap_or_else(|| json!([])),
        state.get("promosLoaded").and_then(Value::as_bool) == Some(true),
        state.get("currentBranch").and_then(Value::as_str),
    );
    let mut out = BTreeMap::new();
    out.insert(
        "stat-revenue".to_string(),
        revenue_value.map(metric_money).unwrap_or_else(|| DASH.to_string()),
    );
    out.insert(
        "stat-orders".to_string(),
        order_value
            .map(|v| format!("{}", v.round() as i64))
            .unwrap_or_else(|| DASH.to_string()),
    );
    out.insert(
        "stat-low-stock".to_string(),
        low_value
            .map(|v| v.to_string())
            .unwrap_or_else(|| DASH.to_string()),
    );
    out.insert(
        "stat-promos".to_string(),
        promo_value
            .map(|v| v.to_string())
            .unwrap_or_else(|| DASH.to_string()),
    );
    out
}

#[test]
fn retail_metrics_stay_unavailable_until_load_then_preserve_zero() {
    let unloaded = stat_values(&json!({"topProducts": [], "stock": [], "promos": []}));
    for id in ["stat-revenue", "stat-orders", "stat-low-stock", "stat-promos"] {
        assert_eq!(
            unloaded.get(id).map(String::as_str),
            Some(DASH),
            "{id} must not be invented"
        );
    }
    let empty = stat_values(&json!({
        "topProductsLoaded": true, "topProducts": [], "stockLoaded": true, "stock": [],
        "promosLoaded": true, "promos": []
    }));
    assert_eq!(empty.get("stat-revenue").map(String::as_str), Some("$0.00"));
    assert_eq!(empty.get("stat-orders").map(String::as_str), Some("0"));
    assert_eq!(empty.get("stat-low-stock").map(String::as_str), Some("0"));
    assert_eq!(empty.get("stat-promos").map(String::as_str), Some("0"));

    let known = stat_values(&json!({
        "topProductsLoaded": true,
        "topProducts": [{"revenue": 12.5, "orders": 3}, {"revenue": 2, "units_sold": 1}],
        "stockLoaded": true,
        "stock": [{"available": 2, "min": 3}, {"available": 9, "min": 1}],
        "promosLoaded": true,
        "promos": [{"status": "active"}, {"status": "inactive"}]
    }));
    assert_eq!(known.get("stat-revenue").map(String::as_str), Some("$14.50"));
    assert_eq!(known.get("stat-orders").map(String::as_str), Some("4"));
    assert_eq!(known.get("stat-low-stock").map(String::as_str), Some("1"));
    assert_eq!(known.get("stat-promos").map(String::as_str), Some("1"));
}

#[test]
fn retail_does_not_turn_missing_row_value_into_zero() {
    let values = stat_values(&json!({
        "topProductsLoaded": true, "topProducts": [{"name": "no revenue"}],
        "stockLoaded": true, "stock": [{"available": 4}],
        "promosLoaded": true, "promos": []
    }));
    assert_eq!(values.get("stat-revenue").map(String::as_str), Some(DASH));
    assert_eq!(values.get("stat-orders").map(String::as_str), Some(DASH));
    assert_eq!(values.get("stat-low-stock").map(String::as_str), Some(DASH));
    let assessment = stock_assessment(&json!([{"available": 2, "min": 3}]), true);
    assert!(
        assessment.loaded
            && assessment.total == 1
            && assessment.low == 1
            && assessment.unknown == 0
            && assessment.ok == 0
            && assessment.state == "low"
    );
}

#[test]
fn retail_source_pins_finite_helpers_and_unmeasurable_stock() {
    let source = read_suite("retail/retail-metrics.js");
    for needle in ["#4091", "stockAssessment", "lowStockValue", "classify", "DASH"] {
        assert!(source.contains(needle), "retail metrics lost {needle}");
    }
}

#[test]
fn slides_exposes_simulation_as_local_and_never_seeds_live_audience() {
    let init = read_suite("slides/modules/74_analytics_init.js");
    assert!(init.contains("liveFeed = false"), "follow-along is marked disconnected");
    assert!(init.contains("markSimulated"), "simulation is explicit");
    let state = read_suite("slides/modules/66_analytics_state.js");
    assert!(
        state.contains("follow: { presenterSlide: 0, devices: [] }"),
        "boot state seeds no audience devices"
    );
}

#[test]
fn vision_records_empty_labels_and_zero_confidence() {
    let rust = read_repo("botserver/crates/botvision/src/handlers.rs");
    assert!(rust.contains("serde_json::json!([])"), "labels remain empty without an engine");
    assert!(rust.contains("Decimal::new(0, 2)"), "confidence is the honest zero");
    assert!(
        rust.contains("let mut engine_name = \"none\"")
            && rust.contains("engine: engine_name.to_string()"),
        "no engine is reported as none"
    );
}
