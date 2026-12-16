//! Source-contract checks for `issue_3477_offline.js` (#3477).

#[cfg(test)]
mod tests {
    use crate::batch::read_repo;
    use regex::Regex;

    fn matches(source: &str, pattern: &str) -> bool {
        Regex::new(pattern).expect("valid regex").is_match(source)
    }

    fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let Some(start_at) = source.find(start) else {
            return "";
        };
        let rest = &source[start_at + start.len()..];
        match rest.find(end) {
            Some(end_at) => &rest[..end_at],
            None => rest,
        }
    }

    #[test]
    fn source_contracts_pointer_keyboard_history_and_chat() {
        let brush = read_repo("botui/ui/suite/analytics/analytics-brush.js");
        let records = read_repo("botui/ui/suite/analytics/analytics-brush-records.js");
        let html = read_repo("botui/ui/suite/analytics/analytics.html");
        let history = read_repo("botui/ui/suite/analytics/analytics-brush-history.js");
        let chart = read_repo("botui/ui/suite/analytics/analytics-brush-chart.js");

        assert!(matches(&brush, r#"plot\.addEventListener\("pointerdown""#));
        assert!(matches(&brush, r#"plot\.addEventListener\("pointermove""#));
        assert!(matches(
            &brush,
            r#"event\.key === "ArrowRight" \|\| event\.key === "ArrowLeft""#
        ));
        assert!(matches(&brush, r"event\.shiftKey && model\.selection"));
        assert!(matches(&brush, r#"event\.key === "Enter""#));
        assert!(matches(
            &brush,
            r#"event\.key === "Home" \|\| event\.key === "Escape""#
        ));
        assert!(matches(&brush, "datetime-local"));
        assert!(matches(
            &brush,
            r#"ui\.__tableBtn\.setAttribute\("aria-pressed""#
        ));
        assert!(matches(
            &brush,
            r"api\.renderTable\(ui\.__table, series, selected\)"
        ));
        assert!(matches(&brush, "markStale") && matches(&brush, "htmx:responseError"));

        assert!(matches(&html, r"analytics-brush-records\.js"));
        assert!(matches(&html, r"analytics-brush-rate\.js"));
        assert!(matches(&html, r"analytics-brush-history\.js"));
        let rate_at = html.find("analytics-brush-rate.js").unwrap_or(usize::MAX);
        let history_at = html.find("analytics-brush-history.js").unwrap_or(usize::MAX);
        let chart_at = html.find("analytics-brush-chart.js").unwrap_or(0);
        assert!(rate_at < chart_at && history_at < chart_at);
        assert!(!matches(&brush, r"\.innerHTML\s*="));
        assert!(!matches(&records, r"\.innerHTML\s*="));

        assert!(matches(&brush, r"Metric: \{metric\}"));
        assert!(matches(&brush, r"Interval: \{interval\}"));
        assert!(matches(&brush, r"Permitted filters: \{filters\}"));
        let ask = between(&brush, "function askInChat", "function enhanceAll");
        assert!(!matches(
            ask,
            r#"buckets\.map\(function \(b\) \{ return b\.label \+ "=" \+ b\.value"#
        ));
        assert!(matches(&brush, r"fetch\(url\.replace"));
        assert!(matches(&brush, r"window\.GBEntityChat\.mount"));
        assert!(matches(&html, r"analytics-brush-chart\.js"));
        assert!(matches(&html, r"analytics-brush\.js"));

        assert!(matches(&history, "pushState") && matches(&history, "replaceState"));
        assert!(matches(&history, r#"addEventListener\("popstate""#));
        assert!(matches(&history, "htmx:historyRestore"));
        assert!(matches(&history, r"mergeHistoryState\("));
        assert!(matches(&history, r"Object\.assign\(\{\}, history\.state"));
        assert!(matches(&brush, r"GBBrushHistory\.capture\(push"));
        assert!(matches(&brush, r"captureHistory\(true, model\)"));
        assert!(matches(&brush, r"captureHistory\(false, model\)"));
        assert!(matches(&brush, "history.wire") && matches(&brush, "history.restore"));
        assert!(matches(&chart, "analytics-brush-no-denominator"));
        assert!(!matches(&chart, r"NaN\s*%") && !matches(&history, r"NaN\s*%"));
    }
}
