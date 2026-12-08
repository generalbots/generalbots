"use strict";
// #3197 — the enterprise controls are no longer a browser-local preview:
// the policy object is read from and written to the server, and the review
// surface lists what the handlers enforce. Split from 10_controls.js to keep
// both files inside the 450-line budget.
var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var c = h.loadControls();

function reset() { c.reset(); }

// #3197 — the enterprise controls are no longer a browser-local preview: the
// policy object is read from and written to the server, and the review surface
// lists what the handlers enforce.

test("wire() carries the server-owned rules only", function () {
  reset();
  var state = c.core.emptyState();
  state.classification.level = "restricted";
  state.classification.exportPolicy = "deny";
  state.watermark = { required: true, text: "CONFIDENTIAL" };
  state.externalShare = "deny";
  state.internalDomains = ["example.com"];
  state.audit.retentionDays = 30;
  state.audit.onExport = true;
  state.audit.entries = [{ id: "local-only" }];
  state.history = [{ by: "local-only" }];
  state.protection.locked = true;
  state.protection.target = "A1:B2";
  state.acl = [{ range: "c3:c9", readable: ["editor"], hidden: ["viewer"] }];
  var wire = c.core.wire(state);
  assert(wire.classification.level === "restricted", "classification lost");
  assert(wire.classification.exportPolicy === "deny", "export policy lost");
  assert(wire.watermark.required === true && wire.watermark.text === "CONFIDENTIAL",
    "watermark rule lost");
  assert(wire.externalShare === "deny", "external sharing lost");
  assert(wire.internalDomains.length === 1, "internal domains lost");
  assert(wire.audit.retentionDays === 30 && wire.audit.onExport === true, "audit rule lost");
  assert(wire.protection.locked === true && wire.protection.target === "A1:B2",
    "protection lost");
  assert(wire.audit.entries === undefined, "the client must never send the audit trail");
  assert(wire.history === undefined, "the client must never send provenance");
  assert(wire.rangeAccess.length === 1 && wire.rangeAccess[0].range === "C3:C9",
    "range access rules travel to the server, which enforces them on writes (#3303)");
  assert(wire.acl === undefined, "the tab's local list is sent as rangeAccess only");
  assert(wire.inputs === undefined && wire.links === undefined,
    "preview-only tabs must not be sent to the server");
});

test("apply() adopts the server policy and its provenance", function () {
  reset();
  var view = {
    sheet_id: "s1",
    enforcement: "server",
    can_edit: false,
    updatedAt: "2026-12-04T10:00:00Z",
    updatedBy: "Alice",
    history: [{ at: "2026-12-04T10:00:00Z", by: "Alice", summary: "export=Deny" }],
    policy: {
      version: 1,
      classification: { level: "confidential", exportPolicy: "deny" },
      watermark: { required: true, text: "DO NOT COPY" },
      externalShare: "deny",
      internalDomains: ["example.com"],
      audit: { retentionDays: 30, onExport: true, entries: [{ id: "a1", kind: "export" }] },
      protection: { scope: "range", target: "A1:C10", locked: true, allowances: { format: false } },
    },
  };
  c.core.apply(view);
  var state = c.core.state();
  assert(state.classification.exportPolicy === "deny", "policy not adopted");
  assert(state.watermark.text === "DO NOT COPY", "watermark not adopted");
  assert(state.externalShare === "deny", "external sharing not adopted");
  assert(state.audit.entries.length === 1, "server audit trail not adopted");
  assert(state.protection.target === "A1:C10" && state.protection.locked === true,
    "protection not adopted");
  var meta = c.core.provenance();
  assert(meta.loaded === true && meta.canEdit === false, "provenance not adopted");
  assert(meta.updatedBy === "Alice" && meta.history.length === 1, "who changed it missing");
  assert(c.core.canEdit() === false, "a reader must not be offered the editor");
  assert(c.classification.writable() === false, "classification form must be read-only");
});

test("an owner load keeps the form editable", function () {
  reset();
  c.core.apply({ policy: c.core.wire(c.core.emptyState()), canEdit: true, enforcement: "server" });
  assert(c.core.canEdit() === true, "the owner must be able to change the policy");
  assert(c.classification.writable() === true, "owner form locked");
});

test("saving without a server stays offline instead of throwing", function () {
  reset();
  var result = c.core.save(c.core.emptyState());
  assert(result === true, "save must keep the local mirror usable offline");
  assert(c.core.state().enforcedByServer === true, "state lost after an offline save");
});

test("the review surface lists every enforced rule", function () {
  reset();
  var state = c.core.emptyState();
  state.classification.level = "confidential";
  state.watermark = { required: true, text: "DO NOT COPY" };
  state.audit.onExport = true;
  var rows = c.review.summary(state);
  var byKey = {};
  rows.forEach(function (row) { byKey[row.key] = row.value; });
  ["sheet-ctrl-review-classification", "sheet-ctrl-review-export",
    "sheet-ctrl-review-watermark", "sheet-ctrl-review-external",
    "sheet-ctrl-review-retention", "sheet-ctrl-review-on-export",
    "sheet-ctrl-review-protection", "sheet-ctrl-review-range-access"].forEach(function (key) {
    assert(typeof byKey[key] === "string" && byKey[key].length > 0, key + " missing");
  });
  assert(byKey["sheet-ctrl-review-watermark"] === "DO NOT COPY", "watermark value wrong");
  assert(c.review.updatedText({}) .indexOf("recorded") !== -1, "empty provenance not explained");
});

test("classification writes the watermark and the external-share rule", function () {
  reset();
  assert(c.classification.setWatermark(true, "") === false, "empty required watermark accepted");
  assert(c.classification.setWatermark(true, "  DO NOT COPY  ") === true, "watermark rejected");
  assert(c.core.state().watermark.text === "DO NOT COPY", "watermark text not trimmed");
  assert(c.classification.setExternalShare("maybe") === false, "invalid mode accepted");
  assert(c.classification.setExternalShare("deny") === true, "deny mode rejected");
  assert(c.core.state().externalShare === "deny", "external sharing not stored");
  var domains = c.classification.setExternalDomains(" Example.COM ; @internal.example.com ");
  assert(domains.join(",") === "example.com,internal.example.com", "domains not normalized");
});

test("a range protection rule rejects an unusable target", function () {
  reset();
  var bad = c.protection.protect("range", "not-a-range", "pw");
  assert(bad.ok === false && bad.key === "sheet-ctrl-prot-target-invalid",
    "invalid target accepted");
  assert(c.core.state().protection.locked === false, "invalid rule unlocked the sheet");
  var ok = c.protection.protect("range", "Sheet1!$A$1:C10", "pw");
  assert(ok.ok === true, "absolute, sheet-qualified range rejected");
});

test("the audit trail is mirrored locally and stamped by the server", function () {
  reset();
  c.core.apply({
    policy: c.core.wire(c.core.emptyState()),
    canEdit: true,
    enforcement: "server",
    updatedBy: "Alice",
    history: [],
    updatedAt: "2026-12-04T10:00:00Z",
  });
  var called = 0;
  c.window.SheetControlsApi = {
    appendAudit: function () { called++; return Promise.resolve({ ok: true }); },
    loadPolicy: function () { return Promise.resolve({ ok: true }); },
    savePolicy: function () { return Promise.resolve({ ok: true }); },
  };
  try {
    c.audit.recordEvent("export", "sheet-ctrl-class-export");
    assert(called === 1, "the server was not asked to record the entry");
    assert(c.audit.visible().length === 1, "the optimistic entry is missing");
  } finally {
    c.window.SheetControlsApi = undefined;
  }
});
