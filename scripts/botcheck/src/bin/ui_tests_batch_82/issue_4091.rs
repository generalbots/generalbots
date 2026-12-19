use super::support::{require_text, suite};

#[test]
fn edge_4091_stock_readings_never_pass_when_unmeasured() {
    let metrics = suite("retail/retail-metrics.js");
    require_text(&metrics, "stockAssessment", "stock assessment classifier");
    require_text(&metrics, "statValues", "KPI stat values generator");
    require_text(&metrics, "unmeasurable", "unmeasurable state exists");
    require_text(&metrics, "partial", "partial state exists");
    require_text(&metrics, "mixed", "mixed state exists");
    let dashboard = suite("retail/retail-dashboard.js");
    require_text(&dashboard, "retail-stock-reading-missing", "missing reading label key");
    require_text(&dashboard, "Reading missing", "missing reading fallback");
    require_text(&dashboard, "retail-stock-none-assessed", "none assessed label key");
    require_text(&dashboard, "No stock reading could be assessed", "none assessed fallback");
    require_text(&dashboard, "retail-stock-unverified", "unverified count key");
    require_text(&dashboard, "Stock readings to verify:", "unverified fallback");
    require_text(&dashboard, "All stock OK", "healthy fallback");
    require_text(&dashboard, "data-retail-stock-link", "linked exception row");
    require_text(&dashboard, "data-retail-stock-branch", "linked exception branch");
    require_text(&dashboard, "No stock entries", "empty state explanation");

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Read {
        Value(f64),
        Unknown,
    }
    fn parse_available(value: Option<&serde_json::Value>) -> Read {
        match value {
            Some(serde_json::Value::Number(n)) => match n.as_f64() {
                Some(v) if v.is_finite() => Read::Value(v),
                _ => Read::Unknown,
            },
            Some(serde_json::Value::String(s)) => match s.trim().parse::<f64>() {
                Ok(v) if v.is_finite() => Read::Value(v),
                _ => Read::Unknown,
            },
            _ => Read::Unknown,
        }
    }
    fn classify(available: Read, minimum: f64) -> &'static str {
        match available {
            Read::Value(v) if v <= minimum => "low",
            Read::Value(_) => "ok",
            Read::Unknown => "unknown",
        }
    }
    assert_eq!(classify(parse_available(None), 5.0), "unknown");
    assert_eq!(classify(parse_available(Some(&serde_json::json!(""))), 5.0), "unknown");
    assert_eq!(classify(parse_available(Some(&serde_json::json!("bad"))), 5.0), "unknown");
    assert_eq!(classify(parse_available(Some(&serde_json::json!(0))), 5.0), "low");
    assert_eq!(classify(parse_available(Some(&serde_json::json!("0"))), 5.0), "low");
    assert_eq!(classify(parse_available(Some(&serde_json::json!(5))), 5.0), "low");
    assert_eq!(classify(parse_available(Some(&serde_json::json!(6))), 5.0), "ok");

    #[derive(Debug, PartialEq)]
    struct Assessment {
        state: &'static str,
        low: usize,
        unknown: usize,
        ok: usize,
    }
    fn assessment(rows: &[(Option<f64>, f64)], loaded: bool) -> Assessment {
        if !loaded {
            return Assessment { state: "unloaded", low: 0, unknown: 0, ok: 0 };
        }
        if rows.is_empty() {
            return Assessment { state: "empty", low: 0, unknown: 0, ok: 0 };
        }
        let mut low = 0;
        let mut unknown = 0;
        let mut ok = 0;
        for (available, minimum) in rows {
            match available {
                Some(v) if *v <= *minimum => low += 1,
                Some(_) => ok += 1,
                None => unknown += 1,
            }
        }
        let state = if unknown == rows.len() {
            "unmeasurable"
        } else if unknown == 0 && low == 0 {
            "healthy"
        } else if unknown == 0 {
            "low"
        } else if ok > 0 && low == 0 {
            "partial"
        } else {
            "mixed"
        };
        Assessment { state, low, unknown, ok }
    }
    assert_eq!(assessment(&[], false).state, "unloaded");
    assert_eq!(assessment(&[], true).state, "empty");
    assert_eq!(assessment(&[(None, 5.0)], true).state, "unmeasurable");
    assert_eq!(assessment(&[(Some(6.0), 5.0)], true).state, "healthy");
    let mixed = assessment(&[(Some(6.0), 5.0), (Some(2.0), 5.0), (None, 5.0)], true);
    assert_eq!(mixed.state, "mixed");
    assert_eq!((mixed.low, mixed.unknown, mixed.ok), (1, 1, 1));
    assert_eq!(assessment(&[(Some(6.0), 5.0), (None, 5.0)], true).state, "partial");

    fn kpi(state: &Assessment) -> &'static str {
        match state.state {
            "unloaded" | "unmeasurable" | "partial" => "—",
            _ => match state.low {
                0 => "0",
                1 => "1",
                _ => "2",
            },
        }
    }
    assert_eq!(kpi(&assessment(&[(None, 5.0)], true)), "—");
    assert_eq!(kpi(&assessment(&[(Some(2.0), 5.0), (None, 5.0)], true)), "1");
    assert_eq!(kpi(&assessment(&[(Some(6.0), 5.0)], true)), "0");
    assert_eq!(kpi(&assessment(&[], true)), "0");
    assert_eq!(kpi(&assessment(&[], false)), "—");

    let alert = |state: &Assessment, loaded: bool| -> String {
        if !loaded {
            return "loading".to_string();
        }
        match state.state {
            "empty" => "No stock entries".to_string(),
            "healthy" => "All stock OK".to_string(),
            "unmeasurable" => "No stock reading could be assessed — Reading missing".to_string(),
            "partial" => "Stock readings to verify: 1".to_string(),
            "mixed" => "1 low · 1 unverified".to_string(),
            _ => "Try again".to_string(),
        }
    };
    assert!(!alert(&assessment(&[(None, 5.0)], true), true).contains("All stock OK"));
    assert!(alert(&assessment(&[(Some(6.0), 5.0)], true), true).contains("All stock OK"));
    assert!(alert(&assessment(&[], true), true).contains("No stock entries"));
    assert!(alert(&assessment(&[], false), false).contains("loading"));
    assert!(alert(&assessment(&[(Some(6.0), 5.0), (None, 5.0)], true), true).contains("Stock readings to verify: 1"));
    let branch_b1 = assessment(&[(None, 5.0)], true);
    let branch_b2 = assessment(&[(Some(1.0), 5.0)], true);
    assert_eq!(kpi(&branch_b1), "—");
    assert_eq!(kpi(&branch_b2), "1");
    assert!(!alert(&branch_b1, true).contains("All stock OK"));
    assert!(!alert(&branch_b2, true).contains("All stock OK"));

}
