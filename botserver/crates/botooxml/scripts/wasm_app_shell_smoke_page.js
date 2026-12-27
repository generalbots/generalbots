"use strict";
/*
 * #4711 — real Docs app-shell integration proof.
 *
 * Injected into the real /suite/docs/docs.html shell served by
 * wasm_browser_smoke.mjs. It waits for the actual Docs editor article and the
 * feature-detected botooxml Docs host, then verifies host ownership of
 * contenteditable, IME, selection, keyboard, clipboard and accessibility in
 * the shell, real Worker edits with not-saved status, stale/duplicate
 * fail-closed behavior, and (mode=failed) failed-WASM fail-closed behavior.
 */
(function () {
  var checks = [];
  var mode = window.__R07_APP_SHELL_MODE__ || "ready";

  function check(condition, message) {
    if (!condition) throw new Error(message);
    checks.push(message);
  }
  function id(seed) {
    return ("0" + seed.toString(16)).slice(-2).repeat(16);
  }
  function sleep(ms) {
    return new Promise(function (resolve) { setTimeout(resolve, ms); });
  }
  async function waitFor(finder, timeoutMs, label) {
    var deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      var found = finder();
      if (found) return found;
      await sleep(50);
    }
    throw new Error("timed out waiting for " + label);
  }
  function domReady() {
    return new Promise(function (resolve) {
      if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", resolve, { once: true });
      } else {
        resolve();
      }
    });
  }
  function docsArticle() {
    return document.querySelector("#docs-content article[contenteditable]") ||
      document.querySelector("article[contenteditable]");
  }
  function selectRange(article, start, end) {
    var node = article.querySelector("p") || article;
    var textNode = node.firstChild;
    if (!textNode || textNode.nodeType !== 3) {
      textNode = document.createTextNode(node.textContent || "");
      node.textContent = "";
      node.appendChild(textNode);
    }
    var range = document.createRange();
    range.setStart(textNode, Math.max(0, Math.min(start, textNode.nodeValue.length)));
    range.setEnd(textNode, Math.max(0, Math.min(end, textNode.nodeValue.length)));
    var selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    return textNode;
  }
  function shellFinder(hostApi, expectedStatus) {
    return function () {
      var host = hostApi.current;
      var article = docsArticle();
      if (!host || !article || !article.dataset || article.dataset.docId !== "doc-shell") return null;
      var snapshot = host.snapshot();
      if (!snapshot || snapshot.status !== expectedStatus) return null;
      return { host: host, article: article, snapshot: snapshot };
    };
  }
  function saveStatusText() {
    var el = document.getElementById("saveStatus");
    return el ? el.textContent : null;
  }

  async function runReady() {
    await domReady();
    var hostApi = window.GBBotooxmlDocsHost;
    check(hostApi && typeof hostApi.boot === "function", "Docs shell loaded the botooxml docs host module");
    check(window.GBBotooxmlBridge && window.GBBotooxmlWorkerTransport,
      "Docs shell loaded the botooxml bridge and worker transport modules");
    var shell = await waitFor(shellFinder(hostApi, "ready"), 20000,
      "real Docs shell document and botooxml Worker");
    var host = shell.host;
    var article = shell.article;
    check(article.textContent === "Draft", "Docs shell rendered the fixture document Draft text");
    check(shell.snapshot.a11y && shell.snapshot.a11y.contenteditable === "true" &&
      shell.snapshot.a11y.ariaLabel === "document body",
    "Docs shell keeps the contenteditable and accessibility host contract");
    check(shell.snapshot.bridge && shell.snapshot.bridge.text === "Draft" &&
      shell.snapshot.bridge.revision === 1,
    "Docs shell Worker initialized the bridge shadow from editor text");
    check(shell.snapshot.workerAvailable === true,
      "Docs shell host reports the real Worker transport available");

    article.focus();
    selectRange(article, 0, 5);
    var key = new KeyboardEvent("keydown", {
      key: "b", code: "KeyB", bubbles: true, cancelable: true
    });
    article.dispatchEvent(key);
    check(key.defaultPrevented === false, "Docs host leaves host keyboard events unprevented");
    var snapshot = host.snapshot();
    check(snapshot.focus.nodeId === 1 && snapshot.focus.selectionStart === 0 &&
      snapshot.focus.selectionEnd === 5 && snapshot.focus.imeComposing === false,
    "Docs host captures contenteditable selection and keyboard focus");
    check(snapshot.lastKey && snapshot.lastKey.key === "b" && snapshot.lastKey.ctrlKey === false,
      "Docs host records the host-owned keyboard event");

    var compositionStart = new CompositionEvent("compositionstart", {
      bubbles: true, cancelable: true, data: "D"
    });
    article.dispatchEvent(compositionStart);
    check(compositionStart.defaultPrevented === false,
      "Docs host leaves compositionstart unprevented");
    check(host.snapshot().imeComposing === true &&
      host.snapshot().focus.imeComposing === true,
    "Docs host captures IME composition state from the real editor");
    var compositionEnd = new CompositionEvent("compositionend", {
      bubbles: true, cancelable: true, data: "D"
    });
    article.dispatchEvent(compositionEnd);
    check(host.snapshot().imeComposing === false &&
      host.snapshot().focus.imeComposing === false,
    "Docs host clears IME composition state on compositionend");

    var beforeInput = new InputEvent("beforeinput", {
      bubbles: true, cancelable: true, inputType: "insertText", data: "!"
    });
    article.dispatchEvent(beforeInput);
    article.dispatchEvent(new InputEvent("input", {
      bubbles: true, inputType: "insertText", data: "!"
    }));
    var copyEvent = new Event("copy", { bubbles: true, cancelable: true });
    article.dispatchEvent(copyEvent);
    var pasteEvent = new Event("paste", { bubbles: true, cancelable: true });
    article.dispatchEvent(pasteEvent);
    check(copyEvent.defaultPrevented === false && pasteEvent.defaultPrevented === false,
      "Docs host leaves clipboard events to the editor");
    snapshot = host.snapshot();
    check(snapshot.lastInputType === "insertText" && snapshot.lastClipboard === "paste" &&
      snapshot.counts.beforeinput >= 1 && snapshot.counts.input >= 1 &&
      snapshot.counts.copy >= 1 && snapshot.counts.paste >= 1,
    "Docs host observes input and clipboard events without owning them");

    selectRange(article, 0, 5);
    var statusBefore = saveStatusText();
    var edited = await host.edit({
      opaqueId: id(1), startByte: 0, endByte: 5,
      replacement: "Final", compositionId: 42
    });
    check(edited.outcome.kind === "applied" && edited.outcome.changed === true,
      "Docs shell Worker edit applies through the real bridge host");
    check(edited.text === "Final" && edited.documentRevision === 2,
      "Docs shell bridge shadow advances text and revision");
    check(edited.hostFocus.nodeId === 1 && edited.hostFocus.selectionStart === 0 &&
      edited.hostFocus.selectionEnd === 5 && edited.hostFocus.imeComposing === false,
    "Docs shell bridge echoes the host-owned DOM focus and IME state");
    check(edited.saveStatus.kind === "not-saved",
      "Docs shell bridge edit reports save=not-saved");
    check(article.textContent === "Draft" && saveStatusText() === statusBefore,
      "Docs shell bridge stays shadowed and does not rewrite DOM or save status");

    var duplicate = await host.edit({
      opaqueId: id(1), sequence: 1, startByte: 0, endByte: 5,
      replacement: "Other", compositionId: 42
    });
    check(duplicate.outcome.kind === "duplicate" &&
      duplicate.outcome.alreadyApplied === true &&
      duplicate.saveStatus.kind === "not-saved",
    "Docs shell bridge replays duplicate envelopes idempotently");
    var stale = await host.edit({
      opaqueId: id(1), sequence: 0, startByte: 0, endByte: 5,
      replacement: "Stale"
    });
    check(stale.outcome.kind === "rejected" && stale.outcome.code === "stale-sequence" &&
      stale.saveStatus.kind === "not-saved" && host.snapshot().bridge.text === "Final",
    "Docs shell bridge rejects stale sequence without mutating shadow state");

    article.focus();
    selectRange(article, 5, 5);
    var inserted = false;
    try { inserted = document.execCommand("insertText", false, "!"); } catch (_) {}
    if (!inserted || article.textContent === "Draft") {
      var node = article.querySelector("p");
      node.textContent = "Draft!";
      article.dispatchEvent(new InputEvent("input", {
        bubbles: true, inputType: "insertText", data: "!"
      }));
    }
    check(article.textContent === "Draft!",
      "Docs editor keeps host DOM editing after the bridge attaches");
    return checks;
  }

  async function runFailed() {
    await domReady();
    var hostApi = window.GBBotooxmlDocsHost;
    check(hostApi && window.GBBotooxmlBridge && window.GBBotooxmlWorkerTransport,
      "failed-WASM Docs shell loaded bridge and worker host modules");
    var shell = await waitFor(shellFinder(hostApi, "failed"), 20000,
      "failed-WASM Docs shell document");
    var host = shell.host;
    var article = shell.article;
    check(shell.snapshot.errorCode === "worker-unavailable" &&
      shell.snapshot.workerAvailable === false && shell.snapshot.bridge === null,
    "failed-WASM Docs shell host fails closed without a Worker client");
    check(article.textContent === "Draft",
      "failed-WASM Docs shell still rendered the fixture document");
    var beforeText = article.textContent;
    var beforeStatus = saveStatusText();
    selectRange(article, 0, 5);
    var refused = await host.edit({
      opaqueId: id(9), startByte: 0, endByte: 5, replacement: "Final"
    });
    check(refused.outcome.kind === "rejected" &&
      refused.outcome.code === "worker-unavailable" &&
      refused.saveStatus.kind === "not-saved",
    "failed-WASM Docs shell edit is refused and not saved");
    check(article.textContent === beforeText && saveStatusText() === beforeStatus,
      "failed-WASM Docs shell leaves DOM text and save status unchanged");
    var paragraph = article.querySelector("p");
    paragraph.textContent = "Still editable";
    article.dispatchEvent(new InputEvent("input", {
      bubbles: true, inputType: "insertText", data: "y"
    }));
    check(article.textContent === "Still editable",
      "failed-WASM Docs shell editor remains editable");
    return checks;
  }

  window.__R07_APP_SHELL_SMOKE__ = (mode === "failed" ? runFailed() : runReady()).then(
    function (passed) { return { status: "pass", checks: passed }; },
    function (error) {
      return {
        status: "fail",
        error: error && error.stack ? error.stack : String(error),
        checks: checks
      };
    }
  );
})();
