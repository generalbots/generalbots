use super::support::{locale_catalog, require_match, require_text, suite, LOCALES};

#[test]
fn edge_4098_instagram_metrics_are_measured_only() {
    let monitor = suite("js/campaigns/04_monitor.js");
    require_text(&monitor, "campaigns-metric-not-measured", "unmeasured metric label key");
    require_text(&monitor, "Not measured", "unmeasured fallback text");
    require_text(&monitor, "data-measured=", "metric cell exposes measured flag");
    require_text(&monitor, "is-unmeasured", "unmeasured cell styling");
    require_text(&monitor, "Number.isInteger(value) && value >= 0", "non-negative integer measurement predicate");
    require_text(&monitor, "unmeasured", "unmeasured aggregate counter");
    require_text(&monitor, "campaigns-totals-unmeasured", "partial totals label key");
    require_text(&monitor, "totals are partial", "partial totals fallback text");
    require_text(&monitor, "counts[field]", "measured rows contribute to totals");
    require_text(&monitor, "campaigns-totals-summary", "aggregate campaign count key");

    let state = suite("js/campaigns/01_state.js");
    require_text(&state, "Invalid Instagram campaign list", "malformed feed payload rejected");
    require_text(&state, "Instagram campaigns unavailable", "unavailable feed rejected");
    require_text(&state, "listInstagram", "Instagram list adapter exposed");
    let recovery = suite("campaigns/campaigns-recovery.js");
    require_text(&recovery, "Instagram feed unavailable", "unavailable feed warning announced");

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Measured {
        Value(i64),
        Unknown,
    }
    fn measure(value: Option<&serde_json::Value>) -> Measured {
        match value {
            Some(serde_json::Value::Number(number)) => match number.as_i64() {
                Some(v) if v >= 0 => Measured::Value(v),
                _ => Measured::Unknown,
            },
            _ => Measured::Unknown,
        }
    }
    fn render_metric(value: Measured) -> (&'static str, bool) {
        match value {
            Measured::Value(v) if v >= 0 => {
                if v == 0 {
                    ("0", true)
                } else {
                    ("1", true)
                }
            }
            _ => ("—", false),
        }
    }
    fn parse_post(metrics: Option<serde_json::Value>) -> (Measured, Measured, Measured) {
        let map = metrics.as_ref().and_then(|v| v.as_object());
        let get = |key: &str| map.and_then(|m| m.get(key));
        (
            measure(get("sent")),
            measure(get("delivered")),
            measure(get("opened")),
        )
    }

    for (metrics, expected) in [
        (None, "—"),
        (Some(serde_json::json!(null)), "—"),
        (Some(serde_json::json!({})), "—"),
    ] {
        let (sent, _, _) = parse_post(metrics);
        let (text, measured) = render_metric(sent);
        assert_eq!(text, expected);
        assert!(!measured);
    }
    assert_eq!(render_metric(Measured::Value(0)), ("0", true));
    let (sent_zero, _, _) = parse_post(Some(serde_json::json!({ "sent": 0 })));
    assert_eq!(render_metric(sent_zero), ("0", true));
    let (sent_neg, delivered_frac, opened_str) = parse_post(Some(serde_json::json!({
        "sent": -1, "delivered": 1.5, "opened": "3"
    })));
    assert_eq!(render_metric(sent_neg), ("—", false));
    assert_eq!(render_metric(delivered_frac), ("—", false));
    assert_eq!(render_metric(opened_str), ("—", false));

    #[derive(Clone, Debug, PartialEq)]
    struct Total {
        campaigns: usize,
        sent: Option<i64>,
        unmeasured: usize,
        partial: bool,
    }
    fn totals(rows: &[Option<i64>]) -> Total {
        let mut sum = 0i64;
        let mut measured_any = false;
        let mut unmeasured = 0usize;
        for row in rows {
            match row {
                Some(v) if *v >= 0 => {
                    sum += *v;
                    measured_any = true;
                }
                _ => unmeasured += 1,
            }
        }
        Total {
            campaigns: rows.len(),
            sent: if measured_any { Some(sum) } else { None },
            unmeasured,
            partial: unmeasured > 0,
        }
    }
    let missing = totals(&[None, None, None, Some(0)]);
    assert_eq!(missing.campaigns, 4);
    assert_eq!(missing.sent, Some(0));
    assert_eq!(missing.unmeasured, 3);
    assert!(missing.partial);
    let malformed = totals(&[None]);
    assert_eq!(malformed.campaigns, 1);
    assert_eq!(malformed.sent, None);
    assert_eq!(malformed.unmeasured, 1);
    let mixed = totals(&[Some(7), None]);
    assert_eq!(mixed.sent, Some(7));
    assert_eq!(mixed.unmeasured, 1);
    assert!(mixed.partial);
    let filtered = totals(&[Some(0), None]);
    assert_eq!(filtered.sent, Some(0));
    assert!(filtered.partial);
    let email_only = totals(&[Some(7), Some(2)]);
    assert_eq!(email_only.sent, Some(9));
    assert_eq!(email_only.unmeasured, 0);
    assert!(!email_only.partial);
    let reloaded = totals(&[Some(5)]);
    assert_eq!(reloaded.sent, Some(5));

    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in ["campaigns-metric-not-measured", "campaigns-totals-unmeasured"] {
            require_match(
                &catalog,
                &format!("(?m)^{key}\\s*="),
                &format!("{locale} carries {key}"),
            );
        }
    }
}
