if (window.GBAppLifecycle) GBAppLifecycle.begin("vision");
(function () {
  "use strict";

  var API_BASE = "/api/vision";
  var state = {
    tab: "ocr",
    file: null,
    previewUrl: null,
    token: 0,
    status: "idle",
    lastData: null
  };
  var TABS = { ocr: true, objects: true, damage: true, plates: true };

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

  function tabLabel(tab) {
    var keys = {
      ocr: ["vision-tab-ocr", "OCR"],
      objects: ["vision-tab-objects", "Object detection"],
      damage: ["vision-tab-damage", "Damage analysis"],
      plates: ["vision-license-plate-recognition", "License plate recognition"]
    };
    var entry = keys[tab] || [tab, tab];
    return t(entry[0], entry[1]);
  }

  function tabIcon(tab) {
    return { ocr: "📝", objects: "🔍", damage: "🔧", plates: "🚗" }[tab] || "📄";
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
      assistant.update({ context: tabLabel(state.tab) + " · " + statusLabel(status, extra) });
    }
  }

  function statusLabel(status, extra) {
    var labels = {
      idle: t("vision-status-idle", "Waiting for an image"),
      checking: t("vision-status-checking", "Checking"),
      completed: t("vision-status-completed", "Analysis completed"),
      empty: t("vision-status-empty", "No findings reported"),
      unavailable: t("vision-status-unavailable", "Analysis unavailable"),
      failed: t("vision-status-failed", "Analysis failed")
    };
    return extra ? labels[status] + " · " + extra : labels[status];
  }

  function confidenceValue(item) {
    var raw = item.confidence != null ? item.confidence : item.confianca;
    if (raw == null || raw === "") return null;
    var value = Number(raw);
    if (!Number.isFinite(value)) return null;
    if (value > 0 && value <= 1) value *= 100;
    if (value < 0) value = 0;
    if (value > 100) value = 100;
    return value;
  }

  function regionText(item) {
    var region = item.region || item.bounding_box || item.bbox;
    if (region == null) return "";
    if (typeof region === "string") return region;
    try { return JSON.stringify(region); } catch (error) { return ""; }
  }

  function renderResults(data) {
    var body = document.getElementById("resultsBody");
    if (!body) return;
    var status = data && data.status ? String(data.status) : "";
    if (status === "unavailable" || (data && data.unavailable === true)) {
      setStatus("unavailable");
      body.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
        escapeHtml(t("vision-analysis-unavailable", "Analysis is unavailable: no vision model is configured.")) + "</div>";
      return;
    }
    var items = (data && (data.results || data.items || data.detections)) || [];
    if (!Array.isArray(items)) items = [];
    if (!items.length) {
      setStatus("empty");
      body.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
        escapeHtml(t("label-no-results", "No results found")) + "</div>";
      return;
    }
    setStatus("completed");
    body.innerHTML = items.map(function (item, index) {
      var confidence = confidenceValue(item || {});
      var label = (item && (item.label || item.text || item.nome || item.type || item.tipo)) ||
        t("vision-item-label", "Finding {index}", { index: String(index + 1) });
      var region = regionText(item || {});
      var confClass = confidence == null ? "unknown" : confidence >= 80 ? "high" : confidence >= 50 ? "medium" : "low";
      return '<div class="result-item">' +
        '<div class="result-label"><span>' + escapeHtml(label) + "</span>" +
        (confidence == null
          ? '<span class="result-confidence unknown">' + escapeHtml(t("vision-confidence-unavailable", "n/a")) + "</span>"
          : '<span class="result-confidence">' + confidence.toFixed(1) + "%</span>") +
        "</div>" +
        (confidence == null ? "" :
          '<div class="confidence-bar"><div class="confidence-fill ' + confClass + '" style="width:' + confidence + '%"></div></div>') +
        (region ? '<div class="result-details"><span class="result-region-label">' +
          escapeHtml(t("vision-region", "Region")) + ":</span> " + escapeHtml(region) + "</div>" : "") +
        "</div>";
    }).join("");
  }

  function renderFailure(message) {
    setStatus("failed");
    var body = document.getElementById("resultsBody");
    if (!body) return;
    body.innerHTML = '<div class="empty-state" role="status" aria-live="polite">' +
      escapeHtml(message) +
      ' <button type="button" class="btn btn-sm" id="visionRetry">' +
      escapeHtml(t("vision-retry", "Retry analysis")) + "</button></div>";
    var retry = document.getElementById("visionRetry");
    if (retry) retry.addEventListener("click", function () {
      if (state.file) analyzeImage(state.file);
    });
  }

  function setPreview(file) {
    var preview = document.getElementById("uploadPreview");
    var img = document.getElementById("previewImage");
    var meta = document.getElementById("previewMeta");
    if (!preview || !img) return;
    if (state.previewUrl) URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = URL.createObjectURL(file);
    img.src = state.previewUrl;
    img.alt = t("vision-uploaded-image", "Uploaded image");
    var sizeKb = Math.max(1, Math.round(file.size / 1024));
    meta.textContent = tabLabel(state.tab) + " · " + file.name + " · " + sizeKb + " KB";
    preview.hidden = false;
  }

  async function analyzeImage(file) {
    var progressBar = document.getElementById("progressBar");
    var resultsArea = document.getElementById("resultsArea");
    var resultsTitle = document.getElementById("resultsTitle");
    var resultsBody = document.getElementById("resultsBody");
    var token = ++state.token;
    state.file = file;
    setPreview(file);
    if (resultsArea) resultsArea.style.display = "grid";
    if (progressBar) progressBar.classList.add("active");
    if (resultsTitle) resultsTitle.textContent = tabLabel(state.tab) + " · " + t("vision-results", "Results");
    if (resultsBody) resultsBody.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
      escapeHtml(t("vision-analyzing", "Analyzing image…")) + "</div>";
    setStatus("checking");

    var imageUrl;
    try {
      imageUrl = await new Promise(function (resolve, reject) {
        var reader = new FileReader();
        reader.onload = function () { resolve(String(reader.result || "")); };
        reader.onerror = function () { reject(new Error(t("vision-read-failed", "Could not read the image"))); };
        reader.readAsDataURL(file);
      });
    } catch (error) {
      if (token === state.token) renderFailure(error.message || t("vision-analysis-failed", "Analysis failed"));
      if (progressBar) progressBar.classList.remove("active");
      return;
    }
    if (token !== state.token) return;

    try {
      var response = await fetch(API_BASE + "/analyze", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          image_url: imageUrl,
          kind: state.tab,
          parameters: { analysis_type: state.tab, filename: file.name }
        })
      });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var data = await response.json();
      if (token !== state.token) return;
      state.lastData = data;
      renderResults(data);
      loadHistory();
    } catch (error) {
      if (token !== state.token) return;
      renderFailure(t("vision-analysis-failed", "Analysis failed") + ": " + (error.message || ""));
      showToast(t("vision-analysis-failed", "Analysis failed"), "error");
    } finally {
      if (token === state.token && progressBar) progressBar.classList.remove("active");
      if (token === state.token) setStatus(state.status);
    }
  }

  function validFile(file) {
    if (!file || !file.type || file.type.indexOf("image/") !== 0) {
      showToast(t("vision-invalid-file-type", "Invalid file type"), "error");
      return false;
    }
    if (file.size > 10 * 1024 * 1024) {
      showToast(t("vision-file-too-large", "File too large (max. 10 MB)"), "error");
      return false;
    }
    return true;
  }

  function handleFile(file) {
    if (validFile(file)) analyzeImage(file);
  }

  async function loadHistory() {
    var historyList = document.getElementById("historyList");
    if (!historyList) return;
    try {
      var response = await fetch(API_BASE + "/history");
      if (!response.ok) throw new Error("HTTP " + response.status);
      var data = await response.json();
      renderHistory(Array.isArray(data) ? data : (data.items || data.data || []));
    } catch (error) {
      historyList.innerHTML = '<div class="empty-state">' +
        escapeHtml(t("vision-history-load-failed", "Could not load history")) + "</div>";
    }
  }

  function renderHistory(items) {
    var historyList = document.getElementById("historyList");
    if (!historyList) return;
    if (!items.length) {
      historyList.innerHTML = '<div class="empty-state">' +
        escapeHtml(t("vision-history-empty", "No history items")) + "</div>";
      return;
    }
    historyList.innerHTML = items.map(function (item) {
      var type = String(item.analysis_type || item.tipo || item.kind || "ocr");
      var time = item.created_at || item.timestamp || "";
      var count = Number(item.results_count || item.total || 0);
      var safeCount = Number.isFinite(count) && count >= 0 ? count : 0;
      var timeStr = "-";
      if (time) {
        var date = new Date(time);
        timeStr = isNaN(date.getTime()) ? String(time) : gbFormatDateTime(date);
      }
      var status = item.status ? statusLabel(String(item.status)) : "";
      return '<div class="history-item">' +
        '<div class="history-thumb">' + escapeHtml(tabIcon(type)) + "</div>" +
        '<div class="history-info"><div class="history-type">' + escapeHtml(tabLabel(type)) + "</div>" +
        '<div class="history-time">' + escapeHtml(timeStr) + "</div>" +
        '<div class="history-count">' + escapeHtml(String(safeCount)) + " " +
        escapeHtml(t("vision-result-count", "result(s)")) + "</div>" +
        (status ? '<div class="history-status">' + escapeHtml(status) + "</div>" : "") +
        "</div></div>";
    }).join("");
  }

  var uploadArea = document.getElementById("uploadArea");
  var fileInput = document.getElementById("fileInput");
  if (uploadArea && fileInput) {
    uploadArea.addEventListener("click", function () { fileInput.click(); });
    uploadArea.addEventListener("dragover", function (event) {
      event.preventDefault();
      uploadArea.classList.add("dragover");
    });
    uploadArea.addEventListener("dragleave", function () { uploadArea.classList.remove("dragover"); });
    uploadArea.addEventListener("drop", function (event) {
      event.preventDefault();
      uploadArea.classList.remove("dragover");
      if (event.dataTransfer.files.length) handleFile(event.dataTransfer.files[0]);
    });
    fileInput.addEventListener("change", function (event) {
      if (event.target.files.length) handleFile(event.target.files[0]);
    });
  }

  document.querySelectorAll(".tab").forEach(function (tab) {
    tab.addEventListener("click", function () {
      if (!TABS[tab.dataset.tab]) return;
      document.querySelectorAll(".tab").forEach(function (other) {
        other.classList.remove("active");
        other.setAttribute("aria-selected", "false");
      });
      tab.classList.add("active");
      tab.setAttribute("aria-selected", "true");
      state.tab = tab.dataset.tab;
      if (state.status !== "idle") setStatus(state.status);
    });
  });

  var clear = document.getElementById("btnClearResults");
  if (clear) clear.addEventListener("click", function () {
    state.token += 1;
    state.file = null;
    state.status = "idle";
    state.lastData = null;
    document.getElementById("resultsBody").innerHTML = '<div class="empty-state">' +
      escapeHtml(t("vision-upload-prompt", "Upload an image to analyze")) + "</div>";
    document.getElementById("resultsArea").style.display = "none";
    document.getElementById("uploadPreview").hidden = true;
    if (state.previewUrl) URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = null;
    if (fileInput) fileInput.value = "";
    if (window.__visionAssistant) {
      window.__visionAssistant.update({ context: tabLabel(state.tab) + " · " + statusLabel("idle") });
    }
  });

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
