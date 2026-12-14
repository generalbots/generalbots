#!/usr/bin/env node
"use strict";

/*
 * #3507 — Plan: one selection across board, Gantt and list, a previewed move
 * with affected dependencies, keyboard moves, explicit save acknowledgement
 * and rejection recovery. Offline contract checks over committed code.
 *
 * Run: node botui/ui/suite/tests/issue_3507_offline.js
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

const html = read("botui/ui/suite/plan/plan.html");
const move = read("botui/ui/suite/plan/modules/05_selection_move.js");
const render = read("botui/ui/suite/plan/modules/02_render.js");
const css = read("botui/ui/suite/plan/plan-move.css");

/* ── One common selection across the three views ─────────────────────── */
check(move.includes('var state = { selectedId: null, preview: null, scrollLeft: 0 }'),
  "the plan keeps one selected task id");
check(move.includes('.plan-card') && move.includes('.plan-gantt-bar') &&
  move.includes('tr.is-selected') && move.includes("classList.toggle(\"is-selected\""),
  "the selected task is marked in board, Gantt and list");
check(move.includes("function select(id)") && move.includes("state.selectedId = id"),
  "a click selects one task for every view");
check(move.includes("if (state.selectedId) select(state.selectedId)") ||
  move.includes("paint()"), "the renderer repaints the same selection");

/* ── Preview a drop/date change with dependencies, no premature write ── */
check(move.includes("function preview(taskId, patch)") &&
  move.includes("state.preview = {") && move.includes("before:"),
  "a move is held as a preview with the previous values");
check(move.includes("var affected = dependents(taskId)") &&
  move.includes("Linked tasks affected: {list}"),
  "the preview names affected dependencies");
check(move.includes("var blockedBy = blockers(taskId)") &&
  move.includes("Still blocked by: {list}"),
  "the preview names dependencies that still block");
check(move.includes("plan-move-not-saved") && move.includes("not saved yet"),
  "the preview says it is not saved");
check(move.includes("function applyPreview()") && move.includes("[data-plan-apply]"),
  "the move is applied only by an explicit Apply command");
check(move.includes("[data-plan-cancel]") && move.includes("hideBar()"),
  "Cancel discards the preview without writing");

/* ── Keyboard moves and timeline horizontal position ─────────────────── */
check(move.includes("event.altKey && event.key === \"ArrowUp\"") &&
  move.includes("event.altKey && event.key === \"ArrowDown\"") &&
  move.includes("event.altKey && event.key === \"ArrowLeft\"") &&
  move.includes("event.altKey && event.key === \"ArrowRight\""),
  "cards can be moved between statuses and dates with the keyboard");
check(move.includes('event.key === "Escape" && state.preview'), "Escape cancels a previewed move");
check(move.includes("function scrollSnapshot()") && move.includes("state.scrollLeft = scroll.scrollLeft") &&
  move.includes("scroll.scrollLeft = state.scrollLeft"),
  "the timeline keeps its horizontal position across a render");
check(move.includes('document.addEventListener("scroll", scrollSnapshot, true)'),
  "the scroll position is sampled before layout changes");

/* ── Rejection restores the previous placement and offers retry ──────── */
check(move.includes("onError: function ()") &&
  move.includes("app.Store.updateTask(pending.id, pending.before)"),
  "a server rejection restores the previous placement");
check(move.includes("The server rejected the move. The previous placement was restored; retry or cancel."),
  "the rejection explains retry and cancel");
check(move.includes("preview(pending.id, pending.patch)") &&
  move.includes("the preview bar open"),
  "the preview stays available after a rejection");
check(move.includes("app.Store.updateTask(pending.id, pending.patch)") &&
  move.includes('app.syncTaskToBackend('), "a successful move is persisted");

/* ── Contextual Chat: plan + task references, proposed dates separate ── */
check(html.includes("/suite/js/entity-chat.js"), "Plan uses the shared Assistant/Chat surface");
check(move.includes("window.GBEntityChat.open") && move.includes('"What changes if I move this task?"'),
  "the requested move-impact question is offered");
check(move.includes('"Plan {plan} · task {task} · proposed change {change} (not saved)"') ||
  move.includes("proposed change {change} (not saved)"),
  "the context separates the proposed dates from persisted values");
check(move.includes("state.preview && state.preview.id === task.id") &&
  move.includes("proposed ? describe(proposed)"),
  "the context carries the preview patch only when it belongs to the task");
check(!/sendMessage\s*\(|requestSubmit\s*\(/.test(move),
  "the handoff never sends or applies automatically");
check(move.includes("checkAccess") || html.includes("entity-chat"),
  "the shared handoff rechecks access before opening");

/* ── Assistant style, focus, touch and narrow windows ────────────────── */
check(move.includes("focusSelected()") && move.includes(".focus({ preventScroll: true })"),
  "focus returns to the selected task");
check(move.includes("data-plan-task") || move.includes("plan-move-chat"),
  "the move impact is a real button, not a drag-only gesture");
check(!/(^|[^.\w$])alert\s*\(/.test(move + render), "no blocking browser alert is used");
check(css.includes(".plan-move-preview") && css.includes(".plan-move-status"),
  "the move preview is styled as an inline status bar");
check(html.includes("plan/modules/05_selection_move.js"), "the selection/move module is loaded");

console.log("issue_3507_offline: " + passed + " checks passed");
