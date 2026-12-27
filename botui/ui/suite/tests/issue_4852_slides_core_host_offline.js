"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require("node:path").join(__dirname,
    "../slides/slides-core-host.js"), "utf8");
function harness(noWorker) {
    let worker, calls = 0;
    const window = {addEventListener() {}};
    class Worker {
        constructor() { if (noWorker) throw new Error("disabled"); worker = this; }
        postMessage(request) { this.requests = (this.requests || []).concat(request); }
        terminate() { this.terminated = true; }
    }
    const envelope = request => ({...request, output:{preview:true}, save:"not-saved"});
    vm.runInNewContext(source, {window, Worker, TextEncoder, Map, Number, Error,
        document:{cookie:"csrf_token=fixture"}, setTimeout, clearTimeout,
        fetch:async (url, options) => {
            calls++;
            assert.equal(url, "/api/slides/core/preview");
            assert.equal(options.credentials, "same-origin");
            assert.equal(options.headers["X-CSRF-Token"], "fixture");
            const request = JSON.parse(options.body);
            if (request.op === "captions") {
                assert.equal(typeof request.input.text, "string");
                assert.equal(Object.hasOwn(request.input, "timeline_id"), false);
            }
            return {ok:true, text:async () => JSON.stringify(envelope(JSON.parse(options.body)))};
        }});
    return {api:window.GBSlidesCore, envelope, worker:() => worker, calls:() => calls};
}
async function main() {
    const h = harness(false);
    const ctx = {sessionId:"synthetic-deck",revision:2,sequence:1};
    const first = h.api.preview("captions", {text:"draft"}, ctx);
    const rejected = assert.rejects(first, /stale-response/);
    const second = h.api.preview("captions", {text:"new draft"}, {...ctx,sequence:2});
    h.worker().onmessage({data:h.envelope(h.worker().requests[0])});
    h.worker().onmessage({data:h.envelope(h.worker().requests[1])});
    await rejected;
    assert.equal((await second).preview, true);
    assert.equal(h.calls(), 0);
    const cancelled = h.api.preview("theme", {}, ctx);
    const cancellation = assert.rejects(cancelled, /cancelled/);
    h.api.reset();
    await cancellation;
    assert.equal(h.worker().terminated, true);
    const fallback = harness(true);
    assert.equal((await fallback.api.preview("picture", {}, ctx)).preview, true);
    assert.equal(fallback.calls(), 1);
    await fallback.api.preview("captions", {text:"WEBVTT",language:"en",timeline_id:"opaque-track"}, ctx);
    await fallback.api.preview("captions", {timeline_id:"opaque-track",at_ms:1500}, {...ctx,sequence:2});
    await assert.rejects(fallback.api.preview("captions", {timeline_id:"missing",at_ms:0}, ctx), /timeline-unavailable/);
    await assert.rejects(fallback.api.preview("picture", {}, {...ctx,revision:-1}), /invalid-context/);
    await assert.rejects(fallback.api.preview("picture", {text:"x".repeat(1024*1024)}, ctx), /message-too-large/);
    console.log("PASS: stale reply, cancellation, native fallback, CSRF, context and size limits");
}
main().catch(error => { console.error(error); process.exitCode = 1; });
