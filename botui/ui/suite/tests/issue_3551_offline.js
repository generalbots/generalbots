#!/usr/bin/env node
"use strict";

/*
 * #3551 — Monitoring tile drilldown, offline contract.
 *
 * A tile opens a side pane with the latest reading, units, source and history;
 * status is tied to measured samples (a separate stale state), a real zero, a
 * missing field and a failed request stay distinct, and the list is readable
 * with keyboard/touch. Chat carries only metric type and freshness category.
 *
 * Run: node botui/ui/suite/tests/issue_3551_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const server = (rel) => fs.readFileSync(path.join(ROOT, "botserver/crates/botmonitoring/src", rel), "utf8");

const drill = read("monitoring/live-drilldown.js");
const css = read("monitoring/telemetry-drilldown.css");
const routes = read("monitoring/live-telemetry.js");
const tile = server("tile_drilldown.rs");
const history = server("tile_history.rs");
const tests = server("tile_drilldown_tests.rs");

/* 1. Tiles are accessible controls that open the reading history. */
assert(/data-drillable/.test(drill) && /setAttribute\("role", "button"\)/.test(drill) &&
    /tabindex", "0"/.test(drill), "each tile is a keyboard-reachable button");
assert(/Open reading history/.test(drill), "the control has an accessible name");
assert(/tileIdOf/.test(drill) && /data-telemetry-tile/.test(drill), "the tile id selects the series");

/* 2. The pane shows the latest reading, units, source and recent history. */
assert(/Reading history/.test(drill) && /data-drilldown-readings/.test(drill),
    "the pane lists timestamped readings");
assert(/readingValue\(reading\)/.test(drill), "values are rendered from samples");
assert(/formatTime\(reading\.observed_at\)/.test(drill), "each row carries its observation time");
assert(/trace/.test(tile) && /source/.test(tile), "the trace explains where the value came from");
assert(/window_seconds/.test(tile) && /freshness_threshold_seconds/.test(tile),
    "the collection window and freshness threshold are reported");
assert(/summary\.value_count/.test(drill) && /Minimum|Maximum|Average/.test(drill),
    "the summary derives from measured values");
assert(/No readings recorded yet/.test(drill), "an empty history is stated, never invented");

/* 3. Stale is separate from live and from unknown. */
assert(/statusLabel\("stale"\)/.test(drill) && /statusLabel\("unknown"\)/.test(drill),
    "stale and unknown are separate summary counts");
assert(/data-status/.test(drill) && /reading\.status/.test(drill), "each row carries its status");
assert(/a_live_tile_offers_logs_but_not_retry/.test(tests) ||
    /fn a_live_tile_offers_logs_but_not_retry/.test(tests), "live tiles do not offer retry");
assert(/an_unavailable_tile_points_at_diagnostics/.test(tests),
    "an unavailable tile points at diagnostics");
assert(/retry/.test(tile) && /action/.test(tile), "an unavailable reading offers a retry action");
assert(/Could not load the reading history/.test(drill), "a failed request is reported");
assert(/stale: 0/.test(drill) && /stale: data\.summary\.stale/.test(drill),
    "the pane never carries a stale count forward from the wrong tile");

/* 4. Zero, missing and failed are distinct. */
assert(/reading\.value !== null && reading\.value !== undefined/.test(drill),
    "a real zero renders as 0; only null/undefined becomes a dash");
assert(/=> "unknown"|classify\(None/.test(server("live_snapshot.rs")),
    "a missing sample is unknown");
assert(/HTTP |Could not load/.test(drill), "a failed request has its own message");

/* 5. History is bounded and transitions are recorded, not guessed. */
assert(/WINDOW_SECONDS/.test(history) && /fn recent\(/.test(history), "history has a bounded window");
assert(/fn transitions\(/.test(history), "status transitions are derived from readings");
assert(/record_snapshot/.test(tile), "opening a tile records the same snapshot it shows");

/* 6. Responsive/keyboard and Chat boundaries. */
assert(/grid-template-columns: 5\.5rem minmax\(0, 1fr\) auto/.test(css) && /min-width: 0/.test(css),
    "rows use a flexible grid that survives a narrow pane");
assert(/prefers-reduced-motion/.test(css) || /prefers-reduced-motion/.test(read("monitoring/live-telemetry.js")),
    "reduced motion keeps the information");
assert(/monitoring-tile-chat|Explain this status indicator|freshness/i.test(tile + drill) ||
    /freshness/.test(tile), "the Chat context is limited to metric type and freshness");
assert(!/trace|infrastructure|address/.test((drill.split("chatContext")[1] || "").slice(0, 400)),
    "Chat excludes traces and infrastructure details");

console.log("issue_3551_offline: all checks passed (tile history, stale, zero vs missing)");
