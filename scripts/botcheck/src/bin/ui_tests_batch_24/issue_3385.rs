use super::common::{find_root, must_all, read_repo, read_suite};
use regex::Regex;

#[test]
fn monitoring_live_telemetry_is_honest_offline_contract() {
    let root = find_root();
    let telemetry = read_suite(&root, "monitoring/live-telemetry.js");
    let snapshot = read_repo(
        &root,
        "botserver/crates/botmonitoring/src/live_snapshot.rs",
    );
    let css = read_suite(&root, "monitoring/telemetry-status.css");
    let html = read_suite(&root, "monitoring/partials/01_live_view.html");

    // 1. Source, scope, last successful sample and freshness threshold are shown.
    assert!(snapshot.contains("source: &'static str") && snapshot.contains("scope: &'static str"));
    assert!(snapshot.contains("observed_at: Option<String>") && snapshot.contains("age_seconds"));
    assert!(snapshot.contains("FRESHNESS_THRESHOLD_SECONDS: i64 = 90"));
    assert!(
        snapshot.contains("freshness_threshold_seconds")
            && snapshot.contains("connection: \"connected\"")
    );
    must_all(
        &telemetry,
        &["sample.source", "observed", "Freshness window"],
        "telemetry provenance",
    );

    // 2. Missing samples are unknown, never a healthy zero.
    assert!(Regex::new(r"fn classify\(")
        .expect("regex")
        .is_match(&snapshot));
    assert!(Regex::new(r#"None => "unknown"|classify\(None, Utc::now\(\)\), "unknown""#)
        .expect("regex")
        .is_match(&snapshot));
    assert!(snapshot.contains("missing_samples_are_unknown_not_zero"));
    assert!(
        snapshot.contains("status: \"unknown\"")
            && Regex::new(r#"error: Some\(format!\("no sample for"#)
                .expect("regex")
                .is_match(&snapshot)
    );
    assert!(telemetry
        .contains(r#"sample.value === null || sample.value === undefined) return "—""#));

    // 3. A stopped feed marks stale/offline and keeps the last sample.
    must_all(
        &telemetry,
        &[
            "function markOffline(",
            "markOffline()",
            "Telemetry unavailable",
            "Stale — showing the last sample",
            "data-telemetry-retry",
            "retry.addEventListener(\"click\", poll)",
            "state.lastOk",
            "status !== \"unknown\"",
        ],
        "telemetry offline state",
    );

    // 4. Decorative motion follows real traffic and reduced motion.
    must_all(
        &telemetry,
        &[
            "prefers-reduced-motion: reduce",
            "pauseAnimations()",
            "renderActivity(snapshot)",
            "activity ||",
        ],
        "telemetry motion",
    );
    assert!(css.contains("prefers-reduced-motion: reduce"));

    // 5. One subscription per mount; close stops polling.
    must_all(
        &telemetry,
        &[
            "if (state.root === root && state.attached) return",
            "if (state.timer) {",
            "function stop()",
            "gb-window-close",
            "stop();",
            "pagehide",
            "beforeunload",
            "if (document.hidden) return",
        ],
        "telemetry lifecycle",
    );
    assert!(Regex::new(r"if \(state\.timer\) \{\s*clearInterval\(state\.timer\)")
        .expect("regex")
        .is_match(&telemetry));

    // 6. The partial begins unknown, with a visible stale/live status strip.
    must_all(
        &html,
        &[
            "data-telemetry-state=\"unknown\"",
            "data-telemetry-retry",
            "data-telemetry-stamp",
            "data-telemetry-meta=",
        ],
        "telemetry partial",
    );
}
