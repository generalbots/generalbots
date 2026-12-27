"use strict";
/*
 * #4711 — real-browser proof for the botooxml WASM bridge.
 *
 * Runs in a headless Chromium page served by wasm_browser_smoke.js. It loads
 * the built botooxml.wasm in the page and in a real classic Web Worker, then
 * checks protocol/display-list parity, host edit/undo/rerender focus and
 * not-saved semantics, and fail-closed worker/stale-response behaviour.
 * This is browser Worker/runtime evidence, not an integrated app-shell UAT.
 */
(function () {
  var checks = [];
  var DISPLAY_LIST_MAGIC = "GBDLP001";
  var DISPLAY_LIST_DIGEST = 0xadae4e4e22979931n;
  var DISPLAY_LIST_COORDINATES = [
    1, 0, 0, 800000, 600000,
    1, 0, 0, 800000, 600000, 1000,
    10, 1000, 0, 0, 1000, 12000, 24000,
    11, 0, 0, 800000, 600000, 0,
    1, 12000, 24000, 120000, 20000, 16000, 40000, 1, 0, 9000, 2, 1, 8000,
    2, 12000, 60000, 88000, 1000,
    3, 12000, 80000, 160000, 90000,
    1, 12000, 24000, 120000, 20000, 8000, 20000, 128000, 28000, 4000,
  ];
  var DISPLAY_LIST_PAYLOAD_BYTES = 20 + DISPLAY_LIST_COORDINATES.length * 8;
  var PARITY_REQUEST = [
    "GBR1",
    "version=1",
    "id=07070707070707070707070707070707",
    "revision=0",
    "sequence=1",
    "budget=1048576",
    "op=edit",
    "range=0:5",
    "text=46696e616c",
    "composition=42",
  ].join("\n");
  var PARITY_RESPONSE =
    "GBR1|id=07070707070707070707070707070707|seq=1|rev=1|outcome=applied:true|save=not-saved|focus=9:0-5:false|text=46696e616c";

  function check(condition, message) {
    if (!condition) throw new Error(message);
    checks.push(message);
  }

  function id(seed) {
    return ("0" + seed.toString(16)).slice(-2).repeat(16);
  }

  function focus(nodeId, start, end, ime) {
    return { nodeId: nodeId, selectionStart: start, selectionEnd: end, imeComposing: ime };
  }

  function sameFocus(left, right) {
    return left.nodeId === right.nodeId &&
      left.selectionStart === right.selectionStart &&
      left.selectionEnd === right.selectionEnd &&
      left.imeComposing === right.imeComposing;
  }

  function sameSnapshot(actual, expected) {
    return actual.text === expected.text &&
      actual.revision === expected.revision &&
      sameFocus(actual.focus, expected.focus);
  }

  function fnv1a64(values) {
    var hash = 0xcbf29ce484222325n;
    var mask = 0xffffffffffffffffn;
    var buffer = new ArrayBuffer(8);
    var view = new DataView(buffer);
    for (var i = 0; i < values.length; i += 1) {
      view.setBigInt64(0, BigInt(values[i]), true);
      var bytes = new Uint8Array(buffer);
      for (var j = 0; j < bytes.length; j += 1) {
        hash ^= BigInt(bytes[j]);
        hash = (hash * 0x100000001b3n) & mask;
      }
    }
    return hash;
  }

  async function expectRejectCode(promise, expectedCode, label) {
    var caught = null;
    try {
      await promise;
    } catch (error) {
      caught = error;
    }
    check(caught && caught.code === expectedCode,
      label + " rejects with " + expectedCode);
    return caught;
  }

  async function run() {
    var B = window.GBBotooxmlBridge;
    var WT = window.GBBotooxmlWorkerTransport;
    check(B && typeof B.createClient === "function", "browser loaded bridge host shell");
    check(WT && typeof WT.createWorkerTransport === "function",
      "browser loaded worker transport wrapper");

    var encoder = new TextEncoder();
    var decoder = new TextDecoder("utf-8", { fatal: true });
    var response = await fetch("/botooxml.wasm");
    check(response.ok, "browser fetched built botooxml.wasm");
    var wasmBytes = new Uint8Array(await response.arrayBuffer());
    check(wasmBytes.length >= 8 && wasmBytes[0] === 0x00 && wasmBytes[1] === 0x61 &&
      wasmBytes[2] === 0x73 && wasmBytes[3] === 0x6d,
    "browser artifact has the WebAssembly header");
    var module = await WebAssembly.compile(wasmBytes);
    check(WebAssembly.Module.imports(module).length === 0,
      "browser module has no external imports");
    var instance = await WebAssembly.instantiate(module, {});
    var exports = instance.exports;
    var required = [
      "gb_bridge_protocol_version", "gb_alloc", "gb_free", "gb_process",
      "gb_display_list_digest", "gb_reset", "gb_plan_body_edit",
      "gb_resolve_text_revision"
    ];
    for (var i = 0; i < required.length; i += 1) {
      check(typeof exports[required[i]] === "function",
        "browser export " + required[i] + " is callable");
    }
    check(exports.memory instanceof WebAssembly.Memory,
      "browser module exports linear memory");
    check(exports.gb_bridge_protocol_version() === 1,
      "browser gb_bridge_protocol_version returns protocol version 1");

    var directRevision = encoder.encode([
      "GBRV1", "selection=4:7", "action=view", "view=final",
      "run=1000,p,,50617920", "run=1000,d,3130,6e6f77",
      "run=1000,i,3131,6c61746572"
    ].join("\n") + "\n");
    var rvIn = exports.gb_alloc(directRevision.length);
    var rvOut = exports.gb_alloc(4096);
    writeBytes(rvIn, directRevision);
    var rvLen = exports.gb_resolve_text_revision(rvIn, directRevision.length, rvOut, 4096);
    check(rvLen > 0, "browser gb_resolve_text_revision writes a result");
    var rvText = decoder.decode(readBytes(rvOut, rvLen));
    check(rvText.indexOf("original=506179206e6f77") >= 0 &&
      rvText.indexOf("final=506179206c61746572") >= 0 &&
      rvText.indexOf("pending=3130") >= 0 && rvText.indexOf("pending=3131") >= 0,
    "browser revision resolver matches native Original/Final and pending IDs");
    exports.gb_free(rvIn, directRevision.length);
    exports.gb_free(rvOut, 4096);

    function writeBytes(ptr, bytes) {
      var source = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
      check(ptr > 0 && ptr + source.length <= exports.memory.buffer.byteLength,
        "WASM memory write is in bounds");
      new Uint8Array(exports.memory.buffer).set(source, ptr);
    }
    function readBytes(ptr, len) {
      check(ptr > 0 && len >= 0 && ptr + len <= exports.memory.buffer.byteLength,
        "WASM memory read is in bounds");
      return Uint8Array.from(new Uint8Array(exports.memory.buffer, ptr, len));
    }

    var digestPtr = exports.gb_alloc(DISPLAY_LIST_PAYLOAD_BYTES);
    check(digestPtr !== 0, "browser gb_alloc provides display-list output memory");
    check(exports.gb_display_list_digest(digestPtr, DISPLAY_LIST_PAYLOAD_BYTES - 1) ===
      -DISPLAY_LIST_PAYLOAD_BYTES,
    "browser gb_display_list_digest reports negative required capacity");
    var digestWritten = exports.gb_display_list_digest(
      digestPtr, DISPLAY_LIST_PAYLOAD_BYTES);
    check(digestWritten === DISPLAY_LIST_PAYLOAD_BYTES,
      "browser gb_display_list_digest writes bounded parity payload");
    var digestPayload = readBytes(digestPtr, digestWritten);
    check(decoder.decode(digestPayload.subarray(0, 8)) === DISPLAY_LIST_MAGIC,
      "browser display-list magic is " + DISPLAY_LIST_MAGIC);
    var payloadView = new DataView(
      digestPayload.buffer, digestPayload.byteOffset, digestPayload.byteLength);
    check(payloadView.getBigUint64(8, true) === DISPLAY_LIST_DIGEST,
      "browser display-list digest matches pinned host parity fixture");
    check(payloadView.getUint32(16, true) === DISPLAY_LIST_COORDINATES.length,
      "browser display-list coordinate count matches pinned fixture");
    var coordinates = [];
    for (var c = 0; c < DISPLAY_LIST_COORDINATES.length; c += 1) {
      coordinates.push(Number(payloadView.getBigInt64(20 + c * 8, true)));
    }
    check(coordinates.length === DISPLAY_LIST_COORDINATES.length &&
      coordinates.every(function (value, index) {
        return value === DISPLAY_LIST_COORDINATES[index];
      }),
    "browser display-list coordinates match pinned host fixture");
    check(fnv1a64(coordinates) === DISPLAY_LIST_DIGEST,
      "browser display-list digest is FNV-1a 64 over decoded coordinates");
    check(exports.gb_display_list_digest(digestPtr, DISPLAY_LIST_PAYLOAD_BYTES) ===
      digestWritten && readBytes(digestPtr, digestWritten).every(function (byte, index) {
        return byte === digestPayload[index];
      }),
    "browser display-list payload is byte-for-byte repeatable");
    exports.gb_free(digestPtr, DISPLAY_LIST_PAYLOAD_BYTES);

    var draftBytes = encoder.encode("Draft");
    var draftPtr = exports.gb_alloc(draftBytes.length);
    var requestBytes = encoder.encode(PARITY_REQUEST);
    var inputPtr = exports.gb_alloc(requestBytes.length);
    var outputCap = 512;
    var outputPtr = exports.gb_alloc(outputCap);
    check(draftPtr !== 0 && inputPtr !== 0 && outputPtr !== 0,
      "browser gb_alloc provides bridge buffers");
    writeBytes(draftPtr, draftBytes);
    check(exports.gb_reset(draftPtr, draftBytes.length, 0, 0) === 0,
      "browser gb_reset installs Draft at revision 0");
    writeBytes(inputPtr, requestBytes);
    var written = exports.gb_process(
      inputPtr, requestBytes.length, outputPtr, outputCap, 9, 0, 5, 0);
    check(written > 0, "browser gb_process accepts bounded parity request");
    var parityText = decoder.decode(readBytes(outputPtr, written));
    check(parityText === PARITY_RESPONSE,
      "browser gb_process response matches pinned native parity fixture");
    check(B.decodeResponse(parityText).saveStatus.kind === "not-saved",
      "browser direct WASM response is not-saved");
    exports.gb_free(draftPtr, draftBytes.length);
    exports.gb_free(inputPtr, requestBytes.length);
    exports.gb_free(outputPtr, outputCap);

    var parityWorker = new Worker("/office-botooxml-worker.js");
    var parityTransport = WT.createWorkerTransport(parityWorker, { timeoutMs: 8000 });
    try {
      var parityInit = await parityTransport.init({ wasmUrl: "/botooxml.wasm" });
      check(parityInit.protocolVersion === 1 && parityInit.text === "" &&
        parityInit.revision === 0,
      "browser real Worker fetched and initialized botooxml.wasm");
      await parityTransport.reconcile("Draft", 0);
      var parityEnvelope = B.encodeEnvelope({
        opaqueId: id(7), documentRevision: 0, sequence: 1,
        maxMemoryBytes: 1048576,
        operation: {
          type: "edit", startByte: 0, endByte: 5,
          replacement: "Final", compositionId: 42
        }
      });
      var workerParity = await parityTransport.process(
        parityEnvelope, focus(9, 0, 5, false));
      check(decoder.decode(workerParity) === PARITY_RESPONSE,
        "browser real Worker response matches pinned native parity fixture");
    } finally {
      parityTransport.dispose();
    }

    var hostWorker = new Worker("/office-botooxml-worker.js");
    var transport = WT.createWorkerTransport(hostWorker, { timeoutMs: 8000 });
    var initialFocus = focus(42, 1, 3, true);
    var nextFocus = focus(7, 0, 5, false);
    try {
      var state = await transport.init({ wasmUrl: "/botooxml.wasm", text: "Draft" });
      check(state.protocolVersion === 1 && state.text === "Draft" &&
        state.revision === 1,
      "browser Worker initialized Draft through bounded bootstrap edit");
      var host = B.createClient({
        transport: transport, text: state.text, revision: state.revision,
        focus: initialFocus
      });
      check(host.isWorkerAvailable() === true,
        "browser host reports the real Worker transport available");
      var edited = await host.edit({
        opaqueId: id(1), startByte: 0, endByte: 5,
        replacement: "Final", compositionId: 77
      });
      check(edited.outcome.kind === "applied" && edited.outcome.changed === true,
        "browser Worker edit applies through the host protocol");
      check(edited.text === "Final" && edited.documentRevision === 2,
        "browser Worker edit advances text and revision");
      check(sameFocus(edited.hostFocus, initialFocus),
        "browser Worker edit preserves host focus and IME state");
      check(edited.saveStatus.kind === "not-saved",
        "browser Worker edit reports save=not-saved");

      var invalidRange = await host.edit({
        opaqueId: id(4), startByte: 0, endByte: 99, replacement: "Bad"
      });
      check(invalidRange.outcome.kind === "rejected" &&
        invalidRange.outcome.code === "invalid-text-range" &&
        invalidRange.saveStatus.kind === "not-saved" &&
        invalidRange.text === "Final" && invalidRange.documentRevision === 2,
      "browser Worker refuses an out-of-bounds byte range without mutating state or saving");

      var duplicateComposition = await host.edit({
        opaqueId: id(2), startByte: 0, endByte: 5,
        replacement: "Other", compositionId: 77
      });
      check(duplicateComposition.outcome.kind === "duplicate-composition" &&
        duplicateComposition.outcome.compositionId === 77,
      "browser host commits a composition id once");
      check(duplicateComposition.text === "Final" &&
        duplicateComposition.documentRevision === 2 &&
        duplicateComposition.saveStatus.kind === "not-saved",
      "duplicate composition does not mutate text/revision or save status");

      var replayed = await host.edit({
        opaqueId: id(1), sequence: 1, startByte: 0, endByte: 5,
        replacement: "Final", compositionId: 77
      });
      check(replayed.outcome.kind === "duplicate" &&
        replayed.outcome.alreadyApplied === true &&
        replayed.saveStatus.kind === "not-saved",
      "duplicate opaque envelope replays idempotently without save success");

      var rendered = await host.rerender({
        opaqueId: id(1), focus: nextFocus
      });
      check(rendered.outcome.kind === "rendered",
        "browser Worker rerender returns rendered outcome");
      check(rendered.text === "Final" && rendered.documentRevision === 2 &&
        rendered.saveStatus.kind === "not-saved",
      "browser rerender keeps text/revision and not-saved status");
      check(sameFocus(rendered.hostFocus, nextFocus),
        "browser rerender preserves updated host focus");

      var undone = await host.undo({ opaqueId: id(3) });
      check(undone.outcome.kind === "applied" && undone.outcome.changed === true,
        "browser Worker undo applies");
      check(undone.text === "Draft" && undone.documentRevision === 3,
        "browser Worker undo restores prior text and advances revision");
      check(sameFocus(undone.hostFocus, nextFocus) &&
        undone.saveStatus.kind === "not-saved",
      "browser undo preserves focus and remains not-saved");
      check(sameSnapshot(host.snapshot(), {
        text: "Draft", revision: 3, focus: nextFocus
      }), "browser host snapshot matches the Worker after undo");
    } finally {
      transport.dispose();
    }

    var baseSnapshot = { text: "Draft", revision: 0, focus: initialFocus };
    var forgedHost = B.createClient({
      text: "Draft", revision: 0, focus: initialFocus,
      transport: {
        process: function (bytes, sentFocus) {
          var env = B.decodeEnvelope(bytes);
          return B.utf8Encode(B.normalizeResponse({
            opaqueId: env.opaqueId, sequence: env.sequence,
            documentRevision: env.documentRevision + 1,
            outcome: { kind: "applied", changed: true },
            saveStatus: { kind: "saved-verified" },
            hostFocus: sentFocus, text: "Final"
          }));
        }
      }
    });
    var forged = await forgedHost.edit({
      opaqueId: id(11), startByte: 0, endByte: 5, replacement: "Final"
    });
    check(forged.outcome.kind === "rejected" &&
      forged.outcome.code === "revalidation-failed" &&
      forged.saveStatus.kind === "not-saved" &&
      sameSnapshot(forgedHost.snapshot(), baseSnapshot),
    "browser host rejects forged saved-verified response without saving");

    var staleHost = B.createClient({
      text: "Draft", revision: 0, focus: initialFocus,
      transport: {
        process: function (bytes, sentFocus) {
          var env = B.decodeEnvelope(bytes);
          return B.utf8Encode(B.normalizeResponse({
            opaqueId: id(99), sequence: env.sequence,
            documentRevision: env.documentRevision + 1,
            outcome: { kind: "applied", changed: true },
            saveStatus: { kind: "not-saved" },
            hostFocus: sentFocus, text: "Final"
          }));
        }
      }
    });
    var stale = await staleHost.edit({
      opaqueId: id(12), startByte: 0, endByte: 5, replacement: "Final"
    });
    check(stale.outcome.kind === "rejected" &&
      stale.outcome.code === "stale-response" &&
      stale.saveStatus.kind === "not-saved" &&
      sameSnapshot(staleHost.snapshot(), baseSnapshot),
    "browser host rejects an old/other opaque-id response without saving");

    var badWorker = new Worker("/office-botooxml-worker.js");
    var badTransport = WT.createWorkerTransport(badWorker, { timeoutMs: 8000 });
    try {
      await expectRejectCode(
        badTransport.init({ wasmUrl: "/missing-botooxml.wasm", text: "Draft" }),
        "worker-unavailable",
        "browser Worker failed WASM fetch init"
      );
      check(badTransport.isInitialized() === false,
        "failed browser WASM load leaves Worker transport uninitialized");
      var badHost = B.createClient({
        transport: badTransport, text: "Draft", revision: 0, focus: initialFocus
      });
      var badResult = await badHost.edit({
        opaqueId: id(13), startByte: 0, endByte: 5, replacement: "Final"
      });
      check(badResult.outcome.kind === "rejected" &&
        badResult.outcome.code === "worker-unavailable" &&
        badResult.saveStatus.kind === "not-saved" &&
        sameSnapshot(badHost.snapshot(), baseSnapshot),
      "failed browser WASM load cannot mark a save successful");
    } finally {
      badTransport.dispose();
    }

    var missingWorkerError = null;
    try {
      WT.createWorkerTransport(null);
    } catch (error) {
      missingWorkerError = error;
    }
    check(missingWorkerError && missingWorkerError.code === "worker-unavailable",
      "browser missing Worker constructor refuses before any load");
    var unsupportedWorkerError = null;
    try {
      WT.createWorkerTransport({ postMessage: function () {} });
    } catch (error) {
      unsupportedWorkerError = error;
    }
    check(unsupportedWorkerError && unsupportedWorkerError.code === "worker-unavailable",
      "browser unsupported Worker host object refuses before any load");
    var unavailableHost = B.createClient({
      text: "Draft", revision: 0, focus: initialFocus
    });
    check(unavailableHost.isWorkerAvailable() === false,
      "browser host without Worker reports unavailable");
    var unavailable = await unavailableHost.edit({
      opaqueId: id(14), startByte: 0, endByte: 5, replacement: "Final"
    });
    check(unavailable.outcome.kind === "rejected" &&
      unavailable.outcome.code === "worker-unavailable" &&
      unavailable.saveStatus.kind === "not-saved" &&
      sameSnapshot(unavailableHost.snapshot(), baseSnapshot),
    "unsupported/missing browser Worker host cannot mark a save successful");

    return checks;
  }

  window.__R07_BROWSER_SMOKE__ = run().then(function (passed) {
    return { status: "pass", checks: passed };
  }, function (error) {
    return {
      status: "fail",
      error: error && error.stack ? error.stack : String(error),
      checks: checks
    };
  });
})();
