"use strict";
/* Offline checks for #4830 revision codec and worker/fallback controller. */
const assert = require("node:assert/strict");
const codec = require("./docs-revisions-codec.js");
const { createController } = require("./docs-revisions-controller.js");

function hex(text) {
  return codec.hexEncode(codec.utf8Encode(text));
}

function encodeOk(original, final, runs, pending, dropped) {
  const lines = [
    "GBRV1",
    "status=ok",
    "original=" + hex(original),
    "final=" + hex(final)
  ];
  (dropped || []).forEach((id) => lines.push("dropped=" + hex(id)));
  (pending || []).forEach((id) => lines.push("pending=" + hex(id)));
  (runs || []).forEach((run) => {
    const flags = (run.bold ? "1" : "0") + (run.italic ? "1" : "0") +
      (run.underline ? "1" : "0") + (run.protected ? "1" : "0");
    const mark = run.mark ? run.mark.kind === "insert" ? "i" : "d" : "p";
    const revision = run.mark ? hex(run.mark.id) : "";
    lines.push("run=" + flags + "," + mark + "," + revision + "," + hex(run.text));
  });
  return lines.join("\n") + "\n";
}

const fixtureDocument = {
  part: "word/document.xml",
  original_text: "Pay now",
  final_text: "Pay later",
  pending: [
    { revision_id: "8", kind: "delete", author: "Alice", date: "2026-03-04T05:06:07Z", text: "now", paragraph: 0, bold: true, markup_start: 4, markup_end: 7 },
    { revision_id: "9", kind: "insert", author: "Alice", date: "2026-03-04T05:06:07Z", text: "later", paragraph: 0, bold: true, markup_start: 7, markup_end: 12 }
  ],
  paragraphs: [{
    index: 0,
    original_text: "Pay now",
    final_text: "Pay later",
    markup_text: "Pay nowlater",
    runs: [
      { text: "Pay ", bold: true, italic: false, underline: false, protected: false, mark: null },
      { text: "now", bold: true, italic: false, underline: false, protected: false, mark: { kind: "delete", id: "8" } },
      { text: "later", bold: true, italic: false, underline: false, protected: false, mark: { kind: "insert", id: "9" } }
    ],
    revisions: []
  }]
};

function encodedFor(view) {
  if (view === "original") {
    return encodeOk("Pay now", "Pay later", [
      { text: "Pay ", bold: true, mark: null },
      { text: "now", bold: true, mark: { kind: "delete", id: "8" } }
    ], ["8", "9"], []);
  }
  return encodeOk("Pay now", "Pay later", [
    { text: "Pay ", bold: true, mark: null },
    { text: "later", bold: true, mark: { kind: "insert", id: "9" } }
  ], ["8", "9"], []);
}

function fakeWorker() {
  const worker = {
    handler: null,
    held: false,
    messages: [],
    addEventListener(type, handler) { if (type === "message") this.handler = handler; },
    terminate() { this.terminated = true; },
    postMessage(message) {
      this.messages.push(message);
      if (this.held && message.type === "gb-revision-resolve") return;
      const reply = message.type === "gb-revision-init"
        ? { type: "gb-revision-init-ok", requestId: message.requestId, protocolVersion: 1 }
        : { type: "gb-revision-result", requestId: message.requestId,
            output: codec.utf8Encode(encodedFor(message.input.indexOf("view=original") >= 0 ? "original" : "final")).buffer };
      setTimeout(() => { if (this.handler) this.handler({ data: reply }); }, 0);
    },
    emitReply(requestId) {
      const reply = { type: "gb-revision-result", requestId,
        output: codec.utf8Encode(encodedFor("final")).buffer };
      if (this.handler) this.handler({ data: reply });
    }
  };
  return worker;
}

function response(url, body) {
  return Promise.resolve(body);
}

async function testCodecAndOffsets() {
  assert.equal(codec.jsOffsetToUtf8ByteOffset("à & <β>", 7), 9);
  assert.equal(codec.jsOffsetToUtf8ByteOffset("à & <β>", 5), 6);
  assert.equal(codec.jsOffsetToUtf8ByteOffset("à & <β>", 6), 8);
  assert.equal(codec.utf8ByteOffsetToJsOffset("à & <β>", 9), 7);
  const requests = codec.encodeRequest({
    runs: [{ text: "Pay nowlater", bold: true, italic: false, underline: false, protected: false, mark: null }],
    selectionStart: 4, selectionEnd: 7, action: { type: "view", view: "final" }
  });
  assert.match(requests, /^GBRV1\nselection=4:7\naction=view\nview=final\n/);
  const decoded = codec.decodeResult(encodedFor("final"));
  assert.equal(decoded.ok, true);
  assert.equal(decoded.originalText, "Pay now");
  assert.equal(decoded.finalText, "Pay later");
  assert.deepEqual(decoded.pendingRevisions, ["8", "9"]);
  assert.equal(decoded.runs[1].mark.kind, "insert");
  assert.equal(decoded.runs.every((run) => run.bold), true);
  const error = codec.decodeResult("GBRV1\nstatus=error\ncode=selection-protected-field\n");
  assert.deepEqual(error, { ok: false, error: "selection-protected-field" });
}

async function testWorkerAndLateResponse() {
  const worker = fakeWorker();
  const calls = [];
  const fetchJson = (method, url, body) => {
    calls.push({ method, url, body });
    if (method === "GET") return response(url, { id: "doc-1", version: 7, revisions: fixtureDocument });
    return response(url, { id: "doc-1", changed: true, version: 8, previous_version: 7, revisions: fixtureDocument });
  };
  const ctl = createController({ docId: "doc-1", fetchJson, workerFactory: () => worker, timeoutMs: 100 });
  await ctl.load("final");
  let snap = ctl.state();
  assert.equal(snap.preview.finalText, "Pay later");
  assert.equal(snap.saveStatus, "not-saved");
  assert.equal(snap.workerState, "ready");
  assert.equal(calls.filter((call) => call.method === "GET").length, 1);
  assert.equal(calls.filter((call) => call.method === "POST").length, 0);

  worker.held = true;
  const late = ctl.resolveView("final");
  worker.held = false;
  await ctl.resolveView("original");
  const lateMessage = worker.messages.filter((message) => message.type === "gb-revision-resolve").slice(-2)[0];
  worker.emitReply(lateMessage.requestId);
  await late;
  snap = ctl.state();
  assert.equal(snap.preview.originalText, "Pay now");
  assert.equal(snap.preview.finalText, "Pay later");
  assert.equal(snap.preview.runs[1].text, "now");
  assert.equal(snap.lastIgnoredLate, true);
  assert.equal(snap.saveStatus, "not-saved");

  const previewDecision = await ctl.resolveDecision("9", "insert", "accept", null);
  assert.equal(previewDecision.ok, true);
  assert.equal(previewDecision.saveStatus, "not-saved");
  assert.equal(ctl.state().saveStatus, "not-saved");
  assert.equal(calls.filter((call) => call.method === "POST").length, 0);

  const write = await ctl.decide("9", "insert", "accept");
  assert.equal(write.ok, true);
  assert.equal(write.changed, true);
  assert.equal(ctl.state().saveStatus, "saved");
  const post = calls.find((call) => call.method === "POST");
  assert.equal(post.url, "/api/docs/doc-1/revisions/decide");
  assert.equal(post.body.revision_id, "9");
  assert.equal(post.body.expected_version, 7);
  ctl.dispose();
}

async function testDisabledWorkerFallbackAndRefusal() {
  const calls = [];
  const fetchJson = (method, url, body) => {
    calls.push({ method, url, body });
    if (method === "GET") {
      if (url.indexOf("view=final") >= 0) {
        return response(url, {
          id: "doc-1", version: 7, view: "final",
          revisions: { part: "word/document.xml", original_text: "Pay now", final_text: "Pay later", pending: fixtureDocument.pending, paragraphs: [] }
        });
      }
      return response(url, { id: "doc-1", version: 7, revisions: fixtureDocument });
    }
    return Promise.reject(Object.assign(new Error("docx_revision_protected_field"), { status: 422 }));
  };
  const ctl = createController({ docId: "doc-1", fetchJson, workerFactory: () => null, timeoutMs: 100 });
  await ctl.load("final");
  let snap = ctl.state();
  assert.equal(snap.fallback, true);
  assert.equal(snap.workerState, "unavailable");
  assert.equal(snap.preview.finalText, "Pay later");
  assert.equal(snap.saveStatus, "not-saved");
  assert.equal(snap.inputsPreserved, true);
  assert.equal(calls.filter((call) => call.method === "POST").length, 0);
  const lateApplied = ctl._applyPreviewResult({
    originalText: "STALE", finalText: "STALE", runs: [], pendingRevisions: [], droppedRevisions: []
  }, "stale-token", 0);
  assert.equal(lateApplied, false);
  assert.equal(ctl.state().lastIgnoredLate, true);
  assert.equal(ctl.state().preview.finalText, "Pay later");
  assert.equal(ctl.state().saveStatus, "not-saved");
  const refused = await ctl.decide("8", "delete", "accept");
  assert.equal(refused.ok, false);
  assert.equal(ctl.state().saveStatus, "not-saved");
  assert.equal(ctl.state().errorCode, "docx_revision_protected_field");
  assert.equal(ctl.state().inputsPreserved, true);
  assert.equal(ctl.state().document.pending.length, 2, "pending revisions stay until a server write succeeds");
  ctl.dispose();
}

(async () => {
  await testCodecAndOffsets();
  await testWorkerAndLateResponse();
  await testDisabledWorkerFallbackAndRefusal();
  console.log("docs-revisions-offline: OK");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
