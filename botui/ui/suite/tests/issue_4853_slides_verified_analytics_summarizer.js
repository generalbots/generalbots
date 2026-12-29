/*
 * #4853 — shared Rust/WASM summarizer parity and browser worker/client safety.
 */
"use strict";

const fs = require("fs");
const path = require("path");
const support = require("./issue_4853_slides_verified_analytics_support.js");
const check = support.check;
const read = support.read;
const SUITE = support.SUITE;
const REPO = support.REPO;
const aggregate = support.aggregate;
const fixtureAggregate = support.fixtureAggregate;

async function summarizerChecks(env) {
  const rules = env.rules;
  const clientApi = env.clientApi;
  const A = env.A;
  const wasmBytes = fs.readFileSync(path.join(SUITE, "slides", "slides-analytics.wasm"));
  const countsRust = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "counts.rs"));
  const codecRust = read(path.join(REPO, "botserver", "crates", "botslides", "src", "analytics", "codec.rs"));
  const wasmLib = read(path.join(REPO, "botserver", "crates", "botslides", "analytics-wasm", "src", "lib.rs"));
  const wasmCargo = read(path.join(REPO, "botserver", "crates", "botslides", "analytics-wasm", "Cargo.toml"));
  const workflow = read(path.join(REPO, ".github", "workflows", "botooxml-wasm-artifact.yml"));
  check(countsRust.indexOf("pub fn summarize_slide_counts(") >= 0 &&
    countsRust.indexOf("u64") >= 0 && codecRust.indexOf("gb-slide-counts-v1") >= 0 &&
    wasmLib.indexOf("gb_slide_counts_summarize") >= 0 &&
    wasmLib.indexOf("summarize_slide_counts") >= 0 &&
    wasmCargo.indexOf("botslides-analytics-wasm") >= 0 && wasmCargo.indexOf("cdylib") >= 0 &&
    workflow.indexOf("botslides-analytics-wasm") >= 0 && workflow.indexOf("slides-analytics.wasm") >= 0,
    "shared Rust summarizer, WASM crate and artifact wiring ship");
  check(countsRust.indexOf("session_id") < 0 && countsRust.indexOf("event_id") < 0 &&
    countsRust.indexOf("actor_id") < 0 && countsRust.indexOf("email") < 0 &&
    codecRust.indexOf("session_id") < 0 && codecRust.indexOf("event_id") < 0,
    "shared summarizer input shape excludes identifiers");

  const { instance } = await WebAssembly.instantiate(wasmBytes, {});
  const ex = instance.exports;
  check(typeof ex.summarize_slide_counts === "function" &&
    typeof ex.gb_slide_counts_summarize === "function" &&
    typeof ex.gb_slide_counts_alloc === "function" && ex.memory,
    "WASM exports summarize_slide_counts and memory ABI");
  function wasmSummarize(input) {
    const bytes = new TextEncoder().encode(input);
    const ip = ex.gb_slide_counts_alloc(bytes.length);
    const op = ex.gb_slide_counts_alloc(262144);
    const memory = new Uint8Array(ex.memory.buffer);
    memory.set(bytes, ip);
    const n = ex.summarize_slide_counts(ip, bytes.length, op, 262144);
    return n > 0 ? new TextDecoder().decode(new Uint8Array(ex.memory.buffer, op, n)) : "";
  }
  function parity(label, input) {
    const encoded = rules.encodeRequest(input);
    const js = rules.summarizeText(encoded);
    const wasm = wasmSummarize(encoded);
    check(js === wasm, label + " native/WASM parity: " + js + " vs " + wasm);
    return js;
  }
  const readyText = parity("2 opens/2 sessions/1 slide-2 entry", fixtureAggregate());
  check(readyText.indexOf("T\t2\t2\t1\t2\n") >= 0 &&
    readyText.indexOf("L\t0\t0\t0\tslide-1\n") < readyText.indexOf("L\t1\t1\t1\tslide-2\n"),
    "ordered totals preserve stable slide order");
  const ready = rules.outcomeFromText(readyText);
  check(ready.ok && ready.opens === 2 && ready.sessions === 2 && ready.slideEntries === 1 &&
    ready.rows[0].slide_id === "slide-1" && ready.rows[1].entries === 1,
    "summary exposes totals and ordered per-slide rows");
  parity("disabled state", aggregate("disabled", 0, 0, 0, []));
  parity("unavailable state", aggregate("unavailable", 0, 0, 0, []));
  const emptyText = parity("empty state", aggregate("empty", 0, 0, 0, [
    { slide_id: "slide-1", order: 0, entries: 0, sessions: 0 }
  ]));
  const empty = rules.outcomeFromText(emptyText);
  check(empty.ok && empty.status === "empty" && empty.empty && empty.views === 0 &&
    empty.available === true, "server-confirmed empty reports zero, distinct from disabled");
  const refusedText = parity("inconsistent counts", aggregate("ready", 1, 2, 0, [
    { slide_id: "slide-1", order: 0, entries: 0, sessions: 0 }
  ]));
  check(refusedText === "refused\tinconsistent-counts\n",
    "inconsistent counts are rejected");
  check(rules.summarize(aggregate("disabled", 1, 0, 0, [])).code === "inconsistent-counts",
    "disabled state rejects nonzero counts");
  const local = A.summarize_slide_counts(fixtureAggregate());
  check(local.ok && local.opens === 2 && local.sessions === 2 && local.rows[1].slide_id === "slide-2",
    "module-level summarize_slide_counts mirrors shared rules");

  // Client/worker fallback, cutoff, identifier exclusion and stale safety.
  function fakeWorker() {
    return { messages: [], listeners: {}, postMessage: function (m) { this.messages.push(m); },
      addEventListener: function (type, fn) { this.listeners[type] = fn; } };
  }
  const small = clientApi.createClient({ disabled: true, revision: 1 });
  const smallRecord = small.summarize(fixtureAggregate(), 1);
  check(smallRecord.done && smallRecord.mode === "native" && smallRecord.recorded === false &&
    smallRecord.preview === true && smallRecord.saved === false && smallRecord.summary.ok,
    "small summary stays on native path without recording a view");
  const largeSlides = [];
  for (let i = 0; i < 30; i += 1) {
    largeSlides.push({ slide_id: "stable-slide-" + i + "-0123456789", order: i,
      entries: i + 1, sessions: 1 });
  }
  const large = aggregate("ready", 10, 5, 465, largeSlides);
  const fake = fakeWorker();
  const workerClient = clientApi.createClient({ worker: fake, revision: 4 });
  check(workerClient.shouldUseWorker(large) === true &&
    smallRecord.inputBytes <= clientApi.CUTOFF_BYTES && rules.encodeRequest(large).length >
    clientApi.CUTOFF_BYTES, "512-byte cutoff routes large aggregates to the worker");
  const record = workerClient.summarize(large, 4, function () {});
  check(fake.messages.length === 1 &&
    fake.messages[0].type === "gb-slide-counts-summarize" &&
    fake.messages[0].preview === true && fake.messages[0].recorded === false &&
    fake.messages[0].saved === false,
    "worker receives preview-only summarize request");
  const payloadText = JSON.stringify(fake.messages[0].payload);
  check(payloadText.indexOf("session_id") < 0 && payloadText.indexOf("event_id") < 0 &&
    payloadText.indexOf("email") < 0 && payloadText.indexOf("actor") < 0 &&
    payloadText.indexOf("token") < 0 && payloadText.indexOf("\"ip\"") < 0,
    "worker payload excludes identifiers and personal data");
  const output = rules.summarizeText(rules.encodeRequest(large));
  const reply = workerClient.receive({ type: "gb-slide-counts-response",
    requestId: record.requestId, revision: 4, output: output, mode: "wasm", saved: true,
    recorded: true });
  check(reply === record && reply.source === "worker" && reply.saved === false &&
    reply.recorded === false && reply.preview === true && reply.outputBytes > 0 &&
    reply.transferBytes === reply.inputBytes + reply.outputBytes && reply.durationMs >= 0 &&
    workerClient.latest === record, "worker reply completes preview with transfer costs");
  const staleRecord = workerClient.summarize(large, 5);
  const staleReply = workerClient.receive({ type: "gb-slide-counts-response",
    requestId: record.requestId, revision: 4, output: output });
  check(staleReply === null && workerClient.latest === record &&
    workerClient.reset !== undefined && staleRecord.revision === 5,
    "late response preserves newest permitted result");
  const pending = workerClient.summarize(large, 5);
  workerClient.disable();
  check(pending.done && pending.source === "fallback" && pending.recorded === false &&
    pending.saved === false && pending.summary.ok,
    "disable falls back locally without recording");
  const afterDisable = workerClient.receive({ type: "gb-slide-counts-response",
    requestId: pending.requestId, revision: 5, output: output, recorded: true, saved: true });
  check(afterDisable === null && pending.recorded === false && pending.saved === false,
    "stale/disabled response cannot record or save");
  const badClient = clientApi.createClient({ worker: fakeWorker(), revision: 1 });
  const bad = badClient.summarize(aggregate("ready", 1, 2, 0, []), 1);
  check(bad.summary && bad.summary.ok === false && bad.recorded === false &&
    bad.summary.code === "inconsistent-counts", "inconsistent aggregate is refused without recording");
  const workerSrc = read(path.join(SUITE, "slides", "slides-analytics-worker.js"));
  check(workerSrc.indexOf("gb_slide_counts_summarize") >= 0 &&
    workerSrc.indexOf("recorded: false") >= 0 && workerSrc.indexOf("preview: true") >= 0,
    "worker calls shared WASM export and never records a view");
}

module.exports = { summarizerChecks: summarizerChecks };
