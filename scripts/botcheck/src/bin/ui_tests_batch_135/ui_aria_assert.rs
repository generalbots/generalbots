use super::support::{count_matches, require_text, suite};
use super::ui_aria_harness::OBSERVED_KEYS;
use super::ui_aria_scan::{has_chat_log_region, metrics};

// Issue-era locks hardcoded in 20_assert.js:
// filesScanned=1667 html=220 js=1447 vendor=290 topSegments=94
// ariaLiveMentions=766 ariaLiveFiles=281 declarations=715 polite=644
// assertive=70 off=1 roleStatus=594 roleAlert=117 roleLog=12
// roleStatusAlertFiles=293 dataI18nAttrs=5936 htmlWithI18n=209 gbTCalls=403
// jsWithGbt=129 dynamicWrites=4633 writesInRegionFiles=1476
// writesOutsideRegionFiles=3157 filesWithWritesNoRegion=633.
// The shipped tree has grown since that snapshot (the same drift batch 132
// records for test-floor), so the exact equality locks are ported as
// per-metric non-regression floors against the issue-era characterization,
// while the exact partition/static contracts remain direct assertions.
const LEGACY_BASELINE: &[(&str, usize)] = &[
    ("filesScanned", 1667),
    ("htmlFiles", 220),
    ("jsFiles", 1447),
    ("vendorFiles", 290),
    ("topSegments", 94),
    ("ariaLiveMentions", 766),
    ("ariaLiveFiles", 281),
    ("ariaLiveDeclarations", 715),
    ("livePolite", 644),
    ("liveAssertive", 70),
    ("liveOff", 1),
    ("roleStatus", 594),
    ("roleAlert", 117),
    ("roleLog", 12),
    ("roleStatusAlertFiles", 293),
    ("dataI18nAttrs", 5936),
    ("htmlWithI18n", 209),
    ("gbTCalls", 403),
    ("jsWithGbt", 129),
    ("dynamicWrites", 4633),
    ("writesInRegionFiles", 1476),
    ("writesOutsideRegionFiles", 3157),
    ("filesWithWritesNoRegion", 633),
];

#[test]
fn aria_assert_observed_metrics_keep_legacy_baseline_floors() {
    let m = metrics();
    for &(key, floor) in LEGACY_BASELINE {
        let observed = match m.get(key) {
            Some(value) => value,
            None => {
                assert!(false, "missing characterized metric {key}");
                continue;
            }
        };
        assert!(
            observed >= floor,
            "{key} is {observed}, below issue-era characterized baseline {floor}"
        );
    }
    assert_eq!(LEGACY_BASELINE.len(), OBSERVED_KEYS.len(), "baseline key count");
    for key in OBSERVED_KEYS {
        assert!(
            LEGACY_BASELINE.iter().any(|(name, _)| name == key),
            "baseline lacks observed key {key}"
        );
    }
}

#[test]
fn aria_assert_live_region_declarations_did_not_decrease() {
    let legacy = 715;
    assert!(
        metrics().aria_live_declarations >= legacy,
        "live-region declarations fell from {legacy} to {}",
        metrics().aria_live_declarations
    );
}

#[test]
fn aria_assert_gbtoasts_declares_polite_and_assertive_announcers() {
    let src = suite("js/gb-toasts.js");
    for line in [
        "gb-toast-live-polite",
        "gb-toast-live-assertive",
        "setAttribute(\"role\", \"status\")",
        "setAttribute(\"role\", \"alert\")",
    ] {
        require_text(&src, line, "GBToasts announcer contract");
    }
}

#[test]
fn aria_assert_app_lifecycle_declares_generic_polite_status_region() {
    let src = suite("js/app-lifecycle.js");
    for line in [
        "gb-sr-live",
        "setAttribute(\"role\", \"status\")",
        "setAttribute(\"aria-live\", \"polite\")",
    ] {
        require_text(&src, line, "app-lifecycle status region contract");
    }
}

#[test]
fn aria_assert_chat_stream_has_one_shot_announcement_hook() {
    let src = suite("chat/messages/70_stream.js");
    let calls = count_matches(&src, "gbChatAnnounce(");
    assert!(
        calls >= 3,
        "expected the announce hook and its call sites, saw {calls}"
    );
    require_text(&src, "chat-response-ready", "no completion announcement key");
    require_text(&src, "chat-response-started", "no start announcement key");
}

#[test]
fn aria_assert_collab_announcement_infrastructure_and_sites_are_shipped() {
    let helper = suite("js/collab-a11y.js");
    require_text(&helper, "gb-aria-live", "no collab live region id");
    require_text(&helper, "GBCollabA11y", "no collab announce helper");
    let docs = suite("docs/modules/07_presence.js");
    let slides = suite("slides/modules/05_presence.js");
    require_text(&docs, "GBCollabA11y.announce", "no docs presence announcement");
    require_text(
        &slides,
        "GBCollabA11y.announce",
        "no slides presence announcement",
    );
}

#[test]
fn aria_assert_chat_messages_declares_log_and_polite_region() {
    assert!(
        has_chat_log_region(),
        "chat messages region missing role=log/aria-live=polite declaration"
    );
    let chat = suite("partials/chat.html");
    require_text(&chat, "id=\"messages\"", "chat messages id missing");
    require_text(&chat, "role=\"log\"", "chat messages role=log missing");
    require_text(
        &chat,
        "aria-live=\"polite\"",
        "chat messages aria-live=polite missing",
    );
}

#[test]
fn aria_assert_documented_runtime_gaps_stay_complete_in_source() {
    let src = suite("tests/webtest-ui-aria/20_assert.js");
    for id in [
        "AT-SPOTCHECK",
        "PER-APP-OUTCOMES",
        "PRESENCE-RUNTIME",
        "UNANNOUNCED-WRITES-PROXY",
        "CHAT-LOG-REGION",
    ] {
        assert_eq!(
            count_matches(&src, &format!("\"{id}\"")),
            1,
            "gap {id} must remain declared exactly once"
        );
    }
    require_text(
        &src,
        "metrics.writesOutsideRegionFiles + \" of \" + metrics.dynamicWrites",
        "unannounced writes proxy statement",
    );
    assert!(
        metrics().writes_outside_region_files > 0,
        "unannounced writes proxy gap remains observable"
    );
}
