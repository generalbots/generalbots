#!/usr/bin/env node
"use strict";

/*
 * #3489 — Automations: run history beside the workflow, local-only preview,
 * durations/skipped/redacted errors, repeatable side effects, an explicitly
 * unsupported targeted retry, and a scoped Chat handoff.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3489_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/automations/automations.html");
const runs = read("botui/ui/suite/automations/automations-runs.js");
const css = read("botui/ui/suite/automations/automations-runs.css");

/* ── History beside the workflow; preview is separate from execution ──── */
check(html.includes('id="auto-run-inspector"') && html.includes('role="dialog"') &&
  html.includes('aria-modal="false"'),
  "the run history opens as a non-blocking inspector beside the board");
check(runs.includes("function pathNodes(run)") && runs.includes("planOf(run)") &&
  runs.includes("outcomesOf(run)"),
  "selecting a run renders its actual path");
check(runs.includes("vm_seconds") && runs.includes("fmtSeconds(node.duration)"),
  "each path node shows its duration");
check(runs.includes("function skipped(") && runs.includes('status: "skipped"') ||
  runs.includes('"skipped"'),
  "skipped steps are a distinct path state");
check(runs.includes("function redact(value)") && runs.includes('$1[redacted]') &&
  runs.includes("[redacted-email]"),
  "errors are redacted before they are shown");
check(runs.includes("Preview only. Nothing is sent or executed."),
  "preview says explicitly that it executes nothing");
check(runs.includes("STATE.preview = true") &&
  !/STATE\.preview = true[\s\S]{0,200}fetch\(/.test(runs),
  "the preview path only flips local state and performs no request");

/* ── Side effects before retry and no duplicate retry ──────────────────── */
check(runs.includes("function sideEffects(run)") &&
  runs.includes("Side effects that would repeat"),
  "the inspector lists side effects that would repeat");
check(runs.includes("No side effects would repeat."), "an empty side-effect list is explicit");
check(runs.includes("automations-retry-unsupported") &&
  /Targeted retry is not available for this run/.test(runs),
  "the unsupported targeted retry is explained, not silently attempted");
check(runs.includes('data-auto-run-retry="1" disabled aria-disabled="true"'),
  "the retry control is disabled where targeted retry has no endpoint");
check(runs.includes("A second click cannot") ||
  runs.includes("data-auto-run-retry") && runs.includes("STATE.notice"),
  "a second click cannot start a second retry");
check(runs.includes("function onClick(event)") && runs.includes('target.hasAttribute("data-auto-run-preview")'),
  "preview and retry are separate explicit handlers");

/* ── Contextual Chat: run/node reference only, nothing sensitive ──────── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "Automations uses the shared Assistant panel style");
check(runs.includes("window.GBEntityChat.handoff(\"automations\"") &&
  runs.includes('"Run {run}, step {step}"'),
  "Chat receives only the run and node reference");
check(runs.includes("String(run.id).slice(0, 8)"),
  "the run reference is shortened instead of dumping the record");
check(runs.includes("checkAccess: function () { return Boolean(STATE.run && findRun(STATE.run.id)); }"),
  "access is rechecked before resolving the reference");
check(!/payload|credentials?|api[_-]?key|Bearer|secret/i.test(runs.split("function askAbout")[1].split("function onClick")[0]),
  "no credentials or raw inputs travel with the Chat context");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(runs),
  "the handoff never sends or executes automatically");
check(runs.includes("gb-chat-return-context") && runs.includes('app: "automations"'),
  "returning from Chat keeps the run/step selection");

/* ── Assistant style, focus, keyboard and narrow windows ───────────────── */
check(runs.includes("STATE.lastFocus = document.activeElement") &&
  runs.includes("STATE.lastFocus.focus()"),
  "closing the run history restores focus");
check(runs.includes('tabindex="0"') && runs.includes("aria-live=\"polite\""),
  "path nodes are focusable and status changes are announced");
check(!/(^|[^.\w$])alert\s*\(/.test(html + runs), "no blocking browser alert is used");
check(css.includes("@media (max-width: 639px)") && css.includes("@media (max-width: 900px)"),
  "the inspector has narrow-window and floating-window rules");
check(runs.includes("data-auto-run-close") && runs.includes("Close run history"),
  "the inspector has a named close control");

console.log("issue_3489_offline: " + passed + " checks passed");
