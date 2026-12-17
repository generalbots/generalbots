//! Rust port of the dashboard assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js
//! (mapped from 56_reporting_dashboard.js behaviour).

use super::reporting_model::{escape_html, MAX_ITEMS};
use super::support::{require_all, require_text, suite};
use serde_json::{json, Value};

const DASH_SRC: &str = "sheet/js/modules-sheet-advanced/56_reporting_dashboard.js";
const TYPES: &[&str] = &["chart", "table", "kpi", "sparkline"];

#[derive(Clone, Debug, PartialEq)]
pub struct ValidWidget {
    pub title: String,
    pub source: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub col: i64,
    pub row: i64,
    pub w: i64,
    pub h: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dashboard {
    pub id: String,
    pub title: String,
    pub widgets: Vec<Widget>,
}

#[derive(Clone, Debug, Default)]
pub struct DashboardStore {
    pub dashboards: Vec<Dashboard>,
    pub seq: usize,
}

fn field_text(fields: &Value, key: &str) -> String {
    match fields.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) if *flag => "true".to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn clamp_number(raw: Option<&Value>, min: i64, max: i64, fallback: i64) -> i64 {
    let parsed = match raw {
        None | Some(Value::Null) => f64::NAN,
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) => value,
            None => f64::NAN,
        },
        Some(Value::String(text)) => match text.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => f64::NAN,
        },
        _ => f64::NAN,
    };
    if !parsed.is_finite() {
        return fallback;
    }
    (parsed.round() as i64).max(min).min(max)
}

pub fn validate_widget(fields: Option<&Value>) -> Result<ValidWidget, String> {
    let empty = json!({});
    let data = match fields {
        Some(value) if value.is_object() => value,
        _ => &empty,
    };
    let title = field_text(data, "title").trim().to_string();
    let source = field_text(data, "source").trim().to_string();
    let kind = field_text(data, "type");
    if title.is_empty() || source.is_empty() || !TYPES.contains(&kind.as_str()) {
        return Err("sheet-rpt-invalid-widget".to_string());
    }
    Ok(ValidWidget {
        title: title.chars().take(80).collect(),
        source: source.chars().take(120).collect(),
        kind,
    })
}

impl DashboardStore {
    fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        format!("{prefix}-{}-{}", self.seq, 50000)
    }

    pub fn create_dashboard(&mut self, title: &str) -> Result<Dashboard, String> {
        let name: String = title.trim().chars().take(80).collect();
        if name.is_empty() {
            return Err("sheet-rpt-dash-needs-title".to_string());
        }
        let id = self.next_id("dash");
        let created = Dashboard { id, title: name, widgets: Vec::new() };
        self.dashboards.push(created.clone());
        Ok(created)
    }

    pub fn add_widget(&mut self, dashboard_id: &str, fields: &Value) -> Result<ValidWidget, String> {
        let valid = validate_widget(Some(fields))?;
        let id = self.next_id("widget");
        let position = self.dashboards.iter().position(|dashboard| dashboard.id == dashboard_id);
        let index = match position {
            Some(found) => found,
            None => return Err("sheet-rpt-dash-missing".to_string()),
        };
        let dashboard = match self.dashboards.get_mut(index) {
            Some(found) => found,
            None => return Err("sheet-rpt-dash-missing".to_string()),
        };
        if dashboard.widgets.len() < MAX_ITEMS {
            let col = clamp_number(fields.get("col"), 1, 12, 1);
            let row = clamp_number(fields.get("row"), 1, 12, 1);
            let w = clamp_number(fields.get("w"), 1, 12, 3);
            let h = clamp_number(fields.get("h"), 1, 6, 2);
            dashboard.widgets.push(Widget {
                id,
                kind: valid.kind.clone(),
                title: valid.title.clone(),
                source: valid.source.clone(),
                col,
                row,
                w,
                h,
            });
            let count = dashboard.widgets.len() as i64;
            if let Some(last) = dashboard.widgets.last_mut() {
                last.col = ((count - 1) * 3) % 12 + 1;
                last.row = ((count - 1) / 4) * 2 + 1;
            }
        }
        Ok(valid)
    }

    pub fn remove_widget(&mut self, dashboard_id: &str, widget_id: &str) -> bool {
        for dashboard in &mut self.dashboards {
            if dashboard.id == dashboard_id {
                dashboard.widgets.retain(|widget| widget.id != widget_id);
            }
        }
        true
    }
}

pub fn sparkline_points(seed: &str) -> String {
    let chars: Vec<char> = seed.chars().collect();
    let mut value: i64 = 20;
    let mut points = Vec::new();
    for index in 0..8 {
        let code = if chars.is_empty() {
            65
        } else {
            let at = (index as usize) % chars.len();
            let found = match chars.get(at) {
                Some(ch) => *ch as i64,
                None => 0,
            };
            if found == 0 { 65 } else { found }
        };
        value = (value + (code % 7) - 3).max(2).min(28);
        points.push(format!("{},{}", index * 10, 30 - value));
    }
    points.join(" ")
}

pub fn widget_child_count(kind: &str, removable: bool) -> usize {
    let extra = match kind {
        "sparkline" | "kpi" | "table" => 1,
        _ => 0,
    };
    2 + extra + if removable { 1 } else { 0 }
}

pub fn grid_placement(col: i64, row: i64, w: i64, h: i64) -> (String, String) {
    (format!("{col} / span {w}"), format!("{row} / span {h}"))
}

#[test]
fn reporting_dashboard_types_and_validate_widget() {
    assert_eq!(TYPES, &["chart", "table", "kpi", "sparkline"][..]);
    let ok = validate_widget(Some(&json!({ "title": "<t>", "source": "<s>", "type": "chart" })));
    assert_eq!(
        ok,
        Ok(ValidWidget {
            title: "<t>".to_string(),
            source: "<s>".to_string(),
            kind: "chart".to_string(),
        })
    );
    assert_eq!(
        validate_widget(Some(&json!({ "title": "", "source": "<s>", "type": "chart" }))),
        Err("sheet-rpt-invalid-widget".to_string())
    );
    assert!(validate_widget(Some(&json!({ "title": "<t>", "source": "", "type": "chart" }))).is_err());
    assert!(validate_widget(Some(&json!({ "title": "<t>", "source": "<s>", "type": "pie" }))).is_err());
    let long_title = "t".repeat(89);
    let long_source = "s".repeat(129);
    let long = validate_widget(Some(&json!({
        "title": long_title, "source": long_source, "type": "kpi"
    })));
    match long {
        Ok(valid) => {
            assert_eq!(valid.title.chars().count(), 80);
            assert_eq!(valid.source.chars().count(), 120);
        }
        Err(_) => assert!(false, "long widget fields must validate"),
    }
    let src = suite(DASH_SRC);
    require_all(
        &src,
        &[
            "var TYPES = [\"chart\", \"table\", \"kpi\", \"sparkline\"];",
            "function validateWidget(fields) {",
            "if (!title || !source || TYPES.indexOf(type) < 0) {",
            "return { ok: false, key: \"sheet-rpt-invalid-widget\", fallback: \"Enter a title, a source and a widget type.\" };",
            "return { ok: true, title: title.slice(0, 80), source: source.slice(0, 120), type: type };",
            "TYPES: TYPES,",
        ],
        "dashboard types and validateWidget contract",
    );
}

#[test]
fn reporting_dashboard_create_and_auto_layout() {
    let mut store = DashboardStore::default();
    assert_eq!(store.create_dashboard("   "), Err("sheet-rpt-dash-needs-title".to_string()));
    let created = match store.create_dashboard("  Overview  ") {
        Ok(found) => found,
        Err(_) => {
            assert!(false, "trimmed dashboard title must validate");
            return;
        }
    };
    assert_eq!(created.title, "Overview");
    assert!(created.widgets.is_empty());
    assert_eq!(store.dashboards.len(), 1);

    let id = created.id.clone();
    let expected = [(1_i64, 1_i64), (4, 1), (7, 1), (10, 1), (1, 3)];
    for position in expected {
        let fields = json!({
            "title": "<w>", "source": "<s>", "type": "chart",
            "col": 99, "row": 99, "w": 99, "h": 99
        });
        assert!(store.add_widget(&id, &fields).is_ok());
        let count = store.dashboards[0].widgets.len();
        let last = &store.dashboards[0].widgets[count - 1];
        assert_eq!((last.col, last.row), position);
    }
    let widgets = &store.dashboards[0].widgets;
    assert_eq!(widgets.len(), 5);
    assert!(widgets.iter().all(|widget| widget.w == 12 && widget.h == 6));

    let src = suite(DASH_SRC);
    require_all(
        &src,
        &[
            "function createDashboard(title) {",
            "var name = String(title == null ? \"\" : title).trim().slice(0, 80);",
            "if (!name) return { ok: false, key: \"sheet-rpt-dash-needs-title\", fallback: \"Enter a dashboard title.\" };",
            "dashboard.widgets[dashboard.widgets.length - 1].col = ((count - 1) * 3) % 12 + 1;",
            "dashboard.widgets[dashboard.widgets.length - 1].row = Math.floor((count - 1) / 4) * 2 + 1;",
        ],
        "createDashboard/layout contract",
    );
}

#[test]
fn reporting_dashboard_max_items_known_bug_and_missing_dashboard() {
    let mut store = DashboardStore::default();
    let id = match store.create_dashboard("<d>") {
        Ok(found) => found.id,
        Err(_) => {
            assert!(false, "dashboard creation fixture");
            return;
        }
    };
    for _ in 0..MAX_ITEMS {
        let fields = json!({ "title": "<w>", "source": "<s>", "type": "chart" });
        assert!(store.add_widget(&id, &fields).is_ok());
    }
    let before = store.dashboards[0].widgets.len();
    let over = json!({ "title": "<over>", "source": "<s>", "type": "chart" });
    let result = store.add_widget(&id, &over);
    assert!(result.is_ok(), "known bug: addWidget still reports ok at MAX_ITEMS");
    assert_eq!(store.dashboards[0].widgets.len(), before);
    assert_eq!(before, MAX_ITEMS);

    assert_eq!(
        store.add_widget("missing", &over),
        Err("sheet-rpt-dash-missing".to_string())
    );
    let first = match store.create_dashboard("<a>") {
        Ok(found) => found.id,
        Err(_) => String::new(),
    };
    let second = match store.create_dashboard("<b>") {
        Ok(found) => found.id,
        Err(_) => String::new(),
    };
    let one = json!({ "title": "<one>", "source": "<s>", "type": "chart" });
    let two = json!({ "title": "<two>", "source": "<s>", "type": "chart" });
    assert!(store.add_widget(&first, &one).is_ok());
    assert!(store.add_widget(&second, &two).is_ok());
    let widget_id = match store.dashboards.iter().find(|d| d.id == first)
        .and_then(|d| d.widgets.first()).map(|w| w.id.clone()) {
        Some(found) => found,
        None => String::new(),
    };
    store.remove_widget(&first, &widget_id);
    let first_dash = match store.dashboards.iter().find(|d| d.id == first) {
        Some(found) => found,
        None => {
            assert!(false, "first dashboard exists");
            return;
        }
    };
    let second_dash = match store.dashboards.iter().find(|d| d.id == second) {
        Some(found) => found,
        None => {
            assert!(false, "second dashboard exists");
            return;
        }
    };
    assert_eq!(first_dash.widgets.len(), 0);
    assert_eq!(second_dash.widgets.len(), 1);

    let src = suite(DASH_SRC);
    require_all(
        &src,
        &[
            "if (dashboard && dashboard.widgets.length < C.MAX_ITEMS) {",
            "if (!dashboard) return { ok: false, key: \"sheet-rpt-dash-missing\", fallback: \"Create a dashboard first.\" };",
            "function removeWidget(dashboardId, widgetId) {",
            "if (dashboard.id === dashboardId) {",
            "dashboard.widgets = dashboard.widgets.filter(function (widget) { return widget.id !== widgetId; });",
        ],
        "dashboard MAX_ITEMS/removeWidget contract",
    );
}

#[test]
fn reporting_dashboard_sparkline_points() {
    let points = sparkline_points("Growth");
    assert_eq!(points, sparkline_points("Growth"));
    assert_eq!(sparkline_points("").split(' ').count(), 8);
    let pairs: Vec<Vec<i64>> = points
        .split(' ')
        .filter_map(|pair| {
            let parts: Vec<&str> = pair.split(',').collect();
            if parts.len() != 2 {
                return None;
            }
            let x = parts[0].parse::<i64>().ok()?;
            let y = parts[1].parse::<i64>().ok()?;
            Some(vec![x, y])
        })
        .collect();
    assert_eq!(pairs.len(), 8);
    let xs: Vec<i64> = pairs.iter().map(|pair| pair[0]).collect();
    assert_eq!(xs, vec![0, 10, 20, 30, 40, 50, 60, 70]);
    assert!(pairs.iter().all(|pair| pair[1] >= 2 && pair[1] <= 28));
    let src = suite(DASH_SRC);
    require_all(
        &src,
        &[
            "function sparklinePoints(seed) {",
            "var code = text.charCodeAt(i % Math.max(1, text.length)) || 65;",
            "value = Math.max(2, Math.min(28, value + (code % 7) - 3));",
            "points.push(i * 10 + \",\" + (30 - value));",
        ],
        "sparklinePoints contract",
    );
}

#[test]
fn reporting_dashboard_widget_node_contract() {
    assert_eq!(
        grid_placement(2, 3, 4, 5),
        ("2 / span 4".to_string(), "3 / span 5".to_string())
    );
    assert_eq!(widget_child_count("chart", false), 2);
    assert_eq!(widget_child_count("kpi", false), 3);
    assert_eq!(widget_child_count("table", false), 3);
    assert_eq!(widget_child_count("sparkline", false), 3);
    assert_eq!(widget_child_count("chart", true), 3);
    assert_eq!(escape_html(Some("<w>")), "&lt;w&gt;");
    let src = suite(DASH_SRC);
    require_all(
        &src,
        &[
            "function widgetNode(widget, ctx) {",
            "card.style.gridColumn = String(widget.col) + \" / span \" + String(widget.w);",
            "card.style.gridRow = String(widget.row) + \" / span \" + String(widget.h);",
            "card.appendChild(C.element(\"h4\", \"ss-rpt-widget-title\", widget.title));",
            "card.appendChild(C.element(\"p\", \"ss-rpt-widget-source\", widget.source));",
            "if (widget.type === \"sparkline\") {",
            "svg.setAttribute(\"viewBox\", \"0 0 70 30\");",
            "var line = document.createElementNS(\"http://www.w3.org/2000/svg\", \"polyline\");",
            "card.appendChild(C.element(\"p\", \"ss-rpt-widget-kpi\", t(\"sheet-rpt-dash-kpi-value\", \"Local KPI preview\")));",
            "card.appendChild(C.element(\"div\", \"ss-rpt-widget-table\", t(\"sheet-rpt-dash-table-value\", \"Range preview: {range}\", { range: widget.source })));",
            "if (ctx && ctx.onRemove) {",
            "var remove = C.element(\"button\", \"ss-rpt-button-quiet\", t(\"sheet-rpt-dash-remove\", \"Remove widget\"));",
        ],
        "widgetNode contract",
    );
}
