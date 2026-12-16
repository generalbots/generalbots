#!/usr/bin/env node
"use strict";

/*
 * #3385 — Monitoring live telemetry honesty, offline contract.
 *
 * The committed view must never imply health from missing data: the server
 * classifies live/stale/unknown from real samples, the client keeps the last
 * value and marks it stale, pauses animation (and respects reduced motion),
 * starts one timer per mount and stops on close.
 *
 * Run: node botui/ui/suite/tests/issue_3385_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const server = (rel) => fs.readFileSync(path.join(ROOT, "botserver/crates/botmonitoring/src", rel), "utf8");

const telemetry = read("monitoring/live-telemetry.js");
const snapshot = server("live_snapshot.rs");
const css = read("monitoring/telemetry-status.css");
const html = read("monitoring/partials/01_live_view.html");

/* 1. Source, scope, last successful sample and freshness threshold are shown. */
assert(/source: &'static str/.test(snapshot) && /scope: &'static str/.test(snapshot),
    "each sample carries its source and scope");
assert(/observed_at: Option<String>/.test(snapshot) && /age_seconds/.test(snapshot),
    "each sample carries its observation time");
assert(/FRESHNESS_THRESHOLD_SECONDS: i64 = 90/.test(snapshot), "a stale threshold is defined");
assert(/freshness_threshold_seconds/.test(snapshot) && /connection: "connected"/.test(snapshot),
    "the snapshot exposes the threshold and connection state");
assert(/sample\.source/.test(telemetry) && /observed/.test(telemetry) &&
    /Freshness window/.test(telemetry), "the client renders source, time and the window");

/* 2. Missing samples are unknown, never a healthy zero. */
assert(/fn classify\(/.test(snapshot) && /None => "unknown"|classify\(None, Utc::now\(\)\), "unknown"/.test(snapshot));
assert(/missing_samples_are_unknown_not_zero/.test(snapshot));
assert(/status: "unknown"/.test(snapshot) && /error: Some\(format!\("no sample for/.test(snapshot),
    "a metric with no sample is unknown and names the missing series");
assert(/sample\.value === null \|\| sample\.value === undefined\) return "—"/.test(telemetry),
    "the client shows a dash for a missing value, not zero");

/* 3. A stopped feed marks stale/offline and keeps the last sample. */
assert(/function markOffline\(/.test(telemetry) && /markOffline\(\)/.test(telemetry),
    "a failed poll marks the view offline");
assert(/Telemetry unavailable/.test(telemetry), "offline is explained");
assert(/Stale — showing the last sample/.test(telemetry), "stale keeps the last sample visible");
assert(/data-telemetry-retry/.test(telemetry) && /retry\.addEventListener\("click", poll\)/.test(telemetry),
    "retry polls again");
assert(/state\.lastOk/.test(telemetry), "the last successful sample is retained");
assert(/status !== "unknown"/.test(telemetry), "unknown is distinct from stale");

/* 4. Decorative motion follows real traffic and reduced motion. */
assert(/prefers-reduced-motion: reduce/.test(telemetry) && /pauseAnimations\(\)/.test(telemetry),
    "animation pauses when not live and always under reduced motion");
assert(/renderActivity\(snapshot\)/.test(telemetry) && /activity \|\|/.test(telemetry),
    "activity text comes from the snapshot or says no live traffic");
assert(/prefers-reduced-motion: reduce/.test(css), "the stylesheet also honours reduced motion");

/* 5. One subscription per mount; close stops polling. */
assert(/if \(state\.root === root && state\.attached\) return/.test(telemetry),
    "re-attaching the same view does not stack a timer");
assert(/if \(state\.timer\) \{\s*clearInterval\(state\.timer\)/.test(telemetry) &&
    /function stop\(\)/.test(telemetry), "stop clears the timer");
assert(/gb-window-close/.test(telemetry) && /stop\(\);/.test(telemetry), "closing the window stops polling");
assert(/pagehide/.test(telemetry) && /beforeunload/.test(telemetry), "page teardown stops polling");
assert(/if \(document\.hidden\) return/.test(telemetry), "hidden tabs do not poll");

/* 6. The partial begins unknown, with a visible stale/live status strip. */
assert(/data-telemetry-state="unknown"/.test(html), "the initial state is unknown");
assert(/data-telemetry-retry/.test(html) && /data-telemetry-stamp/.test(html),
    "the strip has a retry and a timestamp");
assert(/data-telemetry-meta=/.test(html), "every tile has a provenance line");

console.log("issue_3385_offline: all checks passed (provenance, stale, no invented health)");
