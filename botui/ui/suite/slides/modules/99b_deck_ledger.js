"use strict";

// #4194 — explicit dirty-property ledger and save/export destination status.
// The diff model lives in 99a_deck_ledger_model.js; this module owns the live
// deck state, destination/revision display, failed-write retry action and
// export/status receipt handling.
(function (window) {
  if (!window || !window.document) return;
  var doc = window.document;
  var model = window.GBSlidesLedgerModel;
  if (!model) return;
  var tr = model.tr;
  var validDeckId = model.validDeckId;
  var authHeaders = model.authHeaders;
  var headerValue = model.headerValue;

  var state = window.__gbSlidesLedgerState = window.__gbSlidesLedgerState || {
    deckId: "",
    baseline: null,
    current: null,
    baselineRevision: null,
    lastRevision: null,
    modelSaved: false,
    modelPending: false,
    modelFailed: false,
    modelFailDetail: "",
    exportState: "",
    exportDetail: "",
    exportWarnings: [],
    lastExportRevision: null,
    exportFailed: false,
    flushPending: false,
    lastSaveReceipt: null,
    retryKind: "",
    retryLabelKey: "",
    retryLabelFallback: "",
    retryFn: null,
    fetchedAt: 0,
    applying: false
  };
  if (state.flushPending === undefined) state.flushPending = false;
  if (state.modelFailed === undefined) state.modelFailed = false;
  if (state.modelFailDetail === undefined) state.modelFailDetail = "";
  if (state.retryKind === undefined) state.retryKind = "";
  if (state.retryFn === undefined) state.retryFn = null;

  function clone(value) {
    if (value === undefined) return null;
    return JSON.parse(JSON.stringify(value));
  }

  function dirty() {
    if (!state.baseline || !state.current) return [];
    return model.diffDecks(state.baseline, state.current);
  }

  function refresh() {
    var deckId = validDeckId();
    if (!deckId) {
      state.deckId = "";
      state.baseline = null;
      state.current = null;
      render();
      return Promise.resolve(null);
    }
    if (state.applying) {
      state.pendingRefresh = true;
      return Promise.resolve(null);
    }
    state.applying = true;
    return window.fetch("/api/slides/load?id=" + encodeURIComponent(deckId), {
      credentials: "same-origin",
      headers: authHeaders()
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function (deck) {
      if (validDeckId() !== deckId) return null;
      if (state.deckId !== deckId || !state.baseline) {
        state.deckId = deckId;
        state.baseline = clone(deck);
        state.baselineRevision = deck && deck.updated_at ? deck.updated_at : null;
      }
      state.current = clone(deck);
      state.lastRevision = deck && deck.updated_at ? deck.updated_at : state.lastRevision;
      if (typeof window.gbSlidesDeckMeta === "function") {
        var meta = window.gbSlidesDeckMeta();
        if (meta && (!meta.id || meta.id === deckId)) {
          var revision = window.GBSlidesClose &&
            typeof window.GBSlidesClose.revisionOf === "function"
            ? window.GBSlidesClose.revisionOf(deck)
            : null;
          if (revision !== null && revision !== undefined) meta.revision = revision;
        }
      }
      state.fetchedAt = Date.now();
      render();
      return deck;
    }).catch(function () {
      render();
      return null;
    }).then(function (result) {
      state.applying = false;
      if (state.pendingRefresh) {
        state.pendingRefresh = false;
        scheduleRefresh(20);
      }
      return result;
    });
  }

  var refreshTimer = null;
  function scheduleRefresh(delay) {
    if (refreshTimer) window.clearTimeout(refreshTimer);
    refreshTimer = window.setTimeout(function () {
      refreshTimer = null;
      refresh();
    }, delay === undefined ? 120 : delay);
  }

  function formatRevision(value) {
    if (!value) return tr("slides-ledger-revision-none", "not saved yet");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    return date.toISOString();
  }

  function destinationText() {
    var meta = (typeof window.gbSlidesDeckMeta === "function" && window.gbSlidesDeckMeta()) || {};
    var target = meta.saveTarget || {};
    var path = target.path || target.bucket || "";
    if (!path) return tr("slides-ledger-destination-none", "Not saved to a destination yet");
    var canvas = doc.getElementById ? doc.getElementById("slide-canvas") : null;
    var renderedDeck = canvas && canvas.dataset ? canvas.dataset.deckId : "";
    if (renderedDeck && meta.id && String(renderedDeck) !== String(meta.id)) {
      return tr("slides-ledger-destination-opening", "Opening presentation…");
    }
    return (target.bucket && target.bucket !== path ? target.bucket + "/" : "") + path;
  }

  function exportStatusText() {
    if (state.exportFailed || state.exportState === "failed") {
      return tr("slides-ledger-export-failed", "Export failed — the deck is unchanged");
    }
    if (state.exportState === "write-failed") {
      return tr("slides-ledger-write-failed",
        "PPTX original not updated ({reason}) — the editor model is saved and changes are kept", {
          reason: state.exportDetail || "write failed"
        });
    }
    if (state.exportState === "preserved") {
      return tr("slides-ledger-export-preserved", "PPTX original preserved (nothing needed rewriting)");
    }
    if (state.exportState === "regenerated") {
      return tr("slides-ledger-export-copy", "New PPTX copy generated from the editor model — the named original is not updated");
    }
    if (state.exportState === "local-copy") {
      return tr("slides-ledger-export-local", "New copy chosen — saved separately from the named deck");
    }
    if (state.exportState === "updated") {
      return tr("slides-ledger-export-updated", "Original updated");
    }
    if (state.exportState === "model-only") {
      return tr("slides-ledger-export-model-only", "Model saved only — no source PPTX package was updated");
    }
    return tr("slides-ledger-export-never", "No PPTX export in this session yet");
  }

  function exportRetry() {
    return typeof window.GBSlidesSavePptx === "function" ? window.GBSlidesSavePptx() : false;
  }

  function saveRetry() {
    return window.GBSlidesClose && typeof window.GBSlidesClose.retry === "function"
      ? window.GBSlidesClose.retry() : false;
  }

  function setRetry(kind, labelKey, labelFallback, fn) {
    state.retryKind = kind || "";
    state.retryLabelKey = labelKey || "";
    state.retryLabelFallback = labelFallback || "";
    state.retryFn = typeof fn === "function" ? fn : null;
  }

  function clearRetry() {
    state.retryKind = "";
    state.retryLabelKey = "";
    state.retryLabelFallback = "";
    state.retryFn = null;
  }

  function clearExportRetry() {
    if (state.retryKind === "export") clearRetry();
  }

  function retry() {
    var fn = state.retryFn;
    if (!fn) {
      if (state.retryKind === "export") fn = exportRetry;
      else if (state.retryKind === "save") fn = saveRetry;
    }
    if (!fn) return Promise.resolve(false);
    clearRetry();
    render();
    try { return Promise.resolve(fn()); } catch (_) { return Promise.resolve(false); }
  }

  function markExported(headers) {
    var fidelity = headerValue(headers, "x-gb-pptx-fidelity") || "preserved";
    var reason = headerValue(headers, "x-gb-pptx-fidelity-reason") || "";
    var codes = headerValue(headers, "x-gb-pptx-warning-codes") || "none";
    state.exportFailed = false;
    state.exportWarnings = codes && codes !== "none" ? codes.split(",") : [];
    state.exportDetail = reason || "";
    state.exportState = fidelity === "preserved" ? "preserved" : "regenerated";
    state.lastExportRevision = state.lastRevision;
    state.modelFailed = false;
    state.modelFailDetail = "";
    clearRetry();
    if (state.current) state.baseline = clone(state.current);
    render();
  }

  function markExportFailed(error, headers) {
    state.exportFailed = true;
    state.exportState = "failed";
    state.flushPending = false;
    state.exportDetail = error && error.message ? error.message : "";
    if (headers) {
      var fidelity = headerValue(headers, "x-gb-pptx-fidelity") || "";
      if (fidelity) state.exportState = fidelity;
    }
    setRetry("export", "slides-ledger-retry-export", "Retry export", exportRetry);
    render();
  }

  function markFlushPending(value) {
    state.flushPending = value !== false;
    render();
  }

  function applySaveReceipt(body) {
    if (!body) return;
    state.lastSaveReceipt = body;
    if (body.model_revision !== undefined && body.model_revision !== null) {
      state.lastRevision = body.model_revision;
    }
    if (body.success === false || body.ok === false) {
      state.modelSaved = false;
      state.modelFailed = true;
      state.modelFailDetail = body.message || body.error || body.code || "save failed";
      setRetry("save", "slides-ledger-retry-save", "Retry save", saveRetry);
      return;
    }
    state.modelFailed = false;
    state.modelFailDetail = "";
    var writeBack = body.write_back;
    if (writeBack) {
      if (writeBack.state === "ok") {
        state.exportFailed = false;
        state.exportState = writeBack.in_place ? "updated" : "local-copy";
        state.exportDetail = writeBack.path || writeBack.reason || "";
        clearRetry();
      } else {
        state.exportFailed = false;
        state.exportState = writeBack.state === "not_written" || writeBack.state === "failed"
          ? "write-failed" : "regenerated";
        state.exportDetail = writeBack.reason || writeBack.state || "";
        setRetry("export", "slides-ledger-retry-export", "Retry export", exportRetry);
      }
      return;
    }
    var fidelity = body.fidelity ? String(body.fidelity) : "";
    if (!fidelity) return;
    var target = body.target || {};
    state.exportDetail = body.reason || body.code || target.path || "";
    if (fidelity === "not_written") {
      state.exportFailed = false;
      state.exportState = "write-failed";
      setRetry("export", "slides-ledger-retry-export", "Retry export", exportRetry);
    } else if (fidelity === "model_only") {
      state.exportFailed = false;
      state.exportState = "model-only";
      clearExportRetry();
    } else if (target && target.in_place) {
      state.exportFailed = false;
      state.exportState = "updated";
      clearRetry();
    } else if (target && (target.path || target.bucket)) {
      state.exportFailed = false;
      state.exportState = "local-copy";
      clearRetry();
    } else if (fidelity === "preserved") {
      state.exportFailed = false;
      state.exportState = "preserved";
      clearRetry();
    } else if (fidelity === "regenerated" || fidelity === "regenerated+theme") {
      state.exportFailed = false;
      state.exportState = "regenerated";
      clearRetry();
    }
  }

  function render() {
    var host = doc.querySelector(".sl-view-header");
    if (!host) return;
    var stale = doc.querySelectorAll("[data-slides-ledger]");
    for (var si = 0; si < stale.length; si += 1) {
      if (stale[si].parentNode !== host && stale[si].parentNode && stale[si].parentNode.removeChild) {
        stale[si].parentNode.removeChild(stale[si]);
      }
    }
    var node = host.querySelector("[data-slides-ledger]");
    if (!node) {
      node = doc.createElement("div");
      node.className = "sl-deck-ledger";
      node.setAttribute("data-slides-ledger", "1");
      node.setAttribute("role", "status");
      node.setAttribute("aria-live", "polite");
      var stateNode = host.querySelector(".sl-deck-state") || host.querySelector(".sl-deck-warning");
      if (stateNode && stateNode.parentNode) {
        stateNode.parentNode.insertBefore(node, stateNode.nextSibling);
      } else {
        host.appendChild(node);
      }
    }
    var list = dirty();
    var saveState = doc.getElementById("slidesSaveState");
    var saveLabel = saveState ? String(saveState.getAttribute("data-state") || saveState.innerText || "").trim().toLowerCase() : "";
    if (state.flushPending || state.modelPending) {
      state.modelSaved = false;
    } else if (state.modelFailed) {
      state.modelSaved = false;
    } else if (state.lastRevision && (saveLabel === "saved" || saveLabel === "drive" || state.modelSaved || state.current)) {
      state.modelSaved = true;
    } else if (saveLabel === "failed" || saveLabel === "local") {
      state.modelSaved = false;
    }
    node.innerHTML = "";
    var lines = [];
    lines.push({ cls: "sl-ledger-destination", text: tr("slides-ledger-destination", "Destination: {path}", {
      path: destinationText()
    }) });
    lines.push({ cls: "sl-ledger-revision", text: tr("slides-ledger-revision",
      "Last successful model revision: {revision}", { revision: formatRevision(state.lastRevision) }) });
    var modelText = state.flushPending ? tr("slides-ledger-model-flushing", "saving pending changes…") :
      (state.modelFailed ? tr("slides-ledger-model-failed", "save failed — changes kept") :
        (state.modelSaved ? tr("slides-ledger-model-saved", "saved") :
          tr("slides-ledger-model-pending", "pending / not saved")));
    lines.push({ cls: "sl-ledger-save-state", text: tr("slides-ledger-model-state",
      "Model: {model} · PPTX: {pptx}", {
        model: modelText,
        pptx: exportStatusText()
      }) });
    lines.push({ cls: "sl-ledger-outstanding", text: tr("slides-ledger-outstanding",
      "Outstanding changes: {count}", { count: list.length }) });
    lines.forEach(function (line) {
      var div = doc.createElement("div");
      div.className = "sl-ledger-line " + line.cls;
      div.textContent = line.text;
      node.appendChild(div);
    });
    if (list.length) {
      var ul = doc.createElement("ul");
      ul.className = "sl-ledger-list";
      list.forEach(function (entry) {
        var li = doc.createElement("li");
        li.setAttribute("data-slide", String(entry.slideIndex + 1));
        li.setAttribute("data-slide-key", entry.slideKey || "");
        li.setAttribute("data-element-id", entry.elementId);
        li.textContent = tr("slides-ledger-entry",
          "Slide {slide} ({part}) · {type} {id}: {props}", {
            slide: entry.slideIndex + 1,
            part: entry.slideKey,
            type: entry.elementType,
            id: entry.elementId,
            props: (entry.props || []).map(model.propLabel).join(", ")
          });
        ul.appendChild(li);
      });
      node.appendChild(ul);
    } else {
      var ok = doc.createElement("div");
      ok.className = "sl-ledger-clean";
      ok.textContent = tr("slides-ledger-clean", "No outstanding changes — the deck matches the last saved snapshot.");
      node.appendChild(ok);
    }
    if (state.retryKind) {
      var retryButton = doc.createElement("button");
      retryButton.type = "button";
      retryButton.className = "sl-ledger-retry";
      retryButton.setAttribute("data-slides-ledger-retry", state.retryKind);
      retryButton.textContent = tr(state.retryLabelKey || "slides-ledger-retry-action",
        state.retryLabelFallback || "Retry");
      retryButton.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        retry();
      });
      node.appendChild(retryButton);
    }
    node.setAttribute("data-outstanding", String(list.length));
    node.setAttribute("data-last-revision", state.lastRevision ? String(state.lastRevision) : "");
    node.setAttribute("data-export-state", state.exportState || "none");
    node.setAttribute("data-retry", state.retryKind || "");
  }

  window.GBSlidesLedger = {
    refresh: refresh,
    scheduleRefresh: scheduleRefresh,
    dirty: dirty,
    state: state,
    destinationText: destinationText,
    warningDetails: function (codes) { return model.warningDetails(codes, dirty()); },
    markExported: markExported,
    markExportFailed: markExportFailed,
    markFlushPending: markFlushPending,
    applySaveReceipt: applySaveReceipt,
    retry: retry,
    render: render,
    setRetry: setRetry,
    clearRetry: clearRetry,
    saveRetry: saveRetry
  };
  window.GBSlidesExportWarningDetails = function (codes) {
    try {
      return model.warningDetails(codes, dirty());
    } catch (_) {
      return { codes: [], lines: [], slides: [], text: "" };
    }
  };
  window.GBSlidesMarkExported = function (headers) {
    try { markExported(headers); } catch (_) { /* optional */ }
  };
})(typeof window !== "undefined" ? window : null);