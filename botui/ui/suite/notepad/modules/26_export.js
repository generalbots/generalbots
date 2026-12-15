"use strict";

/* #4028 — export the live note or the current selection as a UTF-8 file.
 *
 * The snapshot is captured before the export panel opens, so editing or
 * switching notes while the panel is open can never change the text or mix a
 * different note name with the captured content. The editor selection, scroll
 * and save status are left untouched; exporting never calls persist/mark. */
(function (window) {
  if (window.GBNotepadExport) return;

  function init(ctx) {
    var root = ctx.root;
    var ta = ctx.ta;
    var t = ctx.t;
    var logError = ctx.logError;
    var noteOf = ctx.note || function () { return ""; };
    var button = root.querySelector("#gb-notepad-export");
    var panel = root.querySelector("#gb-notepad-export-panel");
    var nameInput = root.querySelector("#gb-notepad-export-name");
    var summary = root.querySelector("#gb-notepad-export-summary");
    var exportStatus = root.querySelector("#gb-notepad-export-status");
    var downloadBtn = root.querySelector("#gb-notepad-export-download");
    var cancelBtn = root.querySelector("#gb-notepad-export-cancel");
    var closeBtn = root.querySelector("#gb-notepad-export-close-btn");
    var manual = root.querySelector("#gb-notepad-export-manual");
    var entireRadio = root.querySelector("#gb-notepad-export-entire");
    var selectionRadio = root.querySelector("#gb-notepad-export-selection");
    var state = { snapshot: null, lastSuggested: "" };

    if (!button || !panel || !nameInput || !summary || !exportStatus || !downloadBtn) return null;

    function tpl(key, fallback, params) {
      var text = t(key, fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    }

    function selectedScope() {
      if (selectionRadio && selectionRadio.checked) return "selection";
      return "entire";
    }

    function slug(value) {
      var text = String(value == null ? "" : value);
      if (typeof text.normalize === "function") {
        text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
      }
      text = text.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-")
        .replace(/\s+/g, "-")
        .replace(/-+/g, "-")
        .replace(/^[ .-]+|[ .-]+$/g, "")
        .toLowerCase();
      if (text.length > 80) text = text.slice(0, 80).replace(/[ .-]+$/g, "");
      return text || "note";
    }

    function suggestedFilename(note, scope) {
      var base = slug(note || "note");
      if (scope === "selection") base += "-selection";
      return base + ".txt";
    }

    function portableFilename(raw, scope, note) {
      var value = String(raw == null ? "" : raw).trim();
      if (!value) value = suggestedFilename(note, scope);
      value = value.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-").replace(/^[ .-]+|[ .-]+$/g, "");
      if (!/\.txt$/i.test(value)) value += ".txt";
      if (value.replace(/\.txt$/i, "").length === 0) value = suggestedFilename(note, scope);
      return value;
    }

    function scopeLabel(scope) {
      return scope === "selection"
        ? t("notepad-export-selected", "Selected text")
        : t("notepad-export-entire", "Entire note");
    }

    function updateSummary() {
      if (!state.snapshot || !summary) return;
      var scope = selectedScope();
      if (selectionRadio) selectionRadio.disabled = !state.snapshot.hasSelection;
      var filename = nameInput.value.trim() || suggestedFilename(state.snapshot.note, scope);
      summary.textContent = tpl("notepad-export-summary",
        "Will export {scope} as {filename}", {
          scope: scopeLabel(scope),
          filename: filename,
        });
    }

    function captureRange() {
      return {
        start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
        end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
        scrollTop: typeof ta.scrollTop === "number" ? ta.scrollTop : 0,
      };
    }

    function restoreEditor(snapshot) {
      if (!snapshot) return;
      if (noteOf() === snapshot.note && ta.value === snapshot.full) {
        var length = ta.value.length;
        var start = Math.max(0, Math.min(length, snapshot.start));
        var end = Math.max(0, Math.min(length, snapshot.end));
        try {
          if (typeof ta.setSelectionRange === "function") ta.setSelectionRange(start, end);
        } catch (e) { logError(e, "notepad-export-range"); }
        ta.scrollTop = snapshot.scrollTop;
      }
      if (typeof ta.focus === "function") ta.focus();
    }

    function hideManual() {
      if (!manual) return;
      manual.hidden = true;
      manual.value = "";
    }

    function showManual(text) {
      if (!manual) return;
      manual.value = text;
      manual.hidden = false;
      exportStatus.textContent = t("notepad-export-unsupported",
        "Direct download is unavailable. Copy the exported text below.");
      if (typeof manual.focus === "function") manual.focus();
    }

    function close(restore) {
      var snapshot = state.snapshot;
      state.snapshot = null;
      if (panel) panel.hidden = true;
      if (exportStatus) exportStatus.textContent = "";
      hideManual();
      if (restore !== false) restoreEditor(snapshot);
    }

    function open() {
      var full = String(ta.value == null ? "" : ta.value);
      var range = captureRange();
      var start = Math.max(0, Math.min(full.length, range.start));
      var end = Math.max(0, Math.min(full.length, range.end));
      if (end < start) { var temp = start; start = end; end = temp; }
      var excerpt = full.slice(start, end);
      state.snapshot = {
        note: noteOf(),
        full: full,
        excerpt: excerpt,
        start: start,
        end: end,
        scrollTop: range.scrollTop,
        hasSelection: end > start,
      };
      hideManual();
      exportStatus.textContent = "";
      if (entireRadio) entireRadio.checked = true;
      if (selectionRadio) {
        selectionRadio.checked = false;
        selectionRadio.disabled = !state.snapshot.hasSelection;
      }
      state.lastSuggested = suggestedFilename(state.snapshot.note, "entire");
      nameInput.value = state.lastSuggested;
      panel.hidden = false;
      updateSummary();
      var focusTarget = state.snapshot.hasSelection && selectionRadio ? entireRadio : entireRadio;
      if (focusTarget && typeof focusTarget.focus === "function") focusTarget.focus();
    }

    function onScopeChange(scope) {
      if (!state.snapshot) return;
      if (scope === "selection" && !state.snapshot.hasSelection) {
        exportStatus.textContent = t("notepad-export-empty-selection",
          "Select text before exporting a selection.");
        if (entireRadio) entireRadio.checked = true;
        if (selectionRadio) selectionRadio.checked = false;
        updateSummary();
        return;
      }
      var nextSuggestion = suggestedFilename(state.snapshot.note, scope);
      if (!nameInput.value.trim() || nameInput.value.trim() === state.lastSuggested) {
        nameInput.value = nextSuggestion;
      }
      state.lastSuggested = nextSuggestion;
      exportStatus.textContent = "";
      updateSummary();
    }

    function download() {
      var snapshot = state.snapshot;
      if (!snapshot) return;
      var scope = selectedScope();
      if (scope === "selection" && !snapshot.hasSelection) {
        exportStatus.textContent = t("notepad-export-empty-selection",
          "Select text before exporting a selection.");
        return;
      }
      var text = scope === "selection" ? snapshot.excerpt : snapshot.full;
      var filename = portableFilename(nameInput.value, scope, snapshot.note);
      nameInput.value = filename;
      var url = "";
      try {
        if (typeof Blob !== "function" || !window.URL ||
            typeof window.URL.createObjectURL !== "function") {
          showManual(text);
          return;
        }
        var blob = new Blob([text], { type: "text/plain;charset=utf-8" });
        url = window.URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = filename;
        link.rel = "noopener";
        link.style.display = "none";
        document.body.appendChild(link);
        if (typeof link.click !== "function") throw new Error("download unsupported");
        link.click();
        if (link.parentNode) link.parentNode.removeChild(link);
        setTimeout(function () {
          try { window.URL.revokeObjectURL(url); } catch (e) { logError(e, "notepad-export-revoke"); }
        }, 0);
        exportStatus.textContent = tpl("notepad-export-done", "Exported {filename}", {
          filename: filename,
        });
        updateSummary();
      } catch (error) {
        if (url) {
          try { window.URL.revokeObjectURL(url); } catch (e) { logError(e, "notepad-export-revoke"); }
        }
        logError(error, "notepad-export");
        showManual(text);
      }
    }

    if (button.addEventListener) button.addEventListener("click", open);
    if (downloadBtn.addEventListener) downloadBtn.addEventListener("click", download);
    if (cancelBtn && cancelBtn.addEventListener) cancelBtn.addEventListener("click", function () { close(true); });
    if (closeBtn && closeBtn.addEventListener) closeBtn.addEventListener("click", function () { close(true); });
    if (entireRadio && entireRadio.addEventListener) {
      entireRadio.addEventListener("change", function () {
        if (entireRadio.checked) onScopeChange("entire");
      });
    }
    if (selectionRadio && selectionRadio.addEventListener) {
      selectionRadio.addEventListener("change", function () {
        if (selectionRadio.checked) onScopeChange("selection");
      });
    }
    if (nameInput.addEventListener) nameInput.addEventListener("input", updateSummary);

    function reset() {
      if (state.snapshot == null && panel.hidden) return;
      state.snapshot = null;
      panel.hidden = true;
      exportStatus.textContent = "";
      hideManual();
    }

    function updateSelection() {
      /* Availability is captured fresh on every open; nothing to do while
       * the panel is closed. While open the snapshot is immutable. */
    }

    return { open: open, close: function () { close(true); }, reset: reset, updateSelection: updateSelection };
  }

  window.GBNotepadExport = { init: init };
})(window);
