//! Offline Rust botcheck regression for #4318.
//!
//! Verifies the existing Monitoring pause/compare/resume contract without
//! running Node, Python, Cargo sub-builds, a server or a browser.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const COMPARE_KEYS: [&str; 14] = [
    "monitoring-compare-open", "monitoring-compare-title", "monitoring-compare-times",
    "monitoring-compare-before", "monitoring-compare-latest", "monitoring-compare-change",
    "monitoring-compare-empty", "monitoring-compare-missing", "monitoring-compare-new",
    "monitoring-compare-unit-changed", "monitoring-compare-unavailable",
    "monitoring-compare-unchanged", "monitoring-compare-changed",
    "monitoring-compare-offline",
];
const LIVE_UPDATE_KEYS: [&str; 7] = [
    "live-updates-more", "live-updates-resume", "live-updates-pause",
    "live-updates-pending", "live-updates-paused", "live-updates-resumed-applied",
    "live-updates-resumed",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn monitoring_pause_compare_and_resume_source_contracts() {
    let html = read("botui/ui/suite/monitoring/monitoring.html");
    let partial = read("botui/ui/suite/monitoring/partials/01_live_view.html");
    let telemetry = read("botui/ui/suite/monitoring/live-telemetry.js");
    let updates = read("botui/ui/suite/js/live-updates.js");
    let compare = read("botui/ui/suite/monitoring/telemetry-compare.js");
    let drill = read("botui/ui/suite/monitoring/live-drilldown.js");

    contains(&html, "id=\"monitoring-pause-updates\"", "pause control");
    contains(&html, "id=\"monitoring-pending\"", "pending count region");
    contains(&partial, "id=\"telemetry-compare-open\"", "compare trigger");
    contains(&partial, "id=\"telemetry-compare\"", "compare panel");
    contains(&partial, "id=\"telemetry-compare-close\"", "compare close control");
    contains(&partial, "id=\"telemetry-drilldown\"", "selected metric detail");

    contains(&updates, "this.pending += 1;", "paused samples count as pending");
    contains(&updates, "this.queued = payload;", "paused samples coalesce");
    contains(&updates, "this.pendingNode.hidden = this.pending <= 0;", "pending visibility");
    contains(&updates, "this.apply(this.queued);", "resume applies newest queued sample");
    contains(&updates, "this.pending = 0;", "resume clears pending count");
    contains(
        &updates,
        "if (typeof this.onResume === \"function\") this.onResume(received);",
        "resume handoff",
    );

    contains(
        &telemetry,
        "if (live && live.isPaused()) state.compare && state.compare.offer(snapshot);",
        "paused samples feed comparison only",
    );
    contains(&telemetry, "if (live) live.offer(snapshot);", "paused samples queue in live view");
    contains(
        &telemetry,
        "if (state.compare) state.compare.captureBaseline(state.displayedSnapshot);",
        "pause captures frozen readings",
    );
    contains(
        &telemetry,
        "if (state.compare) state.compare.markUnavailable();",
        "offline marks comparison unavailable",
    );
    contains(&telemetry, "live.offer(offlinePayload())", "offline feeds the paused queue");
    contains(&telemetry, "if (state.compare) state.compare.clear();", "resume clears comparison");
    contains(&telemetry, "window.__gbLiveDrilldown.refresh()", "resume refreshes selected detail");

    contains(&compare, "if (!latest)", "missing latest metric row");
    contains(&compare, "if (!before)", "missing paused metric row");
    contains(&compare, "monitoring-compare-unit-changed", "changed unit unavailable");
    contains(&compare, "monitoring-compare-unavailable", "unknown value unavailable");
    contains(&compare, "monitoring-compare-offline", "offline comparison state");
    contains(&compare, "function deltaText(diff, unit)", "numeric delta formatting");
    contains(&compare, "function onClose()", "compare close handler");
    contains(&compare, "openBtn.focus();", "close returns focus");
    contains(&compare, "state.baseline = null;", "resume discards baseline");
    contains(&compare, "state.latest = null;", "resume discards latest");

    contains(&drill, "state.current = id;", "selected metric is tracked");
    contains(&drill, "window.__gbLiveDrilldown.refresh = refresh", "detail refresh is exposed");
    contains(
        &drill,
        "if (!state.current || !state.panel || state.panel.hidden) return;",
        "refresh keeps the selected metric",
    );
    contains(&drill, "state.current);", "refresh reloads the selected metric");

    for locale in LOCALES {
        let system = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in COMPARE_KEYS {
            contains(&system, &format!("{key} ="), "compare locale key");
        }
        let common = read(&format!("botlib/locales/{locale}/common.ftl"));
        for key in LIVE_UPDATE_KEYS {
            contains(&common, &format!("{key} ="), "live-updates locale key");
        }
    }
}

#[derive(Clone)]
struct Metric { id: &'static str, value: f64, unit: &'static str }

#[derive(Clone)]
struct Snapshot { stamp: &'static str, metrics: Vec<Metric> }

impl Snapshot {
    fn metric(&self, id: &str) -> Option<&Metric> {
        self.metrics.iter().find(|metric| metric.id == id)
    }
}

enum Queued {
    Snapshot(Snapshot),
    Offline,
}

struct Dashboard {
    paused: bool,
    pending: usize,
    pending_visible: bool,
    queued: Option<Queued>,
    displayed: Option<Snapshot>,
    selected_metric: Option<&'static str>,
    detail_value: Option<String>,
    detail_refreshes: usize,
    apply_count: usize,
    compare_baseline: Option<Snapshot>,
    compare_latest: Option<Snapshot>,
    compare_unavailable: bool,
    compare_open: bool,
    compare_open_visible: bool,
    compare_focus_returned: bool,
    offline: bool,
}

impl Dashboard {
    fn new() -> Self {
        Self {
            paused: false,
            pending: 0,
            pending_visible: false,
            queued: None,
            displayed: None,
            selected_metric: None,
            detail_value: None,
            detail_refreshes: 0,
            apply_count: 0,
            compare_baseline: None,
            compare_latest: None,
            compare_unavailable: false,
            compare_open: false,
            compare_open_visible: false,
            compare_focus_returned: false,
            offline: false,
        }
    }

    fn format_metric(metric: &Metric) -> String {
        match metric.unit {
            "%" => format!("{:.1}%", metric.value),
            _ => format!("{}", metric.value),
        }
    }

    fn refresh_selected_detail(&mut self) {
        if let (Some(snapshot), Some(id)) = (&self.displayed, self.selected_metric) {
            self.detail_value = snapshot.metric(id).map(Self::format_metric);
            self.detail_refreshes += 1;
        }
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot) {
        self.apply_count += 1;
        self.offline = false;
        self.displayed = Some(snapshot);
        self.refresh_selected_detail();
    }

    fn select_metric(&mut self, id: &'static str) {
        self.selected_metric = Some(id);
        if let Some(snapshot) = &self.displayed {
            self.detail_value = snapshot.metric(id).map(Self::format_metric);
        }
    }

    fn sync_compare_controls(&mut self) {
        self.compare_open_visible = self.compare_baseline.is_some()
            && (self.compare_latest.is_some() || self.compare_unavailable);
        if !self.compare_open_visible {
            self.compare_open = false;
        }
    }

    fn pause(&mut self) {
        if self.paused {
            return;
        }
        self.paused = true;
        self.compare_baseline = self.displayed.clone();
        self.compare_latest = None;
        self.compare_unavailable = false;
        self.compare_open = false;
        self.sync_compare_controls();
    }

    fn offer_snapshot(&mut self, snapshot: Snapshot) {
        if !self.paused {
            self.apply_snapshot(snapshot);
            return;
        }
        self.compare_latest = Some(snapshot.clone());
        self.compare_unavailable = false;
        self.queued = Some(Queued::Snapshot(snapshot));
        self.pending += 1;
        self.pending_visible = true;
        self.sync_compare_controls();
    }

    fn offer_offline(&mut self) {
        if !self.paused {
            self.offline = true;
            return;
        }
        self.compare_latest = None;
        self.compare_unavailable = true;
        self.queued = Some(Queued::Offline);
        self.pending += 1;
        self.pending_visible = true;
        self.sync_compare_controls();
    }

    fn open_compare(&mut self) {
        if self.compare_baseline.is_some()
            && (self.compare_latest.is_some() || self.compare_unavailable)
        {
            self.compare_open = true;
        }
    }

    fn close_compare(&mut self) {
        self.compare_open = false;
        self.compare_focus_returned = true;
    }

    fn resume(&mut self) {
        if !self.paused {
            return;
        }
        self.paused = false;
        if let Some(payload) = self.queued.take() {
            match payload {
                Queued::Snapshot(snapshot) => self.apply_snapshot(snapshot),
                Queued::Offline => self.offline = true,
            }
        }
        self.pending = 0;
        self.pending_visible = false;
        self.compare_baseline = None;
        self.compare_latest = None;
        self.compare_unavailable = false;
        self.compare_open = false;
        self.compare_open_visible = false;
    }

    fn compare_row(&self, id: &str) -> (&'static str, &'static str, String) {
        if self.compare_unavailable {
            return ("unavailable", "monitoring-compare-offline", "—".to_string());
        }
        let before = self.compare_baseline.as_ref().and_then(|snapshot| snapshot.metric(id));
        let latest = self.compare_latest.as_ref().and_then(|snapshot| snapshot.metric(id));
        match (before, latest) {
            (_, None) => ("unavailable", "Missing in latest sample", "—".to_string()),
            (None, _) => ("unavailable", "Not in paused sample", "—".to_string()),
            (Some(before), Some(latest)) if before.unit != latest.unit => {
                ("unavailable", "monitoring-compare-unit-changed", "—".to_string())
            }
            (Some(before), Some(latest)) => {
                let diff = latest.value - before.value;
                let sign = if diff > 0.0 {
                    "+"
                } else if diff < 0.0 {
                    "-"
                } else {
                    ""
                };
                ("ok", "", format!("{sign}{:.1}%", diff.abs()))
            }
        }
    }
}

fn metric(id: &'static str, value: f64, unit: &'static str) -> Metric { Metric { id, value, unit } }

fn sample_cpu(stamp: &'static str, cpu: f64) -> Snapshot {
    Snapshot {
        stamp,
        metrics: vec![
            metric("cpu", cpu, "%"),
            metric("memory", 55.0, "%"),
            metric("disk", 70.0, "%"),
        ],
    }
}

fn sample_two() -> Snapshot {
    Snapshot {
        stamp: "10:00:05",
        metrics: vec![
            metric("cpu", 88.0, "%"),
            metric("memory", 60.0, "%"),
            metric("disk", 71.0, "%"),
        ],
    }
}

fn sample_three() -> Snapshot {
    Snapshot {
        stamp: "10:00:10",
        metrics: vec![
            metric("cpu", 45.0, "%"),
            metric("memory", 0.62, "ratio"),
            metric("sessions", 12.0, "count"),
        ],
    }
}

#[test]
fn monitoring_paused_selection_pending_compare_and_resume_model() {
    let mut dashboard = Dashboard::new();
    dashboard.offer_snapshot(sample_cpu("10:00:00", 42.0));
    dashboard.select_metric("cpu");
    assert_eq!(dashboard.apply_count, 1);
    assert_eq!(dashboard.detail_value.as_deref(), Some("42.0%"));
    assert!(!dashboard.compare_open_visible);

    dashboard.pause();
    assert!(dashboard.paused);
    assert!(!dashboard.compare_open_visible);
    dashboard.offer_snapshot(sample_two());
    dashboard.offer_snapshot(sample_three());

    assert_eq!(dashboard.pending, 2, "each paused sample raises the pending count");
    assert!(dashboard.pending_visible);
    assert_eq!(
        dashboard.displayed.as_ref().and_then(|sample| sample.metric("cpu")).map(|m| m.value),
        Some(42.0),
        "pause keeps the original reading fixed",
    );
    assert_eq!(dashboard.detail_value.as_deref(), Some("42.0%"));
    assert_eq!(dashboard.detail_refreshes, 1, "paused samples do not refresh detail");
    assert_eq!(dashboard.selected_metric, Some("cpu"));
    assert!(dashboard.compare_open_visible);
    assert!(!dashboard.compare_open);

    dashboard.open_compare();
    assert!(dashboard.compare_open);
    assert_eq!(dashboard.compare_baseline.as_ref().map(|s| s.stamp), Some("10:00:00"));
    assert_eq!(dashboard.compare_latest.as_ref().map(|s| s.stamp), Some("10:00:10"));
    let (state, note, change) = dashboard.compare_row("cpu");
    assert_eq!(state, "ok");
    assert_eq!(note, "");
    assert_eq!(change, "+3.0%");
    let (state, _, change) = dashboard.compare_row("memory");
    assert_eq!(state, "unavailable");
    assert_eq!(change, "—");
    let (state, note, _) = dashboard.compare_row("disk");
    assert_eq!(state, "unavailable");
    assert_eq!(note, "Missing in latest sample");
    let (state, note, _) = dashboard.compare_row("sessions");
    assert_eq!(state, "unavailable");
    assert_eq!(note, "Not in paused sample");

    dashboard.close_compare();
    assert!(!dashboard.compare_open);
    assert!(dashboard.compare_focus_returned);
    assert_eq!(dashboard.pending, 2, "closing comparison keeps the paused queue");

    dashboard.resume();
    assert!(!dashboard.paused);
    assert_eq!(dashboard.pending, 0);
    assert!(!dashboard.pending_visible);
    assert_eq!(dashboard.apply_count, 2, "resume applies newest queued sample once");
    assert_eq!(
        dashboard.displayed.as_ref().and_then(|sample| sample.metric("cpu")).map(|m| m.value),
        Some(45.0),
    );
    assert_eq!(dashboard.detail_value.as_deref(), Some("45.0%"));
    assert_eq!(dashboard.detail_refreshes, 2);
    assert_eq!(dashboard.selected_metric, Some("cpu"));
    assert!(!dashboard.compare_open_visible);
    assert!(dashboard.compare_baseline.is_none());
    assert!(dashboard.compare_latest.is_none());
}

#[test]
fn monitoring_paused_offline_compare_and_resume_model() {
    let mut dashboard = Dashboard::new();
    dashboard.offer_snapshot(sample_cpu("10:00:00", 42.0));
    dashboard.select_metric("cpu");
    dashboard.pause();
    dashboard.offer_offline();

    assert_eq!(dashboard.pending, 1);
    assert!(dashboard.pending_visible);
    assert!(dashboard.compare_open_visible);
    assert_eq!(
        dashboard.displayed.as_ref().and_then(|sample| sample.metric("cpu")).map(|m| m.value),
        Some(42.0),
    );
    assert_eq!(dashboard.detail_value.as_deref(), Some("42.0%"));

    dashboard.open_compare();
    assert!(dashboard.compare_open);
    let (state, note, change) = dashboard.compare_row("cpu");
    assert_eq!(state, "unavailable");
    assert_eq!(note, "monitoring-compare-offline");
    assert_eq!(change, "—");

    dashboard.close_compare();
    dashboard.resume();
    assert!(!dashboard.paused);
    assert_eq!(dashboard.pending, 0);
    assert!(!dashboard.pending_visible);
    assert_eq!(dashboard.apply_count, 1, "offline state is not a snapshot apply");
    assert!(dashboard.offline);
    assert_eq!(dashboard.selected_metric, Some("cpu"));
    assert_eq!(dashboard.detail_value.as_deref(), Some("42.0%"));
    assert!(!dashboard.compare_open_visible);
}
