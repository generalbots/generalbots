//! Port of `issue_3972_monitoring_paused_compare_offline.js`.

use super::common::{read_text, Checks, LOCALES};
use super::monitoring_compare_model::{
    cell, row_of, snapshot, stamp_iso, MonitoringModel,
};
use serde_json::json;
use std::path::Path;

const KEYS: [&str; 14] = [
    "monitoring-compare-open",
    "monitoring-compare-title",
    "monitoring-compare-times",
    "monitoring-compare-before",
    "monitoring-compare-latest",
    "monitoring-compare-change",
    "monitoring-compare-empty",
    "monitoring-compare-missing",
    "monitoring-compare-new",
    "monitoring-compare-unit-changed",
    "monitoring-compare-unavailable",
    "monitoring-compare-unchanged",
    "monitoring-compare-changed",
    "monitoring-compare-offline",
];

pub fn run(root: &Path, checks: &mut Checks) {
    for locale in LOCALES {
        let ftl = read_text(&root, &format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in KEYS {
            checks.check(
                ftl.contains(&format!("{key} =")),
                format!("{locale} carries {key}"),
            );
        }
    }

    let live_telemetry = read_text(root, "botui/ui/suite/monitoring/live-telemetry.js");
    let compare = read_text(root, "botui/ui/suite/monitoring/telemetry-compare.js");
    let live_updates = read_text(root, "botui/ui/suite/js/live-updates.js");
    for (needle, label) in [
        (
            "if (live && live.isPaused()) state.compare && state.compare.offer(snapshot);",
            "paused snapshots are offered to the comparator",
        ),
        (
            "if (state.compare) state.compare.markUnavailable();",
            "offline polls mark the comparison unavailable",
        ),
        (
            "if (state.compare) state.compare.captureBaseline(state.displayedSnapshot);",
            "pause captures the frozen snapshot as baseline",
        ),
        (
            "if (state.compare) state.compare.clear();",
            "resume clears the comparison",
        ),
    ] {
        checks.contains_in(&live_telemetry, needle, label);
    }
    for (needle, label) in [
        ("Missing in latest sample", "missing latest values stay unavailable"),
        ("Not in paused sample", "new values have no invented before value"),
        ("Units changed", "unit changes stay unavailable"),
        ("telemetry is offline", "offline comparison is explicit"),
        ("data-compare-state=", "rows expose a comparison state"),
    ] {
        checks.contains_in(&compare, needle, label);
    }
    checks.contains_in(
        &live_updates,
        "LiveView.prototype.offer = function (payload)",
        "the shared live-view controller queues paused snapshots",
    );

    let t1 = "2026-12-15T10:00:00Z";
    let t2 = "2026-12-15T10:00:05Z";
    let t3 = "2026-12-15T10:00:10Z";
    let sample1 = snapshot(
        t1,
        json!([
            {"id": "cpu", "value": 42, "unit": "%", "status": "live", "observed_at": t1, "source": "host"},
            {"id": "memory", "value": 55, "unit": "%", "status": "live", "observed_at": t1, "source": "host"},
            {"id": "disk", "value": 70, "unit": "%", "status": "live", "observed_at": t1, "source": "host"},
            {"id": "sessions", "value": 10, "unit": "count", "status": "live", "observed_at": t1, "source": "app"},
        ]),
        json!([
            {"id": "postgresql", "text": "running", "observed_at": t1},
            {"id": "cache", "text": "running", "observed_at": t1},
        ]),
    );
    let sample2 = snapshot(
        t2,
        json!([
            {"id": "cpu", "value": 88, "unit": "%", "status": "live", "observed_at": t2, "source": "host"},
            {"id": "memory", "value": 60, "unit": "%", "status": "live", "observed_at": t2, "source": "host"},
            {"id": "disk", "value": 71, "unit": "%", "status": "live", "observed_at": t2, "source": "host"},
            {"id": "sessions", "value": 20, "unit": "count", "status": "live", "observed_at": t2, "source": "app"},
        ]),
        json!([
            {"id": "postgresql", "text": "running", "observed_at": t2},
            {"id": "cache", "text": "running", "observed_at": t2},
        ]),
    );
    let sample3 = snapshot(
        t3,
        json!([
            {"id": "cpu", "value": 45, "unit": "%", "status": "live", "observed_at": t3, "source": "host"},
            {"id": "memory", "value": 0.62, "unit": "ratio", "status": "live", "observed_at": t3, "source": "host"},
            {"id": "sessions", "value": 12, "unit": "count", "status": "live", "observed_at": t3, "source": "app"},
        ]),
        json!([
            {"id": "postgresql", "text": "stopped", "observed_at": t3},
            {"id": "botmodels", "text": "running", "observed_at": t3},
        ]),
    );

    let mut env = MonitoringModel::new();
    env.deliver(&sample1);
    checks.check(
        env.cpu_value == "42.0%",
        "the live dashboard shows sample 1",
    );
    checks.check(
        env.compare_open_hidden && env.compare_panel_hidden,
        "the comparison is not offered before pausing",
    );

    env.pause_focused = true;
    env.click_pause();
    checks.check(
        env.root_telemetry_state == "paused",
        "pause freezes the dashboard state",
    );
    checks.check(
        env.compare_open_hidden,
        "no comparison is offered until a newer sample arrives",
    );

    env.poll();
    env.deliver(&sample2);
    checks.check(
        env.cpu_value == "42.0%",
        "sample 2 does not overwrite the frozen tile",
    );
    checks.check(
        !env.compare_open_hidden,
        "a newer paused sample offers Compare updates",
    );

    env.poll();
    env.deliver(&sample3);
    checks.check(
        env.cpu_value == "42.0%",
        "sample 3 still leaves the frozen reading intact",
    );
    checks.check(
        env.root_telemetry_state == "paused",
        "paused state stays frozen",
    );
    checks.check(
        !env.compare_open_hidden && env.compare_panel_hidden,
        "the comparison is offered as an explicit panel",
    );
    checks.check(
        env.compare_open_expanded == "false",
        "the compare control is collapsed",
    );

    env.compare_open_focused = true;
    env.click_compare_open();
    checks.check(
        !env.compare_panel_hidden && env.compare_open_expanded == "true",
        "Compare updates opens the comparison panel",
    );
    checks.check(
        env.compare_times.contains(&stamp_iso(t1)),
        "the comparison shows the paused sample time",
    );
    checks.check(
        env.compare_times.contains(&stamp_iso(t3)),
        "the comparison shows the latest sample time",
    );
    checks.check(
        !env.compare_times.contains(&stamp_iso(t2)),
        "the comparison ignores the intermediate sample",
    );

    let html = env.compare_body.clone();
    let cpu_row = row_of(&html, "metric:cpu");
    checks.check(
        cell(&cpu_row, "before") == "42.0%"
            && cell(&cpu_row, "latest") == "45.0%"
            && cell(&cpu_row, "change") == "+3.0%",
        "CPU pairs sample 1 and sample 3 with its change",
    );
    checks.check(
        cpu_row.contains("data-compare-state=\"ok\""),
        "CPU is a comparable measurement",
    );
    let memory_row = row_of(&html, "metric:memory");
    checks.check(
        memory_row.contains("data-compare-state=\"unavailable\"")
            && cell(&memory_row, "change") == "—"
            && memory_row.contains("Units changed"),
        "a unit change is unavailable with no fabricated change value",
    );
    let disk_row = row_of(&html, "metric:disk");
    checks.check(
        disk_row.contains("data-compare-state=\"unavailable\"")
            && cell(&disk_row, "latest") == "—"
            && disk_row.contains("Missing in latest sample"),
        "missing data in the latest sample stays unavailable",
    );
    let sessions_row = row_of(&html, "metric:sessions");
    checks.check(
        cell(&sessions_row, "change") == "+2",
        "count changes show the numeric delta",
    );
    let pg_row = row_of(&html, "service:postgresql");
    checks.check(
        pg_row.contains("data-compare-state=\"ok\"") && cell(&pg_row, "change") == "Changed",
        "a service status change is reported",
    );
    let cache_row = row_of(&html, "service:cache");
    checks.check(
        cache_row.contains("data-compare-state=\"unavailable\"")
            && cache_row.contains("Missing in latest sample"),
        "a service that disappeared is unavailable",
    );
    let new_row = row_of(&html, "service:botmodels");
    checks.check(
        new_row.contains("data-compare-state=\"unavailable\"")
            && new_row.contains("Not in paused sample"),
        "a service only in the latest sample has no invented before value",
    );

    env.click_compare_close();
    checks.check(
        env.compare_panel_hidden && env.compare_open_expanded == "false",
        "Close hides the comparison panel",
    );
    checks.check(
        env.compare_open_focused,
        "Close returns focus to Compare updates",
    );

    env.click_compare_open();
    env.poll();
    env.reject();
    checks.check(
        env.compare_body.contains("telemetry is offline"),
        "an offline poll marks the paused comparison unavailable",
    );
    checks.check(
        !env.compare_body.contains('+'),
        "no stale change values survive the offline state",
    );
    checks.check(
        env.cpu_value == "42.0%",
        "the frozen reading survives the offline poll",
    );

    env.pause_focused = true;
    env.click_pause();
    checks.check(
        env.compare_panel_hidden && env.compare_open_hidden,
        "resume clears the comparison panel and control",
    );
    checks.check(
        env.pause_focused,
        "resume preserves focus on the pause control",
    );
    checks.check(
        !env.root_live_paused,
        "resume leaves the paused state",
    );
}
