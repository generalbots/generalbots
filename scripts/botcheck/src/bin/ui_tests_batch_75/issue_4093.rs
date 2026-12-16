use crate::analytics_model::AnalyticsModel;
use crate::support::{count_literal, ftl_value, read, suite, Checks, LOCALES};

fn panel_has_load_trigger(page: &str) -> bool {
    let needle = "data-period-panel";
    let mut rest = page;
    while let Some(at) = rest.find(needle) {
        let tail = &rest[at..];
        let window: String = tail.chars().take(300).collect();
        if window.contains("hx-trigger=\"load\"") {
            return true;
        }
        rest = &rest[at + needle.len()..];
    }
    false
}

fn check_model(checks: &mut Checks) {
    let mut model = AnalyticsModel::new();
    model.load_scripts();
    checks.check(model.requests.len() == 4, "each window requests two panels at mount");
    checks.check(
        model.requests.iter().all(|item| item.range == "24h"),
        "initial requests read 24h",
    );
    model.mount();
    checks.check(
        model.requests.len() == 4,
        "reprocessing does not duplicate initial requests",
    );

    for item in 0..4 {
        model.finish(item, "Fixture 24h", false);
    }
    model.emit_change(0, "1h");
    checks.check(model.requests.len() == 6, "range change requests both panels");
    checks.check(
        model.requests[4..].iter().all(|item| item.range == "1h"),
        "quick range requests 1h",
    );
    checks.check(model.select_value(1) == "24h", "second window keeps 24h");

    model.emit_change(0, "30d");
    checks.check(model.requests.len() == 8, "monthly range requests both panels");
    checks.check(
        model.requests[6..].iter().all(|item| item.range == "30d"),
        "monthly requests 30d",
    );
    for item in 6..8 {
        model.finish(item, "Fixture 30d", false);
    }
    for item in 4..6 {
        model.finish(item, "Outdated Fixture 1h", false);
    }
    checks.check(
        model.panel_text(0, 0) == "Fixture 30d",
        "outdated response does not overwrite newer fixture",
    );
    checks.check(
        model.status_text(0, 0) == "Showing Last 30 Days data.",
        "status shows the selected 30d range",
    );

    model.refresh_click(0);
    checks.check(model.requests.len() == 10, "manual refresh requests each series once");
    checks.check(
        model.requests[8..].iter().all(|item| item.range == "30d"),
        "manual refresh keeps 30d",
    );
    model.finish(8, "", true);
    checks.check(
        model.panel_text(0, 0) == "Fixture 30d",
        "failure retains previous data",
    );
    checks.check(
        model.status_text(0, 0) == "Refresh failed. Showing Last 30 Days data.",
        "failure status keeps last displayed range",
    );
    checks.check(!model.retry_hidden(0, 0), "failure reveals retry");
    model.retry_click(0, 0);
    checks.check(model.requests.len() == 11, "retry refreshes only affected series");
    model.finish(10, "Empty 30d", false);
    checks.check(model.retry_hidden(0, 0), "success hides retry");
    let poll = model.request_now(0, 0);
    checks.check(poll.range == "30d", "poll reads selected range after empty success");

    model.popstate(0);
    checks.check(model.select_value(0) == "1h", "back restores 1h selector");
    checks.check(model.select_value(1) == "24h", "second window resets to 24h");
    let tail = &model.requests[model.requests.len() - 2..];
    checks.check(
        tail.iter().all(|item| item.range == "1h"),
        "back requests 1h for both panels",
    );
    model.popstate(1);
    checks.check(model.select_value(0) == "30d", "forward restores 30d selector");
    checks.check(
        model.requests.iter().all(|item| item.panel < 2),
        "unrelated panels are never requested",
    );
}

fn check_page_and_catalogues(checks: &mut Checks) {
    let page = suite("analytics/analytics.html");
    checks.check(
        count_literal(&page, "data-period-panel") == 2,
        "both timeseries charts participate",
    );
    checks.check(
        count_literal(&page, "hx-trigger=\"analytics-refresh, every 60s\"") == 2,
        "both panels use the named refresh event",
    );
    checks.check(
        count_literal(&page, "hx-sync=\"this:replace\"") == 2,
        "both panels replace their own request",
    );
    checks.check(count_literal(&page, "data-period-status") == 2, "both panels have status");
    checks.check(count_literal(&page, "data-period-retry") == 2, "both panels have retry");
    checks.contains(&page, "data-analytics-range", "selector is scoped");
    checks.contains(&page, "data-analytics-refresh", "refresh uses named event");
    let controller = page.find("analytics-periods.js");
    let history = page.find("analytics-brush-history.js");
    checks.check(
        match (controller, history) {
            (Some(a), Some(b)) => a > b,
            _ => false,
        },
        "controller loads after history",
    );
    checks.check(
        !panel_has_load_trigger(&page),
        "period charts no longer fire an unscoped plain load",
    );

    let keys = [
        "analytics-period-label",
        "analytics-period-showing",
        "analytics-period-failed-previous",
        "analytics-period-failed",
        "analytics-period-empty",
        "analytics-brush-records-reduce-range",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/analytics.ftl"));
        for key in keys {
            let value = ftl_value(&catalog, key);
            checks.check(
                matches!(&value, Some(text) if !text.is_empty()),
                format!("{locale} catalogs {key}"),
            );
        }
    }
    let pt_br = read("botlib/locales/pt-BR/analytics.ftl");
    checks.contains(
        &pt_br,
        "analytics-period-showing = Dados exibidos: { $period }.",
        "pt-BR keeps long label around period placeholder",
    );
}

#[test]
fn analytics_periods_4093() {
    let mut checks = Checks::new();
    check_model(&mut checks);
    check_page_and_catalogues(&mut checks);
    checks.finish("4093_analytics_periods");
}
