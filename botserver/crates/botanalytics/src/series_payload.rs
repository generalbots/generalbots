//! Machine-readable chart series for the brush / drill-down layer (#3477).
//!
//! The analytics charts are rendered server-side. The brush needs the same
//! numbers the SVG drew, so each timeseries fragment carries an inert
//! `<script type="application/json">` payload: browsers never execute it, and
//! the client maps a pointer or keyboard selection to exact buckets. Table
//! totals and the CSV export therefore come from one source of truth.

/// Serialises `values` + `labels` into the inert series payload appended to a
/// chart fragment. An empty string means "no series" and the client falls back
/// to reading the rendered bars, so a serialisation failure never breaks the
/// chart itself.
pub fn render_series(
    metric: &str,
    unit: &str,
    aggregate: &str,
    values: &[f64],
    labels: &[String],
    filters: &[&str],
) -> String {
    let start = chrono::Utc::now() - chrono::Duration::hours((labels.len().max(1) - 1) as i64);
    let start = start.format("%Y-%m-%dT%H:00:00Z").to_string();
    render_timed_series(metric, unit, aggregate, values, labels, filters, (&start, "1h"))
}

/// Serializes an explicitly bounded rolling series using its SQL boundaries.
pub(crate) fn render_timed_series(
    metric: &str,
    unit: &str,
    aggregate: &str,
    values: &[f64],
    labels: &[String],
    filters: &[&str],
    timing: (&str, &str),
) -> String {
    let (start, interval) = timing;
    let buckets: Vec<serde_json::Value> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            serde_json::json!({
                "label": label,
                "value": values.get(i).copied().unwrap_or(0.0),
            })
        })
        .collect();
    let payload = serde_json::json!({
        "metric": metric,
        "unit": unit,
        "aggregate": aggregate,
        "interval": interval,
        "start": start,
        "filters": filters,
        // The brush appends the selected UTC window to this endpoint.
        "drilldown": "/api/ui/analytics/drilldown",
        "buckets": buckets,
    });
    match serde_json::to_string(&payload) {
        // `</` would terminate the surrounding script element; the JSON escape
        // for a forward slash keeps the payload inert without altering values.
        Ok(body) => format!(
            "<script type=\"application/json\" class=\"gb-chart-series\">{}</script>",
            body.replace("</", "<\\/")
        ),
        Err(error) => {
            log::warn!("chart series serialisation failed: {error}");
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::render_series;

    #[test]
    fn payload_carries_every_bucket() {
        let labels = vec!["0:00".to_string(), "1:00".to_string()];
        let html = render_series("messages", "messages", "sum", &[3.0, 4.0], &labels, &["messages.timeseries"]);
        assert!(html.starts_with("<script type=\"application/json\""));
        assert!(html.contains("\"metric\":\"messages\""));
        assert!(html.contains("\"value\":3.0"));
        assert!(html.contains("\"value\":4.0"));
        assert!(html.contains("messages.timeseries"));
        assert!(html.contains("\"drilldown\":\"/api/ui/analytics/drilldown\""));
    }

    #[test]
    fn payload_never_closes_the_script_tag_early() {
        let labels = vec!["</script>".to_string()];
        let html = render_series("messages", "messages", "sum", &[1.0], &labels, &[]);
        let closings = html.matches("</script>").count();
        assert_eq!(closings, 1);
    }
}
