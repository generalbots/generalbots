#!/usr/bin/env node
"use strict";
/*
 * #3976 — Approvals View/Refresh navigation generation.
 * Run: node botui/ui/suite/tests/issue_3976_approvals_view_race_offline.js
 * Offline only: synthetic queue, tiny DOM and controlled detail responses.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");
const { deferred, element, flush, t } = require("../../../tests/lib/offline_utils.js");

const SUITE = path.resolve(__dirname, "..");
const src = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
let passed = 0;
function check(cond, label) { assert.ok(cond, label); passed += 1; }

function record(id, owner) {
  return {
    id: id, doc_id: "DOC-" + id.toUpperCase(), title: "Case " + id.toUpperCase(), owner: owner,
    status: "in_review", current_step: 0, version_hash: "hash-" + id,
    route: [{ id: "reviewers", title: "Parallel reviewers", kind: "review", mode: "parallel",
      approvers: [owner], groups: [], sla_secs: 3600, escalate_to: null, quorum: 0 }],
    decisions: [],
  };
}
const X = record("x", "x@example.com");
const A = record("a", "a@example.com");
const B = record("b", "b@example.com");

function boot() {
  const document = mini.createDocument();
  const root = document.createElement("div");
  root.setAttribute("data-gb-app", "approvals");
  document.body.appendChild(root);
  const status = document.createElement("div");
  [["id", "apprStatus"], ["role", "status"], ["aria-live", "polite"]].forEach(([k, v]) => status.setAttribute(k, v));
  root.appendChild(status);
  ["apprList", "apprDetail", "apprTrail", "apprActions", "apprRoute", "apprRevision"]
    .forEach((id) => root.appendChild(element(document, "div", id)));
  const note = document.createElement("textarea");
  note.setAttribute("id", "apprNote");
  root.appendChild(note);

  const detailCalls = [];
  const stored = { set: [], removed: [], get: null };
  const commands = { announce: [], revision: [], review: [], status: "" };
  const sandbox = {
    document, Date, Math, JSON, Promise, Intl,
    console: { log() {}, info() {}, warn() {}, error() {} },
    setTimeout: (fn) => { fn(); return 1; }, clearTimeout() {},
    localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    sessionStorage: {
      getItem() { return stored.get; },
      setItem(key, value) { stored.set.push([key, String(value)]); stored.get = String(value); },
      removeItem(key) { stored.removed.push(key); stored.get = null; },
    },
    CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
    dispatchEvent(event) { commands.announce.push(event.detail && event.detail.id); },
    gbT: t,
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  ["01_state.js", "02_api.js", "03_render.js", "04_events.js"].forEach((file) => {
    vm.runInContext(src("approvals/modules/" + file), context, { filename: file });
  });

  const G = sandbox.GBApprovals;
  G.api.getApproval = function (id) {
    const call = deferred();
    detailCalls.push({ id: id, call: call });
    return call.promise;
  };
  G.api.listApprovals = function () { return Promise.resolve({ approvals: [X, A, B] }); };
  const review = {
    next: true,
    load(record, options) { commands.review.push({ id: record ? record.id : null, options: options || null }); },
    beforeLeave() { return Promise.resolve(review.next); },
    allowed() { return true; },
  };
  G.review = review;
  G.revision = { loads: commands.revision, load(rec) { commands.revision.push(rec.id); }, blocked() { return false; } };
  G.state.records = [X, A, B];
  G.state.selectedId = X.id;
  G.state.record = X;
  G.state.listState = "ready";
  G.render.renderAll();
  G.events.bind();
  return { G, document, status, note, detailCalls, stored, commands, review };
}

function view(doc, id) {
  const button = doc.querySelector('[data-action="view"][data-id="' + id + '"]');
  assert.ok(button, "view button for " + id);
  button.click();
  return button;
}
function action(doc, name) {
  return doc.querySelector('#apprActions [data-action="' + name + '"]');
}
function listIds(doc) {
  return doc.querySelectorAll("#apprList tr[data-id]").map((row) => row.getAttribute("data-id"));
}

async function main() {
  // 1. B opens first; A's late success must not steal selection, focus or loads.
  {
    const h = boot();
    view(h.document, "a");
    await flush(4);
    check(h.G.state.navigationPending === true, "pending navigation is marked while A resolves");
    check(action(h.document, "approve").disabled === true, "decision controls are disabled while the target is unresolved");
    check(action(h.document, "sign").disabled === true, "sign is disabled while the target is unresolved");
    check(h.commands.revision.length === 0, "no revision load starts before the current intent commits");
    view(h.document, "b");
    await flush(4);
    check(h.detailCalls.length === 2, "A and B each issued one detail read");

    h.detailCalls[1].call.resolve({ approval: B });
    await flush(8);
    check(h.G.state.selectedId === "b", "the first completion selects B");
    check(h.G.state.record.id === "b", "the committed record is B");
    check(h.document.activeElement && h.document.activeElement.getAttribute("data-id") === "b",
      "keyboard focus stays on B's View button");
    check(h.stored.get === "b", "B is the remembered selection");
    check(JSON.stringify(h.commands.revision) === JSON.stringify(["b"]), "only B starts a revision load");
    check(h.commands.review.some((row) => row.id === "b"), "B starts its review load");
    check(JSON.stringify(h.commands.announce) === JSON.stringify(["b"]), "only B announces its selection");
    check(h.G.state.navigationPending === false, "the pending flag clears after B commits");
    check(action(h.document, "approve").disabled === false, "decision controls return for B");
    check(h.document.getElementById("apprActor").value === "b@example.com", "the decision target is B");

    h.detailCalls[0].call.resolve({ approval: A });
    await flush(8);
    check(h.G.state.selectedId === "b", "A's late success leaves B selected");
    check(h.G.state.record.id === "b", "A's late success leaves B as the record");
    check(h.document.activeElement.getAttribute("data-id") === "b", "focus stays on B after A answers");
    check(h.stored.get === "b", "the remembered ID stays B after A answers");
    check(JSON.stringify(h.commands.revision) === JSON.stringify(["b"]), "A starts no revision load");
    check(h.commands.review.filter((row) => row.id === "a").length === 0, "A starts no review load");
    check(JSON.stringify(h.commands.announce) === JSON.stringify(["b"]), "A announces nothing");
    check(h.document.getElementById("apprActor").value === "b@example.com", "the decision target stays B");
  }

  // 2. A completes first while B is still pending: A must not commit in between.
  {
    const h = boot();
    view(h.document, "a");
    await flush(4);
    view(h.document, "b");
    await flush(4);
    h.detailCalls[0].call.resolve({ approval: A });
    await flush(8);
    check(h.G.state.selectedId === "x", "A_completes_first: the earlier case stays until B resolves");
    check(h.G.state.record.id === "x", "A_completes_first: no intermediate record swap");
    check(h.G.state.navigationPending === true, "A_completes_first: B is still pending");
    check(h.commands.revision.length === 0 && h.commands.announce.length === 0,
      "A_completes_first: no revision or announcement before B");
    h.detailCalls[1].call.resolve({ approval: B });
    await flush(8);
    check(h.G.state.selectedId === "b", "A_completes_first: B wins when it resolves");
    check(JSON.stringify(h.commands.announce) === JSON.stringify(["b"]), "A_completes_first: only B announces");
  }

  // 3. A -> B -> A: only the newest intent commits, once.
  {
    const h = boot();
    view(h.document, "a");
    await flush(4);
    view(h.document, "b");
    await flush(4);
    view(h.document, "a");
    await flush(4);
    check(h.detailCalls.length === 3, "A_B_A: three detail reads were issued");
    h.detailCalls[1].call.resolve({ approval: B });
    await flush(6);
    h.detailCalls[0].call.resolve({ approval: A });
    await flush(6);
    check(h.G.state.selectedId === "x", "A_B_A: stale B and stale A never commit");
    h.detailCalls[2].call.resolve({ approval: A });
    await flush(8);
    check(h.G.state.selectedId === "a", "A_B_A: the latest A commits");
    check(h.document.activeElement && h.document.activeElement.getAttribute("data-id") === "a",
      "A_B_A: focus ends on A's View button");
    check(h.commands.review.length && h.commands.review[h.commands.review.length - 1].id === "a",
      "A_B_A: the review point ends on A");
    check(h.document.getElementById("apprActor").value === "a@example.com",
      "A_B_A: the decision target ends on A");
    check(JSON.stringify(h.commands.announce) === JSON.stringify(["a"]), "A_B_A: exactly one selection event");
    check(JSON.stringify(h.commands.revision) === JSON.stringify(["a"]), "A_B_A: exactly one revision load");
    check(h.stored.set.filter((row) => row[1] === "a").length === 1, "A_B_A: the remembered ID is written once");
  }

  // 4. A rejected stale detail shows no obsolete error.
  {
    const h = boot();
    view(h.document, "a");
    await flush(4);
    view(h.document, "b");
    await flush(4);
    h.detailCalls[1].call.resolve({ approval: B });
    await flush(8);
    h.detailCalls[0].call.reject(Object.assign(new Error("slow A failure"), { status: 500 }));
    await flush(8);
    check(h.G.state.selectedId === "b", "stale rejection: B stays selected");
    check(h.status.textContent === "", "stale rejection: no obsolete error is shown, got " + h.status.textContent);
    check(!/slow A failure/.test(h.document.body.textContent), "stale rejection: the old message never reaches the page");
  }

  // 5. Refresh during the sequence invalidates A and a removed case stays removed.
  {
    const h = boot();
    view(h.document, "a");
    await flush(4);
    check(h.detailCalls.length === 1, "refresh race: A's detail read is open");
    h.G.api.listApprovals = () => Promise.resolve({ approvals: [X, B] });
    h.G.events.refresh();
    await flush(6);
    h.detailCalls[0].call.resolve({ approval: A });
    await flush(6);
    check(h.G.state.selectedId !== "a", "refresh race: A's late success is ignored while refresh runs");
    check(h.G.state.record === null, "refresh race: A never becomes the record");
    h.detailCalls[1].call.resolve({ approval: X });
    await flush(8);
    check(h.G.state.selectedId === "x", "refresh race: the surviving remembered case is selected");
    check(listIds(h.document).indexOf("a") === -1, "refresh race: the removed case stays out of the queue");
    check(JSON.stringify(h.commands.revision) === JSON.stringify(["x"]), "refresh race: only the survivor loads its revision");
    check(JSON.stringify(h.commands.announce) === JSON.stringify(["x"]), "refresh race: only the survivor announces");
    check(h.status.textContent === "", "refresh race: no obsolete error is shown");
  }

  // 6. A cancelled leave keeps the unsaved note and focus on the current case.
  {
    const h = boot();
    h.note.value = "unsaved private reasoning";
    const current = h.document.querySelector('[data-action="view"][data-id="x"]');
    current.focus();
    h.review.load = function (rec, options) { h.commands.review.push({ id: rec ? rec.id : null, options: options || null }); };
    h.review.next = false;
    view(h.document, "b");
    await flush(8);
    check(h.detailCalls.length === 0, "cancel leave: no case is opened when leaving is refused");
    check(h.G.state.selectedId === "x", "cancel leave: the current selection survives");
    check(h.note.value === "unsaved private reasoning", "cancel leave: the unsaved note survives");
    check(h.document.activeElement === current, "cancel leave: keyboard focus survives");
    check(h.G.state.navigationPending === false, "cancel leave: the pending flag clears");
    check(action(h.document, "approve").disabled === false, "cancel leave: decision controls are usable again");
  }

  // 7. An empty queue settles the pending navigation and forgets the selection.
  {
    const h = boot();
    h.G.api.listApprovals = () => Promise.resolve({ approvals: [] });
    h.G.events.refresh();
    await flush(8);
    check(h.G.state.navigationPending === false, "empty queue: the pending flag clears");
    check(h.G.state.selectedId === null, "empty queue: no case stays selected");
    check(h.stored.removed.indexOf("gb:appr:selection") !== -1, "empty queue: the remembered selection is forgotten");
  }

  // Static contract: Refresh and View both enter the same generation.
  const events = src("approvals/modules/04_events.js");
  check(/function refresh\(\)[\s\S]*A\.navigation\.begin\(\)/.test(events),
    "refresh starts one navigation generation");
  check(/function select\(id\)[\s\S]*A\.navigation\.begin\(\)/.test(events),
    "select starts the same navigation generation");
  check(events.indexOf("payload.approval.id !== id") !== -1, "select rejects a response for another case");
  check(events.indexOf("BeforeLeave") === -1 && events.indexOf("beforeLeave") !== -1,
    "the leave guard still runs before the generation may commit");

  console.log(passed + " passed, 0 failed");
}

main().catch((err) => { console.error("FAIL:", err && err.stack ? err.stack : err); process.exit(1); });
