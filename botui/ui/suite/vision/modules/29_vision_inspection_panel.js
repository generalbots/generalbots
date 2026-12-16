/* #4062 — Inspection panel shell: draft lifecycle, toolbar, print and export.
 *
 * Self-contained UI for the manual inspection record. 30_vision_inspection_view.js
 * adds the view/mark/observation renderers and mounts the panel.
 */
(function (global) {
  "use strict";

  var api = global.GBVisionInspection;
  var reportApi = global.GBVisionReport;
  if (!api || !reportApi || typeof document === "undefined") return;

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function el(tag, attributes, text) {
    var node = document.createElement(tag);
    Object.keys(attributes || {}).forEach(function (name) {
      if (name === "className") node.className = attributes[name];
      else node.setAttribute(name, attributes[name]);
    });
    if (text != null) node.textContent = text;
    return node;
  }

  function storage() {
    try {
      if (!global.localStorage) return null;
      global.localStorage.getItem("gb-vision-inspection:probe");
      return global.localStorage;
    } catch (error) {
      return null;
    }
  }

  var state = {
    draft: null,
    selectedMark: null,
    selectedSource: null,
    reportOpen: false,
    fileRole: "front",
    storage: storage()
  };

  var panel = { state: state, t: t, el: el, api: api, reportApi: reportApi };

  function template() {
    return '<section class="vision-inspection" id="visionInspection" aria-labelledby="visionInspectionHeading">' +
      '<div class="vision-inspection-head"><h3 id="visionInspectionHeading" data-i18n="vision-inspect-title">' +
      t("vision-inspect-title", "Inspection") + '</h3><div class="vision-inspection-actions">' +
      '<button type="button" class="btn btn-primary" id="visionInspectionStart" data-i18n="vision-inspect-start">' +
      t("vision-inspect-start", "Start inspection") + "</button>" +
      '<button type="button" class="btn" id="visionInspectionResume" data-i18n="vision-inspect-resume" hidden>' +
      t("vision-inspect-resume", "Resume draft") + "</button></div></div>" +
      '<p class="vision-inspection-empty" id="visionInspectionEmpty">' +
      t("vision-inspect-empty", "No inspection draft yet.") + "</p>" +
      '<div class="vision-inspection-body" id="visionInspectionBody" hidden>' +
      '<label class="vision-inspection-field"><span data-i18n="vision-inspect-reference">' +
      t("vision-inspect-reference", "Reference") + '</span>' +
      '<input type="text" id="visionInspectionReference" autocomplete="off" data-i18n-placeholder="vision-inspect-reference-placeholder" placeholder="' +
      t("vision-inspect-reference-placeholder", "Delivery or order reference") + '"></label>' +
      '<div class="vision-inspection-toolbar">' +
      '<button type="button" class="btn" id="visionInspectionAddView" data-i18n="vision-inspect-add-view">' +
      t("vision-inspect-add-view", "Add a reference") + "</button>" +
      '<button type="button" class="btn" id="visionInspectionUndo" data-i18n="action-undo">' +
      t("action-undo", "Undo") + "</button>" +
      '<button type="button" class="btn" id="visionInspectionRedo" data-i18n="action-redo">' +
      t("action-redo", "Redo") + "</button>" +
      '<span class="vision-inspection-status" id="visionInspectionStatus" role="status" aria-live="polite"></span>' +
      "</div>" +
      '<div class="vision-inspection-sources" id="visionInspectionSources"></div>' +
      '<div class="vision-inspection-observation-form" id="visionInspectionObservationForm">' +
      '<h4 data-i18n="vision-inspect-observation">' + t("vision-inspect-observation", "Observation") + "</h4>" +
      '<label class="vision-inspection-field"><span data-i18n="vision-inspect-mark">' +
      t("vision-inspect-mark", "Mark") + '</span><select id="visionInspectionMark"></select></label>' +
      '<label class="vision-inspection-field"><span data-i18n="vision-inspect-observation-placeholder">' +
      t("vision-inspect-observation-placeholder", "Describe only what you can see") + "</span>" +
      '<textarea id="visionInspectionText" rows="3" data-i18n-placeholder="vision-inspect-observation-placeholder" placeholder="' +
      t("vision-inspect-observation-placeholder", "Describe only what you can see") + '"></textarea></label>' +
      '<button type="button" class="btn btn-primary" id="visionInspectionAddObservation" data-i18n="vision-inspect-add-observation">' +
      t("vision-inspect-add-observation", "Add observation") + "</button></div>" +
      '<ul class="vision-inspection-observations" id="visionInspectionObservations"></ul>' +
      '<div class="vision-inspection-report-actions">' +
      '<button type="button" class="btn" id="visionInspectionPreview" data-i18n="vision-inspect-report-title">' +
      t("vision-inspect-report-title", "Inspection report") + "</button>" +
      '<button type="button" class="btn" id="visionInspectionPrint" data-i18n="action-print">' +
      t("action-print", "Print") + "</button>" +
      '<button type="button" class="btn" id="visionInspectionExport" data-i18n="action-export">' +
      t("action-export", "Export") + "</button></div>" +
      '<div class="vision-inspection-report-host" id="visionInspectionReport" hidden></div></div>' +
      '<input type="file" id="visionInspectionFileInput" accept="image/*" multiple hidden></section>';
  }

  function $(id) { return document.getElementById(id); }

  function status(message, tone) {
    var node = $("visionInspectionStatus");
    if (!node) return;
    node.textContent = message || "";
    node.className = "vision-inspection-status" + (tone ? " " + tone : "");
  }

  function persist() {
    if (!state.draft) return;
    state.draft.updated_at = new Date().toISOString();
    if (!state.storage) {
      status(t("vision-inspect-save-failed", "Could not save the draft in this browser"), "warn");
      return;
    }
    var saved = api.saveDraft(state.storage, state.draft);
    status(saved.ok
      ? t("vision-inspect-saved", "Draft saved in this browser")
      : t("vision-inspect-save-failed", "Could not save the draft in this browser"), saved.ok ? "ok" : "warn");
  }

  function startNew() {
    if (state.draft && (state.draft.sources.length || state.draft.observations.length)) {
      var replace = t("vision-inspect-replace",
        "Start a new inspection? The current draft stays saved in this browser.");
      if (typeof global.confirm === "function" && !global.confirm(replace)) return;
    }
    state.draft = api.createDraft({ reference: state.draft ? state.draft.reference : "" });
    state.selectedMark = null;
    state.selectedSource = null;
    state.reportOpen = false;
    state.fileRole = "front";
    persist();
    refresh();
  }

  function resume() {
    var latest = api.latestDraft(state.storage);
    var draft = latest ? api.loadDraft(state.storage, latest.id) : null;
    if (!draft) {
      status(t("vision-inspect-empty", "No inspection draft yet."), "warn");
      return;
    }
    state.draft = draft;
    state.selectedMark = null;
    state.selectedSource = null;
    refresh();
    status(t("vision-inspect-saved", "Draft saved in this browser"), "ok");
  }

  function readFile(file) {
    return new Promise(function (resolve) {
      try {
        var reader = new FileReader();
        reader.onload = function () { resolve(String(reader.result || "")); };
        reader.onerror = function () { resolve(""); };
        reader.readAsDataURL(file);
      } catch (error) {
        resolve("");
      }
    });
  }

  function addFiles(files) {
    var list = Array.prototype.slice.call(files || []);
    if (!list.length || !state.draft) return;
    Promise.all(list.map(readFile)).then(function (urls) {
      urls.forEach(function (url, index) {
        if (!url) return;
        api.addSource(state.draft, {
          name: list[index].name || t("vision-uploaded-image", "Uploaded image"),
          role: state.fileRole,
          data_url: url
        });
        state.fileRole = state.fileRole === "front" ? "side" : "other";
      });
      persist();
      refresh();
    });
  }

  function refresh() {
    var body = $("visionInspectionBody");
    var empty = $("visionInspectionEmpty");
    var resumeButton = $("visionInspectionResume");
    if (!body || !empty) return;
    body.hidden = !state.draft;
    empty.hidden = Boolean(state.draft);
    if (resumeButton) resumeButton.hidden = Boolean(state.draft) || !api.latestDraft(state.storage);
    if (!state.draft) return;
    var reference = $("visionInspectionReference");
    if (reference && document.activeElement !== reference) reference.value = state.draft.reference || "";
    panel.renderSources();
    panel.renderObservationForm();
    panel.renderObservations();
    var host = $("visionInspectionReport");
    if (host) {
      host.hidden = !state.reportOpen;
      if (state.reportOpen) {
        var report = api.toReport(state.draft);
        host.innerHTML = reportApi.render(report);
        host.dataset.inspection = report.id;
      }
    }
  }

  function currentReport() {
    return state.draft ? api.toReport(state.draft) : null;
  }

  function toggleReport() {
    state.reportOpen = !state.reportOpen;
    var host = $("visionInspectionReport");
    if (host) host.hidden = !state.reportOpen;
    refresh();
  }

  function printReport() {
    var report = currentReport();
    if (!report) return;
    var frame = document.createElement("iframe");
    frame.setAttribute("aria-hidden", "true");
    frame.style.cssText = "position:fixed;width:0;height:0;border:0;visibility:hidden";
    document.body.appendChild(frame);
    var doc = frame.contentWindow.document;
    doc.open();
    doc.write(reportApi.printDocument(report));
    doc.close();
    frame.contentWindow.focus();
    frame.contentWindow.print();
    if (typeof setTimeout === "function") {
      setTimeout(function () {
        if (frame.parentNode) frame.parentNode.removeChild(frame);
      }, 1500);
    }
  }

  function exportReport() {
    var report = currentReport();
    if (!report || typeof Blob !== "function" || typeof URL === "undefined" ||
      typeof URL.createObjectURL !== "function") return;
    var blob = new Blob([reportApi.printDocument(report)], { type: "text/html;charset=utf-8" });
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = reportApi.filename(report);
    link.rel = "noopener";
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
    status(t("vision-inspect-exported", "Report exported to this device."), "ok");
  }

  function bind() {
    var start = $("visionInspectionStart");
    if (start) start.addEventListener("click", startNew);
    var resumeButton = $("visionInspectionResume");
    if (resumeButton) resumeButton.addEventListener("click", resume);
    var addView = $("visionInspectionAddView");
    var fileInput = $("visionInspectionFileInput");
    if (addView && fileInput) addView.addEventListener("click", function () { fileInput.click(); });
    if (fileInput) fileInput.addEventListener("change", function (event) {
      addFiles(event.target.files);
      fileInput.value = "";
    });
    var reference = $("visionInspectionReference");
    if (reference) reference.addEventListener("change", function () {
      if (!state.draft) return;
      state.draft.reference = reference.value.trim();
      persist();
    });
    var undo = $("visionInspectionUndo");
    if (undo) undo.addEventListener("click", function () {
      if (!api.undo(state.draft)) return;
      persist();
      refresh();
    });
    var redo = $("visionInspectionRedo");
    if (redo) redo.addEventListener("click", function () {
      if (!api.redo(state.draft)) return;
      persist();
      refresh();
    });
    var addObservation = $("visionInspectionAddObservation");
    if (addObservation) addObservation.addEventListener("click", panel.addObservationFromForm);
    var preview = $("visionInspectionPreview");
    if (preview) preview.addEventListener("click", toggleReport);
    var print = $("visionInspectionPrint");
    if (print) print.addEventListener("click", printReport);
    var exportButton = $("visionInspectionExport");
    if (exportButton) exportButton.addEventListener("click", exportReport);
  }

  function mount() {
    var root = document.querySelector('[data-gb-app="vision"] .content');
    if (!root || document.getElementById("visionInspection")) return;
    var holder = el("div", { className: "vision-inspection-host" });
    holder.innerHTML = template();
    var assistant = document.getElementById("visionAssistant");
    if (assistant && assistant.parentNode === root) root.insertBefore(holder, assistant);
    else root.appendChild(holder);
    bind();
    refresh();
    global.__visionInspection = {
      start: startNew,
      resume: resume,
      refresh: refresh,
      state: state,
      report: currentReport
    };
  }

  panel.template = template;
  panel.status = status;
  panel.persist = persist;
  panel.refresh = refresh;
  panel.mount = mount;
  panel.addFiles = addFiles;
  global.GBVisionInspectionPanel = panel;
})(typeof window !== "undefined" ? window : globalThis);
