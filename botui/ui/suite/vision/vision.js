if (window.GBAppLifecycle) GBAppLifecycle.begin("vision");
(function () {
  "use strict";

  var API_BASE = "/api/vision";
  var BARCODE_API = "/api/botmodels/api/vision/barcode";

  // A standalone Vision page has no desktop fetch interceptor. Echo only
  // the CSRF nonce for these same-origin uploads, reading it on each POST.
  function uploadHeaders(json) {
    var headers = json ? { "Content-Type": "application/json" } : {};
    try {
      var security = window.GBSecurity;
      var token;
      if (security && typeof security.getCsrfToken === "function") {
        token = security.getCsrfToken();
      } else {
        var match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) token = match[1];
      }
      if (token) headers["X-CSRF-Token"] = token;
    } catch (error) {
      // Cookie access can be disabled. The server still enforces its policy.
    }
    return headers;
  }

  var state = {
    tab: "ocr",
    runTab: null,
    file: null,
    previewUrl: null,
    token: 0,
    status: "idle",
    lastData: null,
    failureMessage: "",
    clientDigest: "",
    uploadCache: {},
    resultRegion: "",
    selectionFile: null,
    reviewId: null,
    uploadStatus: "idle",
    uploadRunTab: null,
    reviewItems: [],
    historyQuery: "",
    historyStatus: "loading",
    historyError: "",
    historyRequest: 0,
    queue: [],
    queueToken: 0,
    queueIndex: -1,
    queueRunning: false
  };
  // OCR is connected to BotModels; object/damage/plate runs are recorded with
  // an explicit unsupported outcome and verifiable file evidence (#4788).
  var TABS = { ocr: true, objects: true, damage: true, plates: true, barcodes: true, describe: true };

  // #3673 — several app windows share one document. Resolve the window that
  // owns an element so tab work never reaches into a sibling window.
  function appScope(el) {
    return (el && el.closest &&
      (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
  }

  var bootRoot = appScope(document.currentScript);

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html && typeof window.GBShared.html.escape === "function") {
      return window.GBShared.html.escape(value);
    }
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function evidenceModule() {
    return window.GBVisionEvidence || null;
  }

  function appStateModule() {
    return window.GBVisionAppState || null;
  }

  function analysisFailureMessage(error) {
    var code = error && error.status;
    if (code && appStateModule()) return appStateModule().analysisError(code);
    return t("vision-analysis-failed", "Analysis failed") +
      (error && error.message ? ": " + error.message : "");
  }

  function updateModeNotice() {
    var notice = document.getElementById("visionModeNotice");
    if (!notice) return;
    var text = appStateModule() ? appStateModule().modeNotice(state.tab) : "";
    notice.textContent = text || "";
    notice.hidden = !text;
  }

  function tabLabel(tab) {
    // #4060 — the alternative-text mode owns its label in its own module.
    if (tab === "describe" && window.GBVisionAltText) {
      return window.GBVisionAltText.label();
    }
    return evidenceModule() ? evidenceModule().kindLabel(tab) : String(tab || "");
  }

  function showToast(message, type) {
    var toast = document.getElementById("toast");
    if (!toast) return;
    toast.textContent = message;
    toast.className = "toast " + (type || "success") + " show";
    setTimeout(function () { toast.classList.remove("show"); }, 3000);
  }

  function setStatus(status, extra) {
    state.status = status;
    var assistant = window.__visionAssistant;
    if (assistant) {
      assistant.update({ context: tabLabel(state.runTab || state.tab) + " · " + statusLabel(status, extra) });
    }
  }

  function statusLabel(status, extra) {
    var label = evidenceModule() ? evidenceModule().statusLabel(status) : String(status || "");
    return extra ? label + " · " + extra : label;
  }

  function resultOptions() {
    var data = state.lastData;
    return {
      digestMatch: evidenceModule()
        ? evidenceModule().digestMatch(state.clientDigest, data && data.evidence && data.evidence.sha256)
        : "unknown"
    };
  }

  function renderResults(data, options) {
    var body = document.getElementById("resultsBody");
    if (!body) return;
    var settings = options || {};
    var extract = document.getElementById("btnExtractTable");
    var backToAnalysis = document.getElementById("btnBackToAnalysis");
    if (extract) extract.hidden = !state.file || Boolean(settings.fromReview);
    if (backToAnalysis) backToAnalysis.hidden = true;
    if (!settings.fromReview) {
      var resultsTitle = document.getElementById("resultsTitle");
      if (resultsTitle) {
        resultsTitle.textContent = tabLabel(state.runTab || state.tab) + " · " + t("vision-results", "Results");
      }
      setStatus(evidenceModule() ? evidenceModule().statusKey(data && data.status) : "unknown");
    }
    body.innerHTML = (settings.fromReview ? "" : areaNote()) + (evidenceModule()
      ? evidenceModule().renderAnalysis(data, settings)
      : '<div class="empty-state" role="status">' + escapeHtml(t("vision-status-unknown", "Not recorded")) + "</div>");
    bindTextReview(body);
  }

  function copyText(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      return navigator.clipboard.writeText(text);
    }
    var helper = document.createElement("textarea");
    helper.value = text;
    helper.setAttribute("readonly", "true");
    helper.style.position = "fixed";
    helper.style.opacity = "0";
    document.body.appendChild(helper);
    helper.select();
    var copied = false;
    try { copied = document.execCommand("copy"); } catch (error) { copied = false; }
    document.body.removeChild(helper);
    return copied ? Promise.resolve() : Promise.reject(new Error("copy unavailable"));
  }

  function bindTextReview(root) {
    var area = root && root.querySelector("#visionRecognizedText");
    if (!area || area.dataset.bound === "1") return;
    area.dataset.bound = "1";
    var original = area.getAttribute("data-original-text") || area.value;
    var copyButton = root.querySelector("#visionCopySelection");
    var copyAllButton = root.querySelector("#visionCopyAll");
    var revertButton = root.querySelector("#visionRevertText");
    function announce(message, type) { showToast(message, type || "success"); }
    function copy(value) {
      if (!value) {
        announce(t("vision-copy-empty", "Select some text first"), "error");
        return;
      }
      copyText(value).then(function () {
        announce(t("vision-copied", "Copied to clipboard"));
      }).catch(function () {
        announce(t("vision-copy-failed", "Could not copy text"), "error");
      });
    }
    if (copyButton) copyButton.addEventListener("click", function () {
      copy(area.value.slice(area.selectionStart || 0, area.selectionEnd || 0));
    });
    if (copyAllButton) copyAllButton.addEventListener("click", function () { copy(area.value); });
    if (revertButton) revertButton.addEventListener("click", function () {
      area.value = original;
      area.focus();
      announce(t("vision-text-reverted", "Text reverted"));
    });
  }

  function renderBarcodeResults(data) {
    var body = document.getElementById("resultsBody");
    if (!body) return;
    var resultsTitle = document.getElementById("resultsTitle");
    if (resultsTitle) {
      resultsTitle.textContent = tabLabel(state.runTab || state.tab) + " · " + t("vision-results", "Results");
    }
    var codes = data && Array.isArray(data.barcodes) ? data.barcodes : [];
    var html = '<div class="barcode-results" role="list" aria-label="' +
      escapeHtml(t("vision-barcode-list-label", "Detected codes")) + '">';
    if (!codes.length) {
      html += '<p class="empty-state" role="status">' +
        escapeHtml(data && data.error ? data.error :
          t("vision-barcode-empty", "No barcode found in image")) + "</p>";
    }
    codes.forEach(function (code, index) {
      var value = code && code.data != null ? String(code.data) : "";
      var type = code && code.type ? String(code.type) : "Unknown";
      html += '<div class="barcode-row" role="listitem"><div class="barcode-value">' +
        "<strong>" + escapeHtml(type) + "</strong><code>" + escapeHtml(value) +
        '</code></div><button type="button" class="btn btn-sm vision-barcode-copy" data-barcode-value="' +
        escapeHtml(value) + '" aria-label="Copy code ' + (index + 1) + '">Copy</button></div>';
    });
    body.innerHTML = html + "</div>";
    body.querySelectorAll(".vision-barcode-copy").forEach(function (button) {
      button.addEventListener("click", function () {
        copyText(button.getAttribute("data-barcode-value") || "").then(function () {
          showToast(t("vision-copied", "Copied to clipboard"));
        }).catch(function () {
          showToast(t("vision-copy-failed", "Could not copy text"), "error");
        });
      });
    });
  }

  function sourceFocus(table, row, column) {
    var focus = document.getElementById("visionSourceFocus");
    if (!focus) return;
    var cell = table && table.cells ? table.cells.filter(function (item) {
      return !item.hidden && item.row === row && item.column === column;
    })[0] : null;
    if (!cell || !cell.bbox) { focus.hidden = true; return; }
    var box = cell.bbox;
    focus.style.left = (Number(box.x) * 100) + "%";
    focus.style.top = (Number(box.y) * 100) + "%";
    focus.style.width = (Number(box.width) * 100) + "%";
    focus.style.height = (Number(box.height) * 100) + "%";
    focus.hidden = false;
  }

  function tableView(view) {
    var area = document.getElementById("resultsArea");
    if (!area) return;
    area.classList.toggle("vision-mobile-source", view === "source");
    area.classList.toggle("vision-mobile-grid", view !== "source");
  }

  function showTableReview() {
    var body = document.getElementById("resultsBody");
    var title = document.getElementById("resultsTitle");
    var extract = document.getElementById("btnExtractTable");
    var backToAnalysis = document.getElementById("btnBackToAnalysis");
    if (!body || !window.GBVisionTableReview || !window.GBVisionTableReview.hasReview()) return;
    if (title) title.textContent = t("vision-table-review-title", "Reviewed table");
    if (extract) extract.hidden = true;
    if (backToAnalysis) backToAnalysis.hidden = false;
    window.GBVisionTableReview.mount(body, {
      status: function (message) { showToast(message, "success"); },
      focus: sourceFocus,
      view: tableView
    });
    tableView("grid");
  }

  function layoutRequest(payload) {
    var name = state.file ? state.file.name : "vision-image";
    var type = state.file ? state.file.type : "image/*";
    if (payload.region) {
      name = name.replace(/\.[^.]+$/, "") + "-area.png";
      type = "image/png";
    }
    return {
      file_name: name,
      mime_type: type,
      data_base64: String(payload.dataUrl || "").split(",")[1] || "",
      document_id: payload.sourceDigest || state.clientDigest || null,
      options: { ocr: true, tables: true, formulas: false, max_pages: 20 }
    };
  }

  async function extractTable() {
    var body = document.getElementById("resultsBody");
    var title = document.getElementById("resultsTitle");
    var extract = document.getElementById("btnExtractTable");
    if (!body || !state.file || !window.GBVisionTableReview) return;
    if (window.GBVisionTableReview.open(state.lastData, {
      digest: state.clientDigest || state.file.name,
      sourceName: state.file.name,
      originalText: window.GBVisionTableReview.originalText(state.lastData)
    })) { showTableReview(); return; }
    var token = state.token;
    if (extract) extract.disabled = true;
    if (title) title.textContent = t("vision-table-extracting", "Extracting table…");
    body.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
      escapeHtml(t("vision-table-extracting", "Extracting table…")) + "</div>";
    try {
      var payload = await currentPayload(state.file);
      if (token !== state.token) return;
      var response = await fetch(API_BASE + "/layout/parse", {
        method: "POST", mode: "same-origin", headers: uploadHeaders(true),
        body: JSON.stringify(layoutRequest(payload))
      });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var layout = await response.json();
      if (token !== state.token) return;
      var opened = window.GBVisionTableReview.open(layout, {
        digest: state.clientDigest || state.file.name,
        sourceName: state.file.name,
        originalText: window.GBVisionTableReview.originalText(layout)
      });
      if (!opened) {
        window.GBVisionTableReview.renderFallback(body, layout);
        if (title) title.textContent = t("vision-table-review-title", "Reviewed table");
        return;
      }
      showTableReview();
    } catch (error) {
      if (token !== state.token) return;
      window.GBVisionTableReview.renderFallback(body, state.lastData || {});
      if (title) title.textContent = t("vision-table-review-title", "Reviewed table");
      showToast(t("vision-table-unavailable", "Table extraction is unavailable."), "error");
    } finally {
      if (extract) {
        extract.disabled = false;
        if (token === state.token) extract.hidden = false;
      }
    }
  }

  function renderFailure(message) {
    state.failureMessage = message || t("vision-analysis-failed", "Analysis failed");
    setStatus("failed");
    var body = document.getElementById("resultsBody");
    if (!body) return;
    body.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
      escapeHtml(state.failureMessage) +
      ' <button type="button" class="btn btn-sm" id="visionRetry">' +
      escapeHtml(t("vision-retry", "Retry analysis")) + "</button></div>";
    var retry = document.getElementById("visionRetry");
    if (retry) retry.addEventListener("click", function () {
      retryCurrentAnalysis();
    });
  }

  function previewNodes() {
    return {
      preview: document.getElementById("uploadPreview"),
      img: document.getElementById("previewImage"),
      meta: document.getElementById("previewMeta")
    };
  }

  function updatePreviewMeta() {
    var nodes = previewNodes();
    if (!nodes.meta || !state.file) return;
    var parts = [tabLabel(state.runTab || state.tab), state.file.name];
    parts.push(Math.max(1, Math.round(state.file.size / 1024)) + " KB");
    var selection = selectionModule() ? ensureSelection() : null;
    var region = selection ? selection.region() : null;
    if (region) {
      parts.push(t("vision-selection-summary", "Area: {width}% × {height}% at {left}%, {top}%", {
        left: Math.round(region.left * 1000) / 10,
        top: Math.round(region.top * 1000) / 10,
        width: Math.round(region.width * 1000) / 10,
        height: Math.round(region.height * 1000) / 10
      }));
    }
    if (state.clientDigest) {
      parts.push(t("vision-evidence-sha256", "SHA-256") + " " + state.clientDigest.slice(0, 12));
    }
    if (state.lastData && state.lastData.evidence) {
      var match = evidenceModule()
        ? evidenceModule().digestMatch(state.clientDigest, state.lastData.evidence.sha256)
        : "unknown";
      parts.push(evidenceModule() ? evidenceModule().digestMatchLabel(match) : "");
    }
    nodes.meta.textContent = parts.filter(Boolean).join(" · ");
  }

  function setPreview(file) {
    var nodes = previewNodes();
    if (!nodes.preview || !nodes.img) return;
    if (state.previewUrl) URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = URL.createObjectURL(file);
    nodes.img.src = state.previewUrl;
    nodes.img.alt = t("vision-uploaded-image", "Uploaded image");
    nodes.preview.hidden = false;
    var selection = ensureSelection();
    if (selection) {
      selection.enable();
      if (state.selectionFile !== file) {
        state.selectionFile = file;
        selection.reset({ source: "file", silent: true });
      }
    }
    updatePreviewMeta();
  }

  function setStoredPreview(item) {
    var nodes = previewNodes();
    if (!nodes.preview || !nodes.img) return;
    var url = item && typeof item.image_url === "string" ? item.image_url : "";
    if (url.indexOf("data:image/") !== 0) {
      nodes.preview.hidden = true;
      return;
    }
    nodes.img.src = url;
    nodes.img.alt = t("vision-uploaded-image", "Uploaded image");
    nodes.preview.hidden = false;
    if (nodes.meta) {
      var parts = [tabLabel(item.kind), t("vision-review-recorded", "Recorded run")];
      if (item.evidence && item.evidence.bytes != null && evidenceModule()) {
        parts.push(evidenceModule().formatBytes(item.evidence.bytes));
      }
      nodes.meta.textContent = parts.join(" · ");
    }
  }

  function restorePreview() {
    var nodes = previewNodes();
    if (!nodes.preview || !nodes.img) return;
    if (!state.previewUrl || !state.file) {
      nodes.preview.hidden = true;
      return;
    }
    nodes.img.src = state.previewUrl;
    nodes.img.alt = t("vision-uploaded-image", "Uploaded image");
    nodes.preview.hidden = false;
    if (selection) selection.enable();
    updatePreviewMeta();
  }

  function readAsDataUrl(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onload = function () { resolve(String(reader.result || "")); };
      reader.onerror = function () { reject(new Error(t("vision-read-failed", "Could not read the image"))); };
      reader.readAsDataURL(file);
    });
  }

  function digestOf(file) {
    var module = evidenceModule();
    if (!module || typeof module.sha256Hex !== "function") return Promise.resolve("");
    if (file && typeof file.arrayBuffer === "function") {
      return file.arrayBuffer()
        .then(function (buffer) { return module.sha256Hex(buffer); })
        .catch(function () { return ""; });
    }
    return new Promise(function (resolve) {
      try {
        var reader = new FileReader();
        reader.onload = function () { resolve(reader.result || null); };
        reader.onerror = function () { resolve(null); };
        reader.readAsArrayBuffer(file);
      } catch (error) {
        resolve(null);
      }
    }).then(function (buffer) { return buffer ? module.sha256Hex(buffer) : ""; });
  }

  function isCurrentRequest(request) {
    return request && request.token === state.token &&
      request.file === state.file &&
      state.reviewId === null;
  }

  function selectionModule() {
    return window.GBVisionSelection && typeof window.GBVisionSelection.create === "function"
      ? window.GBVisionSelection : null;
  }

  function selectionSignature() {
    var module = selectionModule();
    if (!module) return "";
    var selection = ensureSelection();
    return selection ? selection.signature() : module.signature(null);
  }

  /* The result belongs to the exact area it was read from. When the area moved
   * afterwards, the old text stays visible but is marked as not current. */
  function areaNote() {
    if (!state.lastData || !selectionModule()) return "";
    if ((state.resultRegion || "") === selectionSignature()) return "";
    return '<p class="vision-selection-stale" role="status" aria-live="polite">' +
      escapeHtml(t("vision-selection-stale",
        "The area changed after this result; read the area again to refresh it.")) + "</p>";
  }

  /* Crops only on an explicit read. Without a region the original bytes are
   * used once, so a second read does not re-encode a full upload. */
  async function currentPayload(file) {
    // Keep late FileReader and digest completions with the upload that started them.
    var cache = state.uploadCache;
    var module = selectionModule();
    var selection = module ? ensureSelection() : null;
    var region = selection ? selection.region() : null;
    if (region) {
      if (!module.validRegion(region)) {
        throw new Error(t("vision-selection-invalid",
          "The area must stay inside the image and be at least 1% wide and tall."));
      }
      var crop = await module.cropFile(file, region);
      if (!crop || !crop.dataUrl) {
        throw new Error(t("vision-selection-invalid",
          "The area must stay inside the image and be at least 1% wide and tall."));
      }
      return {
        dataUrl: crop.dataUrl,
        blob: crop.blob || file,
        digest: await digestOf(crop.blob || file),
        sourceDigest: await sourceDigestOf(file, cache),
        region: crop.signature || module.signature(region)
      };
    }
    var dataUrl = cache.imageDataUrl || await readAsDataUrl(file);
    cache.imageDataUrl = dataUrl;
    var digest = await sourceDigestOf(file, cache);
    return { dataUrl: dataUrl, blob: file, digest: digest, sourceDigest: digest, region: "" };
  }

  function sourceDigestOf(file, cache) {
    return cache.sourceDigest ? Promise.resolve(cache.sourceDigest) : digestOf(file).then(function (digest) {
      cache.sourceDigest = digest;
      return digest;
    });
  }

  // #4060 — describe mode. The draft is a suggestion; the panel keeps manual
  // writing available and copying reads only the reviewed textarea.
  function runAltText(request, file, autoSuggest) {
    var body = document.getElementById("resultsBody");
    var title = document.getElementById("resultsTitle");
    var extract = document.getElementById("btnExtractTable");
    var progressBar = document.getElementById("progressBar");
    if (extract) extract.hidden = true;
    if (title) title.textContent = tabLabel("describe") + " · " + t("vision-results", "Results");
    if (!body) return { ok: false, error: t("vision-service-unavailable", "Vision service unavailable") };
    var module = window.GBVisionAltText;
    if (!module) {
      renderFailure(t("vision-service-unavailable", "Vision service unavailable"));
      return { ok: false, error: "alt-text module missing" };
    }
    module.open({
      host: body,
      file: file,
      purpose: "product-listing",
      autoSuggest: autoSuggest !== false,
      clipboard: copyText,
      notify: showToast,
      onStatus: function (snapshot) {
        // A response for a file the user already replaced never touches the
        // panel or the app status; the module discards it as stale.
        if (!isCurrentRequest(request)) return;
        if (snapshot.status === "loading") setStatus("checking");
        else if (snapshot.status === "ready") setStatus("completed");
        else if (snapshot.status === "failed") setStatus("failed");
      }
    });
    if (progressBar) progressBar.classList.remove("active");
    return { ok: true, data: { kind: "describe" } };
  }

  async function analyzeImage(file, mode) {
    var progressBar = document.getElementById("progressBar");
    var resultsArea = document.getElementById("resultsArea");
    var resultsTitle = document.getElementById("resultsTitle");
    var resultsBody = document.getElementById("resultsBody");
    var back = document.getElementById("btnBackToUpload");
    var token = ++state.token;
    var request = { token: token, file: file, tab: mode || state.tab };
    state.file = file;
    state.runTab = request.tab;
    state.lastData = null;
    state.failureMessage = "";
    state.clientDigest = "";
    state.uploadCache = {};
    state.resultRegion = "";
    if (state.reviewId !== null) {
      state.reviewId = null;
      renderHistory();
    }
    state.uploadRunTab = null;
    if (back) back.hidden = true;
    setPreview(file);
    if (resultsArea) resultsArea.style.display = "grid";
    if (progressBar) progressBar.classList.add("active");
    if (resultsTitle) resultsTitle.textContent = tabLabel(request.tab) + " · " + t("vision-results", "Results");
    if (resultsBody) resultsBody.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
      escapeHtml(t("vision-analyzing", "Analyzing image…")) + "</div>";
    setStatus("checking");

    if (request.tab === "describe") return runAltText(request, file);

    if (request.tab === "barcodes") {
      try {
        var barcodePayload = await currentPayload(file);
        if (!isCurrentRequest(request)) return { cancelled: true };
        var barcodeBody = new FormData();
        barcodeBody.append("file", barcodePayload.blob,
          barcodePayload.region ? "selection.png" : file.name);
        var barcodeResponse = await fetch(BARCODE_API, {
          method: "POST", mode: "same-origin", headers: uploadHeaders(false), body: barcodeBody
        });
        if (!barcodeResponse.ok) {
          var barcodeError = new Error("HTTP " + barcodeResponse.status);
          barcodeError.status = barcodeResponse.status;
          throw barcodeError;
        }
        var barcodeData = await barcodeResponse.json();
        if (!isCurrentRequest(request)) return { cancelled: true };
        state.lastData = barcodeData;
        renderBarcodeResults(barcodeData);
        setStatus(barcodeData && barcodeData.barcodes && barcodeData.barcodes.length ? "completed" : "empty");
        loadHistory();
        return { ok: true, data: barcodeData };
      } catch (error) {
        if (!isCurrentRequest(request)) return { cancelled: true };
        renderFailure(analysisFailureMessage(error));
        return { ok: false, error: analysisFailureMessage(error) };
      } finally {
        if (token === state.token && isCurrentRequest(request) && progressBar) progressBar.classList.remove("active");
      }
    }

    var payload;
    try {
      payload = await currentPayload(file);
      if (token !== state.token || !isCurrentRequest(request)) return { cancelled: true };
      state.clientDigest = payload.digest;
      request.region = payload.region;
      updatePreviewMeta();
    } catch (error) {
      if (!isCurrentRequest(request)) return { cancelled: true };
      renderFailure(error.message || t("vision-analysis-failed", "Analysis failed"));
      if (progressBar) progressBar.classList.remove("active");
      return { ok: false, error: error.message || t("vision-analysis-failed", "Analysis failed") };
    }
    if (token !== state.token || !isCurrentRequest(request)) return { cancelled: true };

    var parameters = { analysis_type: request.tab, filename: file.name };
    if (request.region) {
      parameters.region = request.region;
      if (payload.sourceDigest) parameters.source_sha256 = payload.sourceDigest;
    }
    try {
      var response = await fetch(API_BASE + "/analyze", {
        method: "POST",
        mode: "same-origin",
        headers: uploadHeaders(true),
        body: JSON.stringify({
          image_url: payload.dataUrl,
          kind: request.tab,
          parameters: parameters
        })
      });
      if (!response.ok) {
        var httpError = new Error("HTTP " + response.status);
        httpError.status = response.status;
        throw httpError;
      }
      var data = await response.json();
      if (token !== state.token || !isCurrentRequest(request)) return { cancelled: true };
      state.lastData = data;
      state.resultRegion = request.region || "";
      renderResults(data, resultOptions());
      loadHistory();
      return { ok: true, data: data };
    } catch (error) {
      if (token !== state.token || !isCurrentRequest(request)) return { cancelled: true };
      var failure = analysisFailureMessage(error);
      renderFailure(failure);
      showToast(t("vision-analysis-failed", "Analysis failed"), "error");
      return { ok: false, error: failure };
    } finally {
      if (token === state.token && isCurrentRequest(request) && progressBar) progressBar.classList.remove("active");
    }
  }

  function processQueue(queueToken, mode, startIndex) {
    var firstIndex = startIndex == null ? 0 : startIndex;
    (async function () {
      for (var index = firstIndex; index < state.queue.length; index += 1) {
        if (queueToken !== state.queueToken) return;
        var item = state.queue[index];
        state.queueIndex = index;
        item.status = "processing";
        var result = await analyzeImage(item.file, mode);
        if (queueToken !== state.queueToken || (result && result.cancelled)) return;
        if (result && result.ok) {
          item.status = "complete";
          item.data = result.data;
        } else {
          item.status = "failed";
          item.error = result && result.error ? result.error :
            t("vision-analysis-failed", "Analysis failed");
        }
      }
      if (queueToken === state.queueToken) {
        state.queueIndex = -1;
        state.queueRunning = false;
      }
    })();
  }

  function enqueueFiles(files, mode) {
    var validFiles = Array.prototype.slice.call(files || []).filter(validFile);
    if (!validFiles.length) return;
    state.queueToken += 1;
    state.queue = validFiles.map(function (file) {
      return { file: file, status: "queued", data: null, error: "" };
    });
    state.queueIndex = -1;
    state.queueRunning = true;
    processQueue(state.queueToken, mode || state.tab);
  }

  function retryCurrentAnalysis() {
    if (!state.file) return;
    var index = state.queue.map(function (item) { return item.file; }).indexOf(state.file);
    if (index < 0) {
      enqueueFiles([state.file], state.runTab || state.tab);
      return;
    }
    state.queue[index].status = "queued";
    state.queue[index].error = "";
    state.queueToken += 1;
    state.queueRunning = true;
    processQueue(state.queueToken, state.runTab || state.tab, index);
  }

  function validFile(file) {
    if (!file || file.size <= 0 || !isImageFile(file)) {
      showToast(t("vision-invalid-file-type", "Invalid file type"), "error");
      return false;
    }
    if (file.size > 10 * 1024 * 1024) {
      showToast(t("vision-file-too-large", "File too large (max. 10 MB)"), "error");
      return false;
    }
    return true;
  }

  function isImageFile(file) {
    if (!file) return false;
    if (file.type) return file.type.indexOf("image/") === 0;
    return /\.(png|jpe?g|gif|webp)$/i.test(file.name || "");
  }

  function handleFile(file) {
    enqueueFiles(file ? [file] : []);
  }

  async function loadHistory() {
    if (!historyList) return;
    var request = ++state.historyRequest;
    state.historyStatus = "loading";
    state.historyError = "";
    renderHistory();
    try {
      var response = await fetch(API_BASE + "/history");
      if (request !== state.historyRequest) return;
      if (!response.ok) {
        if (response.status === 401) state.historyError = "auth";
        else if (response.status === 403) state.historyError = "forbidden";
        else state.historyError = "failed";
        throw new Error("HTTP " + response.status);
      }
      var data = await response.json();
      if (request !== state.historyRequest) return;
      var items = Array.isArray(data) ? data : data && (data.items || data.data);
      if (!Array.isArray(items)) throw new Error("Invalid history response");
      state.reviewItems = evidenceModule() ? evidenceModule().historyRows(items) : [];
      state.historyStatus = "ready";
      state.historyError = "";
    } catch (error) {
      if (request !== state.historyRequest) return;
      state.reviewItems = [];
      state.historyStatus = "failed";
      if (!state.historyError) state.historyError = "failed";
    }
    renderHistory();
  }

  function renderHistory(resetScroll) {
    if (!historyList) return;
    var active = document.activeElement;
    var hadFocus = historyList.contains(active);
    var focusedId = hadFocus ? active.getAttribute("data-review-id") : null;
    var previousScroll = resetScroll ? 0 : historyList.scrollTop;
    var query = state.historyQuery.toLocaleLowerCase();
    var visible = state.reviewItems.filter(function (item) {
      if (!query) return true;
      var filename = item.parameters && item.parameters.filename;
      return String(filename || item.filename || item.name || "").toLocaleLowerCase().indexOf(query) !== -1;
    });
    var message = "";
    if (state.historyStatus === "failed") {
      message = appStateModule() ? appStateModule().historyError(state.historyError)
        : t("vision-history-load-failed", "Could not load history");
    } else if (!visible.length && state.historyStatus === "loading") {
      message = t("status-loading", "Loading");
    } else if (!visible.length) {
      message = query && state.reviewItems.length ? t("label-no-results", "No results found") :
        t("vision-review-empty", "No analysis runs recorded yet.");
    }
    historyList.innerHTML = (message ? '<div class="empty-state" role="status" aria-live="polite">' +
      escapeHtml(message) + "</div>" : "") + (visible.length && evidenceModule() ?
      evidenceModule().renderHistory(visible, { selectedId: state.reviewId }) : "");
    if (state.historyStatus === "failed") {
      var retry = document.createElement("button");
      retry.type = "button";
      retry.className = "btn btn-sm";
      retry.textContent = t("action-retry", "Retry");
      retry.addEventListener("click", function () {
        if (historySearch) historySearch.focus();
        loadHistory();
      });
      historyList.firstElementChild.after(retry);
    }
    historyList.scrollTop = previousScroll;
    if (hadFocus) {
      var focusRow = Array.from(historyList.querySelectorAll("[data-review-id]")).find(function (row) {
        return row.getAttribute("data-review-id") === focusedId;
      });
      var target = focusRow || historySearch;
      if (target) target.focus({ preventScroll: Boolean(focusRow) });
    }
  }

  async function selectReview(id) {
    var item = state.reviewItems.filter(function (entry) {
      return String(entry.id) === String(id);
    })[0];
    if (!item) return;
    // A history selection owns the evidence pane now. Invalidate any upload
    // response that is still reading or waiting on the server.
    var token = ++state.token;
    state.queueToken += 1;
    state.queueRunning = false;
    var progressBar = document.getElementById("progressBar");
    if (progressBar) progressBar.classList.remove("active");
    if (state.reviewId === null) {
      state.uploadRunTab = state.runTab;
      state.uploadStatus = state.status;
    }
    state.reviewId = item.id;
    state.runTab = item.kind || state.runTab || state.tab;
    renderHistory();
    var resultsArea = document.getElementById("resultsArea");
    var resultsTitle = document.getElementById("resultsTitle");
    var back = document.getElementById("btnBackToUpload");
    if (resultsArea) {
      resultsArea.style.display = "grid";
      resultsArea.classList.remove("vision-mobile-source", "vision-mobile-grid");
    }
    var resultsBody = document.getElementById("resultsBody");
    if (resultsBody) resultsBody.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
      escapeHtml(t("status-loading", "Loading")) + "</div>";
    ["btnExtractTable", "btnBackToAnalysis"].forEach(function (id) {
      var button = document.getElementById(id);
      if (button) button.hidden = true;
    });
    var preview = previewNodes().preview;
    if (preview) preview.hidden = true;
    if (selection) selection.disable();
    sourceFocus(null);
    if (back) back.hidden = false;
    if (resultsTitle) {
      resultsTitle.textContent = tabLabel(item.kind) + " · " + t("vision-review-heading", "Review");
      resultsTitle.tabIndex = -1;
      resultsTitle.focus();
    }
    try {
      var detailResponse = await fetch(API_BASE + "/history/" + encodeURIComponent(String(item.id)));
      if (token !== state.token || state.reviewId === null) return;
      if (!detailResponse.ok) {
        renderReviewFailure(appStateModule()
          ? appStateModule().reviewErrorCode(detailResponse.status) : "failed", item);
        return;
      }
      var detail = await detailResponse.json();
      if (token !== state.token || state.reviewId === null) return;
      if (!evidenceModule().historyRows([detail]).length ||
          String(detail.id) !== String(item.id) || detail.kind !== item.kind) {
        renderReviewFailure("failed", item);
        return;
      }
      item = detail;
    } catch (error) {
      if (token !== state.token || state.reviewId === null) return;
      renderReviewFailure("failed", item);
      return;
    }
    renderResults(item, { fromReview: true });
    setStoredPreview(item);
    if (evidenceModule()) setStatus(evidenceModule().statusKey(item.status));
  }

  function renderReviewFailure(code, item) {
    var body = document.getElementById("resultsBody");
    if (!body) return;
    var message = appStateModule() ? appStateModule().reviewError(code)
      : t("vision-review-load-failed", "Could not reopen this analysis.");
    body.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
      escapeHtml(message) +
      ' <button type="button" class="btn btn-sm" id="visionReviewRetry">' +
      escapeHtml(t("action-retry", "Retry")) + "</button></div>";
    var retry = document.getElementById("visionReviewRetry");
    if (retry) retry.addEventListener("click", function () {
      if (item) selectReview(item.id);
    });
    setStatus("failed");
  }

  function restoreCurrent() {
    state.reviewId = null;
    state.runTab = state.uploadRunTab || state.tab;
    setStatus(state.uploadStatus === "checking" ? "idle" : state.uploadStatus);
    state.uploadRunTab = null;
    renderHistory();
    var back = document.getElementById("btnBackToUpload");
    if (back) back.hidden = true;
    if (state.lastData) {
      var resultsTitle = document.getElementById("resultsTitle");
      if (resultsTitle) resultsTitle.textContent = tabLabel(state.runTab || state.tab) + " · " + t("vision-results", "Results");
      if (Array.isArray(state.lastData.barcodes)) renderBarcodeResults(state.lastData);
      else renderResults(state.lastData, resultOptions());
      restorePreview();
      return;
    }
    if (state.file && (state.status === "failed" || state.uploadStatus === "checking")) {
      var failedTitle = document.getElementById("resultsTitle");
      var failedArea = document.getElementById("resultsArea");
      if (failedTitle) failedTitle.textContent = tabLabel(state.runTab || state.tab) + " · " + t("vision-results", "Results");
      if (failedArea) failedArea.style.display = "grid";
      renderFailure(state.uploadStatus === "checking" ? t("status-cancelled", "Cancelled") :
        state.failureMessage || t("vision-analysis-failed", "Analysis failed"));
      restorePreview();
      return;
    }
    var resultsArea = document.getElementById("resultsArea");
    var resultsBody = document.getElementById("resultsBody");
    if (resultsBody) {
      resultsBody.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
        escapeHtml(t("vision-upload-prompt", "Upload an image to analyze")) + "</div>";
    }
    if (resultsArea) resultsArea.style.display = "none";
    var preview = previewNodes().preview;
    if (preview) preview.hidden = true;
  }

  var selection = null;

  function ensureSelection() {
    if (selection || !selectionModule()) return selection;
    if (!document.getElementById("visionSelectionLayer")) return null;
    selection = window.GBVisionSelection.create({
      root: document,
      onChange: selectionChanged,
      onRead: readSelection
    });
    return selection;
  }

  /* Moving or cancelling the area invalidates whatever the previous request
   * would have answered: the old text can no longer be applied to the new one. */
  function selectionChanged() {
    if (state.reviewId !== null) return;
    if (state.queueRunning) {
      state.queueToken += 1;
      state.queueRunning = false;
      state.queue = [];
      state.queueIndex = -1;
    }
    state.token += 1;
    var progressBar = document.getElementById("progressBar");
    if (progressBar) progressBar.classList.remove("active");
    if (state.lastData) renderResults(state.lastData, resultOptions());
    updatePreviewMeta();
  }

  function readSelection() {
    if (!state.file) return;
    var controller = ensureSelection();
    if (!controller || !controller.region()) {
      showToast(t("vision-selection-empty", "Choose an area before reading it."), "error");
      return;
    }
    if (!controller.valid()) {
      showToast(t("vision-selection-invalid",
        "The area must stay inside the image and be at least 1% wide and tall."), "error");
      return;
    }
    analyzeImage(state.file);
  }

  var uploadArea = document.getElementById("uploadArea");
  var fileInput = document.getElementById("fileInput");
  var chooseImage = document.getElementById("btnChooseImage");
  var openFromDrive = document.getElementById("btnOpenFromDrive");
  if (uploadArea && fileInput) {
    // The native actions provide the keyboard entry points for the drop zone.
    uploadArea.removeAttribute("role");
    uploadArea.removeAttribute("tabindex");
    if (chooseImage) chooseImage.setAttribute("aria-describedby", "visionUploadHint");
    uploadArea.addEventListener("click", function (event) {
      if (event.target === fileInput || (event.target.closest && event.target.closest("button"))) return;
      fileInput.click();
    });
    uploadArea.addEventListener("dragover", function (event) {
      event.preventDefault();
      uploadArea.classList.add("dragover");
    });
    uploadArea.addEventListener("dragleave", function () { uploadArea.classList.remove("dragover"); });
    uploadArea.addEventListener("drop", function (event) {
      event.preventDefault();
      uploadArea.classList.remove("dragover");
      enqueueFiles(event.dataTransfer.files);
    });
    fileInput.addEventListener("change", function (event) {
      enqueueFiles(event.target.files);
    });
  }
  if (chooseImage && fileInput) {
    chooseImage.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      fileInput.click();
    });
  }
  if (openFromDrive) {
    openFromDrive.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      if (!window.GBDrivePicker || typeof window.GBDrivePicker.open !== "function") {
        showToast(t("vision-service-unavailable", "Vision service unavailable"), "error");
        return;
      }
      window.GBDrivePicker.open({ onFile: function (file) { handleFile(file); } });
    });
  }

  var tabs = Array.from(bootRoot.querySelectorAll('[data-gb-app="vision"] [role="tab"]'));
  var enabledTabs = tabs.filter(function (tab) { return TABS[tab.dataset.tab]; });
  tabs.forEach(function (tab) {
    tab.tabIndex = tab.dataset.tab === state.tab ? 0 : -1;
    if (!TABS[tab.dataset.tab]) {
      tab.setAttribute("aria-disabled", "true");
      tab.classList.add("disabled");
    }
    tab.addEventListener("click", function () {
      if (!TABS[tab.dataset.tab]) {
        showToast(t("vision-mode-unavailable", "This mode is not available yet; use Read text."), "error");
        return;
      }
      tabs.forEach(function (other) {
        other.tabIndex = other === tab ? 0 : -1;
        other.classList.remove("active");
        other.setAttribute("aria-selected", "false");
      });
      tab.classList.add("active");
      tab.setAttribute("aria-selected", "true");
      state.tab = tab.dataset.tab;
      updateModeNotice();
      if (selection) {
        // Writing alternative text describes the whole picture, so the area
        // controls stay out of that tab; other tabs restore the frame.
        if (state.reviewId !== null || state.tab === "describe") selection.disable();
        else if (state.file) selection.enable();
      }
      // Switching mode is browsing, not a request: show the editable panel
      // without asking the caption service for a draft. Keep the pending
      // analysis pane intact while a request for this upload is still running.
      if (state.tab === "describe" && state.file && state.reviewId === null &&
          state.status !== "checking") {
        runAltText({ token: state.token, file: state.file, tab: state.tab }, state.file, false);
      } else if (state.status !== "idle") {
        setStatus(state.status);
      }
    });
    tab.addEventListener("keydown", function (event) {
      if (event.altKey || event.ctrlKey || event.metaKey || !enabledTabs.length) return;
      var index = enabledTabs.indexOf(tab);
      var next;
      switch (event.key) {
        case "ArrowLeft": next = (index - 1 + enabledTabs.length) % enabledTabs.length; break;
        case "ArrowRight": next = (index + 1) % enabledTabs.length; break;
        case "Home": next = 0; break;
        case "End": next = enabledTabs.length - 1; break;
        default: return;
      }
      event.preventDefault();
      enabledTabs.forEach(function (mode, position) { mode.tabIndex = position === next ? 0 : -1; });
      enabledTabs[next].focus();
    });
  });

  var historyList = document.getElementById("historyList");
  if (historyList) {
    historyList.addEventListener("click", function (event) {
      var row = event.target.closest && event.target.closest("[data-review-id]");
      if (row) selectReview(row.getAttribute("data-review-id"));
    });
    historyList.addEventListener("keydown", function (event) {
      if (event.key !== "Enter" && event.key !== " ") return;
      var row = event.target.closest && event.target.closest("[data-review-id]");
      if (!row || event.target !== row) return;
      event.preventDefault();
      if (!event.repeat) selectReview(row.getAttribute("data-review-id"));
    });
  }

  var historySearch = document.getElementById("visionHistorySearch");
  if (historySearch) historySearch.addEventListener("input", function () {
    state.historyQuery = historySearch.value.trim();
    renderHistory(true);
  });
  var startActions = uploadArea && uploadArea.querySelector(".vision-start-actions");
  if (startActions && historySearch && historyList) {
    var historyButton = document.createElement("button");
    historyButton.type = "button";
    historyButton.className = "btn";
    historyButton.setAttribute("data-i18n", "vision-history-heading");
    historyButton.setAttribute("aria-controls", historyList.id);
    historyButton.textContent = t("vision-history-heading", "History");
    historyButton.addEventListener("click", function () { historySearch.focus(); });
    startActions.appendChild(historyButton);
  }

  var backToUpload = document.getElementById("btnBackToUpload");
  if (backToUpload) backToUpload.addEventListener("click", function () {
    restoreCurrent();
    if (chooseImage) chooseImage.focus();
  });

  var extractTableButton = document.getElementById("btnExtractTable");
  if (extractTableButton) extractTableButton.addEventListener("click", extractTable);
  var backToAnalysis = document.getElementById("btnBackToAnalysis");
  if (backToAnalysis) backToAnalysis.addEventListener("click", function () {
    if (state.lastData) renderResults(state.lastData, resultOptions());
    tableView("grid");
  });

  var clear = document.getElementById("btnClearResults");
  if (clear) clear.addEventListener("click", function () {
    state.token += 1;
    state.queueToken += 1;
    state.queue = [];
    state.queueIndex = -1;
    state.queueRunning = false;
    state.file = null;
    state.status = "idle";
    state.lastData = null;
    state.failureMessage = "";
    state.clientDigest = "";
    state.uploadCache = {};
    state.resultRegion = "";
    state.selectionFile = null;
    state.reviewId = null;
    state.runTab = null;
    state.uploadRunTab = null;
    if (selection) selection.disable();
    var clearProgress = document.getElementById("progressBar");
    if (clearProgress) clearProgress.classList.remove("active");
    renderHistory();
    var resultsBody = document.getElementById("resultsBody");
    if (resultsBody) {
      resultsBody.innerHTML = '<div class="empty-state">' +
        escapeHtml(t("vision-upload-prompt", "Upload an image to analyze")) + "</div>";
    }
    var resultsTitle = document.getElementById("resultsTitle");
    if (resultsTitle) resultsTitle.textContent = t("vision-results", "Results");
    var resultsArea = document.getElementById("resultsArea");
    if (resultsArea) {
      resultsArea.style.display = "none";
      resultsArea.classList.remove("vision-mobile-source", "vision-mobile-grid");
    }
    var preview = previewNodes().preview;
    if (preview) preview.hidden = true;
    var back = document.getElementById("btnBackToUpload");
    if (back) back.hidden = true;
    if (window.GBVisionTableReview) window.GBVisionTableReview.close();
    var tableBack = document.getElementById("btnBackToAnalysis");
    if (tableBack) tableBack.hidden = true;
    var tableExtract = document.getElementById("btnExtractTable");
    if (tableExtract) { tableExtract.hidden = true; tableExtract.disabled = false; }
    if (state.previewUrl) URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = null;
    if (fileInput) fileInput.value = "";
    setStatus("idle");
    if (chooseImage) chooseImage.focus();
  });

  updateModeNotice();
  loadHistory();
  var assistantHost = document.getElementById("visionAssistant");
  if (window.GBEntityChat && assistantHost) {
    window.__visionAssistant = window.GBEntityChat.attach(assistantHost, {
      entity: { type: "app", id: "vision", name: t("vision-analysis-mode", "Mode") },
      context: tabLabel(state.tab) + " · " + statusLabel("idle"),
      question: t("vision-assistant-question", "Explain this analysis mode")
    });
  }
})();
