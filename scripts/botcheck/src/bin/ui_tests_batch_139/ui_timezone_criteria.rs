use super::support::{
    compile, exists, read, read_string_array, require_match, require_text, suite,
};

struct Gap {
    id: &'static str,
    statement: &'static str,
    reason: &'static str,
}

struct KnownBug {
    id: &'static str,
    statement: &'static str,
    evidence: &'static str,
}

const GAPS: &[Gap] = &[
    Gap {
        id: "TZ-ORG-ZONE-DB",
        statement: "Per-org/branch IANA zone persisted in the database with a server-locale default is NOT shipped.",
        reason: "Only per-user localStorage is used: settings/settings-actions.js:296 and \
                 settings/main/07_appearance.js:156 write gb-timezone; no org/branch zone column \
                 is consumed by these sources. The issue expected a stored tenant zone.",
    },
    Gap {
        id: "TZ-DATE-NAIVE-AUDIT",
        statement: "The remaining date_naive call sites are NOT classified or migrated to tenant-local dates.",
        reason: "Hundreds of sites remain under botserver/crates (more across botserver and \
                 repo-wide). botserver/crates/botsettings/src/timezone.rs:119-128 documents that \
                 they are intentionally left for per-caller triage, so billing/schedule labels \
                 can still be UTC-derived.",
    },
    Gap {
        id: "TZ-BROWSER-CI-EVIDENCE",
        statement: "No browser UAT or CI cargo test evidence is produced by this offline harness.",
        reason: "The JS harness runs Node only and this Rust port is static plus pure models. \
                 DST/month-boundary Rust unit tests and the live suite timezone pickers still \
                 need CI cargo test -p botsettings and browser verification; those results are \
                 reported as outstanding, never fabricated.",
    },
];

const BUGS: &[KnownBug] = &[
    KnownBug {
        id: "TZ-AUTO-HARDCODED-UTC",
        statement: "Automation schedules use a 15-zone hardcoded picker and silently default an \
                    unlisted local zone to UTC.",
        evidence: "botui/ui/suite/automations/automations-state.js:61-67 and :441 \
                   (AUTO_TIMEZONES.includes(localTz) ? localTz : \"UTC\"); unlike settings/clock \
                   it never consults Intl.supportedValuesOf.",
    },
    KnownBug {
        id: "TZ-SETTINGS-INVALID-SAVED-ZONE",
        statement: "A saved zone that the IANA list rejects (for example a numeric UTC+05:30 \
                    fallback accepted by the Rust helper) is appended as a selectable option, \
                    not warned or normalized.",
        evidence: "botui/ui/suite/settings/settings-actions.js:215-217 \
                   (if (zones.indexOf(saved) === -1) zones = zones.concat([saved])); \
                   clock.js:106-136 then formats with that value via Intl and can fail.",
    },
];

#[test]
fn tz_criteria_digest_resolves_iana_and_local_dates() {
    let digest = read("botserver/crates/botsettings/src/settings_digest.rs");
    require_text(
        &digest,
        "pub use crate::timezone::{",
        "digest re-exports timezone helpers",
    );
    require_text(
        &digest,
        "match resolve_zone(timezone)",
        "resolve_zone dispatch in digest",
    );
    require_text(
        &digest,
        "Zone::Iana(tz)",
        "IANA branch in next_run_at",
    );
    require_text(
        &digest,
        "from_local_datetime(&next_local)",
        "DST-aware local resolution",
    );
    require_text(
        &digest,
        "day = local_date_in(timezone, now)",
        "week label uses tenant-local date",
    );
}

#[test]
fn tz_criteria_timezone_resolves_real_zones_before_utc_date() {
    let digest = read("botserver/crates/botsettings/src/settings_digest.rs");
    let tz = read("botserver/crates/botsettings/src/timezone.rs");
    require_text(&tz, "value.parse::<Tz>()", "chrono-tz IANA parse");
    require_match(
        &tz,
        r"instant\.with_timezone\(&tz\)\.date_naive\(\)",
        "local_date is zone-shifted",
    );
    require_text(
        &tz,
        "offset().fix().local_minus_utc()",
        "offset is DST-correct for the instant",
    );
    require_text(
        &digest,
        "LocalResult::Ambiguous",
        "ambiguous DST local time is handled in digest",
    );
}

#[test]
fn tz_criteria_unresolvable_zone_warns_and_falls_back_to_utc() {
    let tz = read("botserver/crates/botsettings/src/timezone.rs");
    require_text(
        &tz,
        "warn_unresolvable(value);",
        "unresolvable value is warned",
    );
    require_text(
        &tz,
        "Zone::Iana(Tz::UTC)",
        "explicit UTC fallback",
    );
    require_text(&tz, "falling back to UTC", "warning text");
    require_text(&tz, "MAX_WARNED_ZONES", "warning set is bounded");
}

#[test]
fn tz_criteria_numeric_utc_offset_remains_documented_fallback() {
    let tz = read("botserver/crates/botsettings/src/timezone.rs");
    require_text(&tz, "fn parse_numeric_offset", "numeric fallback");
    require_text(&tz, "UTC+05:30", "numeric fallback documented");
    require_text(
        &tz,
        "if hours > 14 || minutes > 59",
        "out-of-range offset rejected",
    );
}

#[test]
fn tz_criteria_shipped_tests_cover_dst_boundaries_and_warning() {
    let digest = read("botserver/crates/botsettings/src/settings_digest.rs");
    let tz = read("botserver/crates/botsettings/src/timezone.rs");
    for needle in [
        "2026-03-08",
        "2026-11-01",
        "dst_spring_forward_in_new_york_is_dst_correct",
        "dst_fall_back_in_new_york_is_dst_correct",
        "sao_paulo_month_boundary_is_local",
        "unknown_zone_falls_back_to_utc_and_warns",
    ] {
        assert!(
            tz.contains(needle) || digest.contains(needle),
            "shipped test missing: {needle}"
        );
    }
}

#[test]
fn tz_criteria_settings_and_clock_pickers_are_iana_backed() {
    let settings = suite("settings/settings-actions.js");
    let clock = suite("clock/clock.js");
    assert!(
        settings.contains("Intl.supportedValuesOf('timeZone')")
            || settings.contains("Intl.supportedValuesOf(\"timeZone\")"),
        "settings picker not IANA-backed"
    );
    require_text(
        &clock,
        "Intl.supportedValuesOf(\"timeZone\")",
        "clock picker not IANA-backed",
    );
}

#[test]
fn tz_criteria_date_naive_backlog_is_documented() {
    let tz = read("botserver/crates/botsettings/src/timezone.rs");
    require_match(
        &tz,
        r"#2389 `date_naive\(\)` classification",
        "date_naive classification note",
    );
    require_text(
        &tz,
        "intentionally left untouched here",
        "backlog described as untouched",
    );
}

#[test]
fn tz_criteria_documents_gaps_and_known_bugs_once() {
    let mut gap_ids: Vec<&str> = Vec::new();
    for gap in GAPS {
        assert!(
            !gap.id.is_empty() && !gap.statement.is_empty() && !gap.reason.is_empty(),
            "gap {} is incomplete",
            gap.id
        );
        assert!(
            !gap_ids.contains(&gap.id),
            "duplicate gap id {}",
            gap.id
        );
        gap_ids.push(gap.id);
    }
    assert_eq!(gap_ids.len(), 3, "documented gap count");

    let line_evidence = match compile(r":[0-9]+", "bug evidence line") {
        Some(rx) => rx,
        None => return,
    };
    let mut bug_ids: Vec<&str> = Vec::new();
    for bug in BUGS {
        assert!(
            !bug.id.is_empty() && !bug.statement.is_empty() && !bug.evidence.is_empty(),
            "bug {} is incomplete",
            bug.id
        );
        assert!(
            line_evidence.is_match(bug.evidence),
            "bug {} lacks file:line evidence",
            bug.id
        );
        assert!(
            !bug_ids.contains(&bug.id),
            "duplicate bug id {}",
            bug.id
        );
        bug_ids.push(bug.id);
    }
    assert_eq!(bug_ids.len(), 2, "documented bug count");
}

#[test]
fn tz_criteria_gap_and_bug_evidence_still_matches_sources() {
    let settings = suite("settings/settings-actions.js");
    let appearance = suite("settings/main/07_appearance.js");
    let auto = suite("automations/automations-state.js");
    let clock = suite("clock/clock.js");

    require_text(
        &settings,
        "localStorage.getItem('gb-timezone')",
        "settings reads per-user gb-timezone",
    );
    require_text(
        &appearance,
        "localStorage.setItem(\"gb-timezone\", tz);",
        "appearance writes per-user gb-timezone",
    );
    assert!(
        exists("botserver/crates/botsettings/src/timezone.rs"),
        "timezone module exists for audit note"
    );

    require_text(
        &auto,
        "AUTO_TIMEZONES.includes(localTz) ? localTz : \"UTC\"",
        "automation silently defaults unknown zone to UTC",
    );
    let auto_zones = match read_string_array(&auto, "AUTO_TIMEZONES") {
        Some(zones) => zones,
        None => {
            assert!(false, "AUTO_TIMEZONES missing");
            Vec::new()
        }
    };
    assert_eq!(auto_zones.len(), 15, "hardcoded automation zone list size");

    require_text(
        &settings,
        "if (zones.indexOf(saved) === -1) zones = zones.concat([saved]);",
        "invalid saved zone appended to picker",
    );
    require_text(
        &clock,
        "timeZone: zone",
        "clock formats with selected zone via Intl",
    );
}
