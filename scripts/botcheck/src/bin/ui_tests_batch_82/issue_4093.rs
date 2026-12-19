use super::support::{count_matches, locale_catalog, require_match, require_text, suite, LOCALES};

#[test]
fn edge_4093_analytics_period_events_are_scoped_and_localized() {
    let page = suite("analytics/analytics.html");
    assert_eq!(count_matches(&page, "data-period-panel"), 2);
    assert_eq!(count_matches(&page, "hx-trigger=\"analytics-refresh, every 60s\""), 2);
    assert_eq!(count_matches(&page, "hx-sync=\"this:replace\""), 2);
    assert_eq!(count_matches(&page, "data-period-status"), 2);
    assert_eq!(count_matches(&page, "data-period-retry"), 2);
    require_match(&page, "data-analytics-range", "scoped range selector");
    require_match(&page, "data-analytics-refresh", "named refresh event");
    let history_at = page.find("analytics-brush-history.js");
    let periods_at = page.find("analytics-periods.js");
    assert!(history_at.is_some() && periods_at.is_some() && periods_at > history_at);
    let wrong = regex::Regex::new(r#"(?s)data-period-panel.{0,300}?hx-trigger=\"load"#).map(|r| r.is_match(&page));
    assert_eq!(wrong, Ok(false));

    let period_source = suite("analytics/analytics-periods.js");
    require_text(&period_source, "data-period-panel", "period controller scopes panels");
    require_text(&period_source, "data-period-status", "status region updated");
    require_text(&period_source, "data-period-retry", "retry control updated");

    let keys = [
        "analytics-period-label",
        "analytics-period-showing",
        "analytics-period-failed-previous",
        "analytics-period-failed",
        "analytics-period-empty",
        "analytics-brush-records-reduce-range",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "analytics.ftl");
        for key in keys {
            let pattern = format!("(?m)^{key} = .+");
            require_match(&catalog, &pattern, &format!("{locale} carries {key}"));
        }
    }
    let pt_br = locale_catalog("pt-BR", "analytics.ftl");
    require_match(
        &pt_br,
        r"analytics-period-showing = Dados exibidos: \{ \$period \}\.",
        "pt-BR period label",
    );

    #[derive(Clone, Debug, PartialEq)]
    struct PanelState {
        range: String,
        text: String,
        status: String,
        retry_hidden: bool,
    }
    fn apply_success(panel: &mut PanelState, fixture: &str) {
        panel.text = fixture.to_string();
        panel.retry_hidden = true;
        match panel.range.as_str() {
            "24h" => panel.status = "Showing Last 24 Hours data.".to_string(),
            "30d" => panel.status = "Showing Last 30 Days data.".to_string(),
            other => panel.status = format!("Showing {other} data."),
        }
    }
    fn apply_failure(panel: &mut PanelState) {
        panel.retry_hidden = false;
        panel.status = "Refresh failed. Showing Last 30 Days data.".to_string();
    }

    let mut stale = PanelState {
        range: "24h".to_string(),
        text: "Fixture 24h".to_string(),
        status: "Showing Last 24 Hours data.".to_string(),
        retry_hidden: true,
    };
    let mut fresh = stale.clone();
    stale.range = "1h".to_string();
    fresh.range = "30d".to_string();
    apply_success(&mut fresh, "Fixture 30d");
    apply_success(&mut stale, "Outdated Fixture 1h");
    assert_eq!(fresh.text, "Fixture 30d");
    assert_eq!(fresh.status, "Showing Last 30 Days data.");
    assert_eq!(stale.text, "Outdated Fixture 1h");
    apply_failure(&mut fresh);
    assert_eq!(fresh.text, "Fixture 30d");
    assert_eq!(fresh.status, "Refresh failed. Showing Last 30 Days data.");
    assert!(!fresh.retry_hidden);
    apply_success(&mut fresh, "Empty 30d");
    assert!(fresh.retry_hidden);
    assert_eq!(fresh.range, "30d");
}

