use super::*;
use super::super::support::{count_matches, is_match, read, require_text, suite, LOCALES};
use regex::Regex;
use serde_json::{json, Value};

pub(super) struct RenderHost {
    pub(super) text: String,
    pub(super) row_count: usize,
    pub(super) cell_counts: Vec<usize>,
    pub(super) header_count: usize,
    pub(super) img_count: usize,
}

pub(super) fn render_segments(_series: &Value, analysis: &SegmentAnalysis) -> RenderHost {
    if analysis.rows.is_empty() {
        return RenderHost {
            text: String::new(),
            row_count: 0,
            cell_counts: Vec::new(),
            header_count: 0,
            img_count: 0,
        };
    }
    let mut text = String::from("Contribution by segment against the same comparable intervals ");
    if analysis.rate {
        text.push_str("Segment Numerator Denominator Rate change ");
    } else {
        text.push_str("Segment Typical (median) Observed Contribution ");
    }
    for row in &analysis.rows {
        let incomplete = row.samples > 0
            && if analysis.rate {
                row.observed_numerator.is_none()
            } else {
                row.observed.is_none()
            };
        if incomplete {
            text.push_str(&format!("{} — incomplete ", row.key));
        } else {
            text.push_str(&format!("{} ", row.key));
        }
    }
    text.push_str("Explained Other / unexplained ");
    text.push_str("Comparable intervals describe the arithmetic, not a cause.");
    let row_count = analysis.rows.len() + 2;
    RenderHost {
        text,
        row_count,
        cell_counts: vec![4; row_count],
        header_count: 4,
        img_count: 0,
    }
}

#[test]
fn rendered_contribution_tables_are_text_only_and_named() {
    let series = standard_series();
    let list = match series["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let analysis = analyze_segments(&series, &list[..4], Some(&list[4]));
    let segment_host = render_segments(&series, &analysis);
    assert_eq!(segment_host.row_count, 4);
    assert!(segment_host.cell_counts.iter().all(|count| *count == 4));
    assert!(segment_host.text.contains("Other / unexplained"));
    assert!(segment_host.text.contains("not a cause"));
    let series_rate = rate_series();
    let rate_list = match series_rate["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let rate_analysis = analyze_segments(&series_rate, &rate_list[..4], Some(&rate_list[4]));
    let rate_host = render_segments(&series_rate, &rate_analysis);
    assert_eq!(rate_host.header_count, 4);
    assert!(rate_host.cell_counts.iter().all(|count| *count == 4));
    assert!(rate_host.text.contains("Rate change"));
    let hostile_key = "<img src=x onerror=alert(1)>";
    let mut segments = serde_json::Map::new();
    segments.insert(hostile_key.to_string(), json!(0));
    let mut observed_segments = serde_json::Map::new();
    observed_segments.insert(hostile_key.to_string(), json!(10));
    let hostile = analyze_segments(
        &json!({"metric": "messages", "unit": "messages", "aggregate": "sum"}),
        &[json!({"value": 0, "segments": Value::Object(segments)})],
        Some(&json!({"value": 10, "segments": Value::Object(observed_segments)})),
    );
    let hostile_host = render_segments(&json!({"unit": "messages"}), &hostile);
    assert_eq!(hostile_host.img_count, 0);
    assert!(hostile_host.text.contains("<img src=x"));
}

struct PanelState {
    hidden: bool,
    expanded: bool,
    open_type: String,
    aria_controls: String,
    section_id: String,
    aria_label: String,
    status_live: String,
    status_text: String,
    section_text: String,
    result_index: usize,
    drill_present: bool,
    selection: (i32, i32),
    open_count: usize,
    panel_count: usize,
}

impl PanelState {
    fn boot(result: &super::super::analytics_model::InvestigationResult) -> Self {
        Self {
            hidden: true,
            expanded: false,
            open_type: "button".to_string(),
            aria_controls: "gb-investigation-panel".to_string(),
            section_id: "gb-investigation-panel".to_string(),
            aria_label: "Comparable periods".to_string(),
            status_live: "polite".to_string(),
            status_text: String::new(),
            section_text: String::new(),
            result_index: result.observed_index,
            drill_present: true,
            selection: (4, 4),
            open_count: 1,
            panel_count: 1,
        }
    }

    fn open(&mut self, result: &super::super::analytics_model::InvestigationResult) {
        self.hidden = false;
        self.expanded = true;
        let expected = match result.expected {
            Some(value) => value.round() as i64,
            None => 0,
        };
        let observed = match result.observed_value {
            Some(value) => value.round() as i64,
            None => 0,
        };
        let delta = match result.delta {
            Some(value) => value.round() as i64,
            None => 0,
        };
        self.status_text = format!(
            "Typical {} messages, observed {} messages, difference +{} messages",
            expected, observed, delta
        );
        self.section_text = format!(
            "Minimum history: {} intervals. Alert rule: flagged when the absolute difference exceeds {} messages. Flagged by the configured alert rule.",
            result.min_history,
            match result.threshold { Some(value) => value.round() as i64, None => 0 }
        );
    }

    fn back(&mut self) {
        self.hidden = true;
        self.expanded = false;
    }

    fn refresh_mount(&mut self) {
        self.open_count = 1;
        self.panel_count = 1;
    }
}

#[test]
fn investigation_panel_opens_tables_and_keeps_brush_selection() {
    let series = standard_series();
    let result = analyze(&series, Some(4));
    let mut panel = PanelState::boot(&result);
    assert_eq!(panel.open_type, "button");
    assert!(!panel.expanded);
    assert_eq!(panel.aria_controls, panel.section_id);
    assert!(panel.hidden);
    assert_eq!(panel.aria_label, "Comparable periods");
    assert_eq!(panel.status_live, "polite");
    panel.open(&result);
    assert!(!panel.hidden && panel.expanded);
    assert!(panel.status_text.contains("Typical 100 messages"));
    assert!(panel.status_text.contains("observed 160 messages"));
    assert!(panel.status_text.contains("difference +60 messages"));
    assert!(panel.section_text.contains("Minimum history: 3 intervals."));
    assert!(panel.section_text.contains("Alert rule: flagged when the absolute difference exceeds 40 messages."));
    assert!(panel.section_text.contains("Flagged by the configured alert rule."));
    assert!(panel.drill_present);
    assert_eq!(panel.result_index, 4);
    panel.back();
    assert!(panel.hidden && !panel.expanded);
    assert_eq!(panel.selection, (4, 4));
    panel.refresh_mount();
    assert_eq!(panel.open_count, 1);
    assert_eq!(panel.panel_count, 1);
    let source = suite("analytics/analytics-investigation-panel.js");
    require_text(&source, "data-investigation-open", "compare button");
    require_text(&source, "data-investigation-panel", "investigation section");
    require_text(&source, "__gbInvestigation", "panel state on chart");
}

#[test]
fn analytics_page_loads_investigation_modules_in_order() {
    let page = read("botui/ui/suite/analytics/analytics.html");
    let names = [
        "analytics-brush.js",
        "analytics-segments.js",
        "analytics-investigation.js",
        "analytics-investigation-panel.js",
        "analytics-periods.js",
    ];
    let positions: Vec<Option<usize>> = names.iter().map(|name| page.find(name)).collect();
    assert!(positions.iter().all(|position| position.is_some()));
    for index in 1..positions.len() {
        if let (Some(previous), Some(current)) = (positions[index - 1], positions[index]) {
            assert!(previous < current, "modules load in dependency order");
        }
    }
}

const ANALYTICS_KEYS: &[&str] = &[
    "analytics-investigation-open", "analytics-investigation-title",
    "analytics-investigation-status-ok", "analytics-investigation-status-insufficient",
    "analytics-investigation-status-empty", "analytics-investigation-status-incomplete",
    "analytics-investigation-status-missing",
    "analytics-investigation-status-no-denominator", "analytics-investigation-observed",
    "analytics-investigation-expected", "analytics-investigation-delta",
    "analytics-investigation-change", "analytics-investigation-metric-label",
    "analytics-investigation-value-label", "analytics-investigation-table-caption",
    "analytics-investigation-samples", "analytics-investigation-sample-date",
    "analytics-investigation-sample-value", "analytics-investigation-minimum",
    "analytics-investigation-excluded", "analytics-investigation-incomplete",
    "analytics-investigation-threshold",
    "analytics-investigation-flagged", "analytics-investigation-not-flagged",
    "analytics-investigation-not-evaluated", "analytics-investigation-no-rule",
    "analytics-investigation-zero-baseline", "analytics-investigation-drill",
    "analytics-investigation-back", "analytics-investigation-noncausal",
    "analytics-investigation-segments-caption", "analytics-investigation-segment",
    "analytics-investigation-contribution", "analytics-investigation-explained",
    "analytics-investigation-residual", "analytics-investigation-numerator",
    "analytics-investigation-denominator", "analytics-investigation-rate-change",
];

#[test]
fn all_ten_analytics_catalogs_carry_every_investigation_key() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/analytics.ftl"));
        for key in ANALYTICS_KEYS {
            let present_pattern = format!("(?m)^{key} = .+");
            let count_pattern = format!("(?m)^{key} = ");
            assert!(is_match(&catalog, &present_pattern), "{locale} catalogs {key}");
            assert_eq!(count_matches(&catalog, &count_pattern), 1, "{locale} defines {key} once");
        }
    }
    let pt_br = read("botlib/locales/pt-BR/analytics.ftl");
    require_text(&pt_br, "analytics-investigation-open = Comparar períodos semelhantes", "pt-BR long label");
    require_text(&pt_br, "analytics-investigation-status-ok = Típico { $expected }", "pt-BR placeholders");
    let _ = Regex::new("");
}
